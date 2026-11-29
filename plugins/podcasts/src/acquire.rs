//! The acquisition side: the episode enclosure as the one release of an episode, and its download.
use crate::feed::{Episode, Feed};
use direct_source::net::{self, Transport};
use direct_source::{Fail, store};
use fliks_plugin_sdk::bindings::fliks::plugin::types::{
    GrabMethod, QueueEntry, QueueState, UnitRef,
};
use serde::{Deserialize, Serialize};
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

/// The file name of an episode: its title, which is what the core pairs the file to the episode by.
pub fn file_name(title: &str, ext: &str) -> String {
    let clean: String = title
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let stem: String = clean
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(120)
        .collect();
    let stem = stem.trim_matches('.').trim();
    format!("{}.{ext}", if stem.is_empty() { "episode" } else { stem })
}

/// Downloads the enclosure to `dir/<file>` unless a whole file is already there.
pub fn fetch(
    t: &impl Transport,
    root: &Path,
    dir: &str,
    file: &str,
    url: &str,
) -> Result<String, Fail> {
    let name = format!("{dir}/{file}");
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

/// One scheduled grab: the enclosure to download and the unit it fills.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Grab {
    pub media_id: u32,
    pub item_id: u32,
    pub url: String,
    pub title: String,
    pub group: Option<u32>,
    pub number: Option<f64>,
    #[serde(default)]
    pub auto: bool,
}

impl Grab {
    pub fn unit(&self) -> Option<UnitRef> {
        self.number.map(|_| UnitRef {
            group: self.group,
            number: self.number,
            end_number: None,
            label: None,
            absolute: None,
        })
    }

    fn entry(&self, state: QueueState) -> QueueEntry {
        QueueEntry {
            ref_: format!("{SOURCE_ID}:{}:{}", self.media_id, self.item_id),
            media_id: self.media_id,
            unit: self.unit(),
            source_id: SOURCE_ID.into(),
            source_name: SOURCE_NAME.into(),
            title: self.title.clone(),
            quality: crate::feed::extension(&self.url).to_uppercase(),
            method: if self.auto {
                GrabMethod::Auto
            } else {
                GrabMethod::Manual
            },
            info_url: None,
            state,
            progress: 0.0,
            size_bytes: None,
            bytes_per_second: None,
            eta_seconds: None,
            error: None,
        }
    }
}

fn marker(g: &Grab) -> String {
    format!("queue/{}-{}.json", g.media_id, g.item_id)
}

/// Records a transfer under way: `queue.set` is a snapshot of all of them, and calls overlap.
pub fn track(root: &Path, g: &Grab) {
    if let Ok(b) = serde_json::to_vec(g) {
        let _ = store::save(root, &marker(g), &b);
    }
}

pub fn untrack(root: &Path, g: &Grab) {
    let _ = std::fs::remove_file(root.join(marker(g)));
}

/// Drops the markers a day old: a call that died without ending leaves one behind.
pub fn sweep(root: &Path) {
    let day = std::time::Duration::from_secs(24 * 3600);
    for f in std::fs::read_dir(root.join("queue"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let old = f
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > day);
        if old {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

/// The snapshot to state: every transfer under way, then `ended` once with its closing state.
pub fn snapshot(root: &Path, ended: Option<(&Grab, QueueState)>) -> Vec<QueueEntry> {
    let mut out: Vec<QueueEntry> = std::fs::read_dir(root.join("queue"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| serde_json::from_slice::<Grab>(&std::fs::read(f.path()).ok()?).ok())
        .map(|g| g.entry(QueueState::Active))
        .collect();
    if let Some((g, state)) = ended {
        out.retain(|e| e.ref_ != g.entry(state).ref_);
        out.push(g.entry(state));
    }
    out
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
    fn a_day_old_marker_is_swept() {
        let d = tempfile::tempdir().unwrap();
        let g = Grab {
            media_id: 1,
            item_id: 1,
            url: "https://a.test/x.mp3".into(),
            title: "T".into(),
            group: None,
            number: None,
            auto: false,
        };
        track(d.path(), &g);
        sweep(d.path());
        assert_eq!(snapshot(d.path(), None).len(), 1);
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(25 * 3600);
        std::fs::File::options()
            .write(true)
            .open(d.path().join(marker(&g)))
            .unwrap()
            .set_modified(old)
            .unwrap();
        sweep(d.path());
        assert!(snapshot(d.path(), None).is_empty());
    }

    #[test]
    fn the_file_is_named_after_the_title() {
        assert_eq!(file_name("Ep 1: a/b?", "mp3"), "Ep 1 a b.mp3");
        assert_eq!(file_name("...", "m4a"), "episode.m4a");
    }

    #[test]
    fn the_snapshot_lists_the_transfers_under_way_and_the_one_that_ended() {
        let d = tempfile::tempdir().unwrap();
        let g = |item| Grab {
            media_id: 1,
            item_id: item,
            url: "https://a.test/x.mp3".into(),
            title: "T".into(),
            group: None,
            number: Some(3.0),
            auto: true,
        };
        track(d.path(), &g(1));
        track(d.path(), &g(2));
        assert_eq!(snapshot(d.path(), None).len(), 2);
        untrack(d.path(), &g(1));
        let s = snapshot(d.path(), Some((&g(1), QueueState::Imported)));
        assert_eq!(s.len(), 2);
        assert!(
            s.iter()
                .any(|e| e.ref_ == "podcasts:1:1" && e.state == QueueState::Imported)
        );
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
        let n = fetch(&t, d.path(), "p-1-2", "A title.mp3", "https://a.test/x.mp3").unwrap();
        assert_eq!(n, "p-1-2/A title.mp3");
        assert_eq!(std::fs::read(d.path().join(&n)).unwrap(), b"audio");
        let none = Replay(RefCell::new(vec![]));
        assert!(
            fetch(
                &none,
                d.path(),
                "p-1-2",
                "A title.mp3",
                "https://a.test/x.mp3"
            )
            .is_ok()
        );
    }

    #[test]
    fn a_gone_enclosure_ends_the_grab_and_an_outage_retries_it() {
        let d = tempfile::tempdir().unwrap();
        let t = Replay(RefCell::new(vec![(404, String::new())]));
        assert!(matches!(
            fetch(&t, d.path(), "p", "e.mp3", "https://a.test/x"),
            Err(Fail::Drop(_))
        ));
        let t = Replay(RefCell::new(vec![(503, String::new())]));
        assert!(matches!(
            fetch(&t, d.path(), "p", "e.mp3", "https://a.test/x"),
            Err(Fail::Retry(_))
        ));
    }
}
