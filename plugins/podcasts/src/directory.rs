//! The iTunes Search API: a public podcast directory that needs no key.
use crate::feed::Show;
use direct_source::net::{Transport, follow};
use fliks_plugin_sdk_provider::ProviderError;
use provider_common::http::{json_reply, upstream};
use serde_json::Value;
use url::Url;

const BASE: &str = "https://itunes.apple.com/search";
const LIMIT: u32 = 20;

/// The shows matching `term` in the store of `country` (two letters). The API has no paging.
pub fn search(t: &impl Transport, term: &str, country: &str) -> Result<Vec<Show>, ProviderError> {
    let mut url = Url::parse(BASE).expect("constant URL");
    url.query_pairs_mut()
        .append_pair("media", "podcast")
        .append_pair("entity", "podcast")
        .append_pair("limit", &LIMIT.to_string())
        .append_pair("country", country)
        .append_pair("term", term);
    let r = follow(t, url.as_str()).map_err(|m| upstream(None, m))?;
    let retry = r.retry_after.map(|s| s.to_string());
    let body = json_reply(r.status, retry.as_deref(), &r.body)?;
    Ok(body["results"]
        .as_array()
        .map(|a| a.iter().filter_map(show).collect())
        .unwrap_or_default())
}

fn show(v: &Value) -> Option<Show> {
    let text = |k: &str| v[k].as_str().map(str::trim).filter(|s| !s.is_empty());
    let feed_url = text("feedUrl")?;
    // The directory lists feeds the host could not fetch if it were not http(s).
    Url::parse(feed_url)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https"))?;
    Some(Show {
        title: text("collectionName")?.to_owned(),
        author: text("artistName").map(str::to_owned),
        description: None,
        artwork: text("artworkUrl600").map(str::to_owned),
        language: None,
        feed_url: feed_url.to_owned(),
        episode_count: v["trackCount"].as_u64().and_then(|n| u32::try_from(n).ok()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use direct_source::net::Reply;
    use std::cell::RefCell;

    struct Replay(RefCell<Vec<(u16, String)>>, RefCell<Vec<String>>);

    impl Transport for Replay {
        fn get(&self, url: &str) -> Result<Reply, String> {
            self.1.borrow_mut().push(url.to_owned());
            let (status, body) = self.0.borrow_mut().remove(0);
            Ok(Reply {
                status,
                location: None,
                retry_after: None,
                body: body.into_bytes(),
            })
        }
    }

    const BODY: &str = include_str!("../tests/fixtures/itunes.json");

    #[test]
    fn a_search_keeps_the_shows_that_have_a_feed() {
        let t = Replay(RefCell::new(vec![(200, BODY.into())]), RefCell::default());
        let shows = search(&t, "the show", "FR").unwrap();
        assert_eq!(shows.len(), 1);
        assert_eq!(shows[0].title, "The Show");
        assert_eq!(shows[0].feed_url, "https://example.test/feed.xml");
        let url = t.1.borrow()[0].clone();
        assert!(url.contains("term=the+show") && url.contains("country=FR"));
    }

    #[test]
    fn an_outage_is_an_error() {
        let t = Replay(RefCell::new(vec![(503, String::new())]), RefCell::default());
        assert!(search(&t, "x", "US").is_err());
    }
}
