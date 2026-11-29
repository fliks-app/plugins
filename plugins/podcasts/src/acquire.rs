//! The acquisition side: the episode enclosure as the one release of an episode, and its download.
use crate::feed::{Episode, Feed};
use direct_source::net::{self, Transport};
use direct_source::{Fail, store};
use serde_json::{Value, json};
use std::path::Path;

pub const SOURCE_ID: &str = "podcasts";
pub const SOURCE_NAME: &str = "Podcasts";
/// Releases listed for a whole show: its latest episodes.
const LATEST: usize = 20;

/// What the host knows of the wanted episode.
pub struct Wanted<'a> {
    pub title: Option<&'a str>,
    pub air_date: Option<&'a str>,
    pub number: Option<f64>,
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The episode the core's unit names: by title, else by air date, else by number.
pub fn pick<'a>(feed: &'a Feed, w: &Wanted) -> Option<&'a Episode> {
    let by_title = || {
        let t = w.title?;
        feed.episodes.iter().find(|e| same(&e.title, t))
    };
    let by_date = || {
        let d = w.air_date?.get(..10)?;
        let mut hits = feed
            .episodes
            .iter()
            .filter(|e| e.published_at.as_deref().and_then(|p| p.get(..10)) == Some(d));
        hits.next().filter(|_| hits.next().is_none())
    };
    let by_number = || {
        let n = w.number?;
        feed.episodes
            .iter()
            .find(|e| e.number.is_some_and(|k| f64::from(k) == n))
    };
    by_title().or_else(by_date).or_else(by_number)
}

/// The release row of an episode: its enclosure is what the grab downloads.
pub fn release(e: &Episode) -> Value {
    json!({
        "id": e.guid,
        "title": e.title,
        "downloadUrl": e.enclosure_url,
        "infoUrl": e.link,
        "size": e.size.unwrap_or(0),
        "seeders": 0,
        "leechers": 0,
        "publishDate": e.published_at,
        "qualityName": e.extension().to_uppercase(),
        "allowed": true,
        "blocklisted": false,
        "rejections": [],
        "rank": 0,
        "customFormatScore": 0,
        "sourceId": SOURCE_ID,
        "sourceName": SOURCE_NAME,
    })
}

pub fn latest(feed: &Feed) -> Vec<Value> {
    feed.episodes.iter().take(LATEST).map(release).collect()
}

/// The directory of an episode under the data directory.
pub fn dir(media: u32, item: u32) -> String {
    format!("podcasts-{media}-{item}")
}

/// Downloads the enclosure to `dir/episode.<ext>` unless a whole file is already there.
pub fn fetch(
    t: &impl Transport,
    root: &Path,
    dir: &str,
    url: &str,
    ext: &str,
) -> Result<String, Fail> {
    let name = format!("{dir}/episode.{ext}");
    if root.join(&name).exists() {
        return Ok(name);
    }
    let r = net::follow(t, url).map_err(too_large_or_retry)?;
    let bytes = net::body(r)?;
    if bytes.is_empty() {
        return Err(Fail::Retry("an empty enclosure".into()));
    }
    store::save(root, &name, &bytes).map_err(|e| Fail::Retry(format!("write: {e}")))?;
    Ok(name)
}

fn too_large_or_retry(m: String) -> Fail {
    if m == net::TOO_LARGE {
        Fail::Drop(m)
    } else {
        net::fail(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feed::parse;
    use direct_source::net::Reply;
    use std::cell::RefCell;

    const RSS: &str = include_str!("../tests/fixtures/feed.xml");

    fn feed() -> Feed {
        parse(RSS, "https://example.test/feed.xml").unwrap()
    }

    #[test]
    fn the_unit_is_matched_by_title_then_date_then_number() {
        let f = feed();
        let w = |title, air_date, number| Wanted {
            title,
            air_date,
            number,
        };
        assert_eq!(
            pick(&f, &w(Some(" first "), None, None)).unwrap().title,
            "First"
        );
        assert_eq!(
            pick(&f, &w(Some("renamed"), Some("2026-03-02"), None))
                .unwrap()
                .guid,
            "ep-2"
        );
        assert_eq!(pick(&f, &w(None, None, Some(2.0))).unwrap().guid, "ep-2");
        assert!(pick(&f, &w(Some("nope"), Some("2020-01-01"), Some(9.0))).is_none());
    }

    #[test]
    fn the_release_names_the_enclosure() {
        let r = release(&feed().episodes[0]);
        assert_eq!(r["downloadUrl"], "https://example.test/2.mp3?x=1");
        assert_eq!(r["sourceId"], SOURCE_ID);
        assert_eq!(r["qualityName"], "MP3");
    }

    struct Replay(RefCell<Vec<(u16, String)>>);

    impl Transport for Replay {
        fn get(&self, _: &str) -> Result<Reply, String> {
            let (status, body) = self.0.borrow_mut().remove(0);
            Ok(Reply {
                status,
                location: None,
                retry_after: None,
                body: body.into_bytes(),
            })
        }
    }

    #[test]
    fn the_enclosure_is_saved_once() {
        let d = tempfile::tempdir().unwrap();
        let t = Replay(RefCell::new(vec![(200, "audio".into())]));
        let n = fetch(&t, d.path(), "p-1-2", "https://a.test/x.mp3", "mp3").unwrap();
        assert_eq!(n, "p-1-2/episode.mp3");
        assert_eq!(std::fs::read(d.path().join(&n)).unwrap(), b"audio");
        let none = Replay(RefCell::new(vec![]));
        assert!(fetch(&none, d.path(), "p-1-2", "https://a.test/x.mp3", "mp3").is_ok());
    }

    #[test]
    fn a_gone_enclosure_ends_the_grab_and_an_outage_retries_it() {
        let d = tempfile::tempdir().unwrap();
        let t = Replay(RefCell::new(vec![(404, String::new())]));
        assert!(matches!(
            fetch(&t, d.path(), "p", "https://a.test/x", "mp3"),
            Err(Fail::Drop(_))
        ));
        let t = Replay(RefCell::new(vec![(503, String::new())]));
        assert!(matches!(
            fetch(&t, d.path(), "p", "https://a.test/x", "mp3"),
            Err(Fail::Retry(_))
        ));
    }
}
