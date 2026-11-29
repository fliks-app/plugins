//! Reading a feed over a conditional GET: the validators and the parsed feed are kept under the
//! plugin data directory, so an unchanged feed costs one 304 and no parse.
use crate::feed::{self, Feed};
use direct_source::store;
use fliks_plugin_sdk::bindings::wasi::http::types::Method;
use fliks_plugin_sdk::http::Request;
use fliks_plugin_sdk::rt::Budget;
use fliks_plugin_sdk_provider::ProviderError;
use provider_common::http::{status_error, upstream};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;
use url::Url;

/// A feed larger than this is refused.
pub const FEED_CAP: usize = 12 << 20;
const MAX_REDIRECTS: usize = 5;
const SLACK: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Validators {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

pub struct Answer {
    pub status: u16,
    pub location: Option<String>,
    pub retry_after: Option<u32>,
    pub validators: Validators,
    pub body: Vec<u8>,
}

pub trait Fetch {
    fn get(&self, url: &str, cond: &Validators) -> Result<Answer, String>;
}

/// The guarded outbound client of the wasm host.
pub struct Live {
    pub user_agent: &'static str,
}

impl Fetch for Live {
    fn get(&self, url: &str, cond: &Validators) -> Result<Answer, String> {
        let mut r = Request::new(Method::Get, url)
            .header("user-agent", self.user_agent)
            .header(
                "accept",
                "application/rss+xml, application/atom+xml, application/xml;q=0.9, text/xml;q=0.8",
            )
            .timeout(Duration::from_secs(25))
            .body_cap(FEED_CAP)
            .deadline(Duration::from_secs(40))
            .budget(&Budget::new(
                Budget::host().remaining().saturating_sub(SLACK),
            ));
        if let Some(e) = &cond.etag {
            r = r.header("if-none-match", e);
        }
        if let Some(m) = &cond.last_modified {
            r = r.header("if-modified-since", m);
        }
        let r = r.send().map_err(|e| e.to_string())?;
        if r.body.len() >= FEED_CAP {
            return Err("the feed is larger than the cap".into());
        }
        Ok(Answer {
            status: r.status,
            location: r.header("location"),
            retry_after: r.header("retry-after").and_then(|v| v.trim().parse().ok()),
            validators: Validators {
                etag: r.header("etag"),
                last_modified: r.header("last-modified"),
            },
            body: r.body,
        })
    }
}

fn follow(f: &impl Fetch, url: &str, cond: &Validators) -> Result<Answer, String> {
    let mut url = url.to_owned();
    for _ in 0..=MAX_REDIRECTS {
        let a = f.get(&url, cond)?;
        if !matches!(a.status, 301 | 302 | 303 | 307 | 308) {
            return Ok(a);
        }
        let to = a.location.ok_or("redirect without a location")?;
        url = Url::parse(&url)
            .and_then(|b| b.join(&to))
            .map_err(|_| "redirect to an invalid URL")?
            .into();
    }
    Err("too many redirects".into())
}

#[derive(Serialize, Deserialize)]
struct Cached {
    url: String,
    validators: Validators,
    feed: Feed,
}

/// FNV-1a of the URL: a file name, the stored URL settles a collision.
fn slot(url: &str) -> String {
    let h = url.bytes().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    });
    format!("feeds/{h:016x}.json")
}

fn load(root: &Path, url: &str) -> Option<Cached> {
    let bytes = std::fs::read(root.join(slot(url))).ok()?;
    serde_json::from_slice::<Cached>(&bytes)
        .ok()
        .filter(|c| c.url == url)
}

fn keep(root: &Path, c: &Cached) {
    if let Ok(bytes) = serde_json::to_vec(c) {
        // A cache that cannot be written only costs the next full read.
        let _ = store::save(root, &slot(&c.url), &bytes);
    }
}

fn transport(m: String) -> ProviderError {
    upstream(None, m)
}

/// The feed at `url`, revalidated with the kept ETag and Last-Modified.
pub fn feed(f: &impl Fetch, root: &Path, url: &str) -> Result<Feed, ProviderError> {
    let cached = load(root, url);
    let cond = cached
        .as_ref()
        .map(|c| c.validators.clone())
        .unwrap_or_default();
    let a = follow(f, url, &cond).map_err(transport)?;
    match a.status {
        304 => cached
            .map(|c| c.feed)
            .ok_or_else(|| upstream(Some(304), "the feed answered 304 with no copy kept")),
        200..=299 => {
            let body = String::from_utf8_lossy(&a.body);
            let parsed = feed::parse(&body, url).map_err(|m| upstream(Some(a.status), m))?;
            if a.validators != Validators::default() {
                keep(
                    root,
                    &Cached {
                        url: url.to_owned(),
                        validators: a.validators,
                        feed: parsed.clone(),
                    },
                );
            }
            Ok(parsed)
        }
        s => Err(status_error(
            s,
            a.retry_after,
            format!("the feed answered {s}"),
        )),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Replays answers and keeps the validators each request carried.
    pub struct Replay(
        pub RefCell<Vec<(u16, Validators, String)>>,
        pub RefCell<Vec<Validators>>,
    );

    impl Replay {
        pub fn new(replies: Vec<(u16, Validators, &str)>) -> Self {
            Replay(
                RefCell::new(
                    replies
                        .into_iter()
                        .map(|(s, v, b)| (s, v, b.to_owned()))
                        .collect(),
                ),
                RefCell::default(),
            )
        }
    }

    impl Fetch for Replay {
        fn get(&self, _url: &str, cond: &Validators) -> Result<Answer, String> {
            self.1.borrow_mut().push(cond.clone());
            let (status, validators, body) = self.0.borrow_mut().remove(0);
            Ok(Answer {
                status,
                location: None,
                retry_after: None,
                validators,
                body: body.into_bytes(),
            })
        }
    }

    const RSS: &str = include_str!("../tests/fixtures/feed.xml");
    const URL: &str = "https://example.test/feed.xml";

    fn etag(e: &str) -> Validators {
        Validators {
            etag: Some(e.into()),
            last_modified: None,
        }
    }

    #[test]
    fn a_304_answers_from_the_kept_copy() {
        let dir = tempfile::tempdir().unwrap();
        let t = Replay::new(vec![
            (200, etag("\"v1\""), RSS),
            (304, Validators::default(), ""),
        ]);
        let first = feed(&t, dir.path(), URL).unwrap();
        let again = feed(&t, dir.path(), URL).unwrap();
        assert_eq!(first, again);
        let sent = t.1.borrow();
        assert_eq!(sent[0], Validators::default());
        assert_eq!(sent[1], etag("\"v1\""));
    }

    #[test]
    fn a_feed_without_validators_is_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let t = Replay::new(vec![(200, Validators::default(), RSS)]);
        feed(&t, dir.path(), URL).unwrap();
        assert!(load(dir.path(), URL).is_none());
    }

    #[test]
    fn a_304_without_a_copy_and_a_404_are_errors() {
        let dir = tempfile::tempdir().unwrap();
        let t = Replay::new(vec![(304, Validators::default(), "")]);
        assert!(feed(&t, dir.path(), URL).is_err());
        let t = Replay::new(vec![(404, Validators::default(), "")]);
        assert!(matches!(
            feed(&t, dir.path(), URL),
            Err(ProviderError::NotFound)
        ));
    }
}
