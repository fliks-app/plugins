//! A podcast feed (RSS 2.0 with the iTunes tags, or Atom) and the records the host reads from it.
use crate::xml::{self, Node};
use chrono::{DateTime, SecondsFormat};
use provider_common::lang::normalize_language_code;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const NS: &str = "fliks.podcasts:feed";
/// The host reads at most this many list elements.
const MAX_ITEMS: usize = 10_000;
const MAX_TEXT: usize = 4000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Show {
    pub title: String,
    pub author: Option<String>,
    pub description: Option<String>,
    pub artwork: Option<String>,
    pub language: Option<String>,
    pub feed_url: String,
    pub episode_count: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Episode {
    pub guid: String,
    pub title: String,
    /// RFC 3339, UTC.
    pub published_at: Option<String>,
    pub duration_seconds: Option<u32>,
    pub enclosure_url: String,
    pub number: Option<u32>,
    pub size: Option<u64>,
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Feed {
    pub show: Show,
    /// As the feed lists them, newest first.
    pub episodes: Vec<Episode>,
}

fn clip(s: String) -> String {
    s.chars().take(MAX_TEXT).collect()
}

fn date(s: &str) -> Option<String> {
    let s = s.trim();
    DateTime::parse_from_rfc2822(s)
        .or_else(|_| DateTime::parse_from_rfc3339(s))
        .ok()
        .map(|d| d.to_utc().to_rfc3339_opts(SecondsFormat::Secs, true))
}

/// `3600`, `62:03` or `1:02:03`, with an optional fraction.
fn duration(s: &str) -> Option<u32> {
    let mut secs = 0u32;
    for part in s.trim().split(':') {
        let n = part.split('.').next()?.trim().parse::<u32>().ok()?;
        secs = secs.checked_mul(60)?.checked_add(n)?;
    }
    Some(secs)
}

fn language(s: Option<String>) -> Option<String> {
    let l = normalize_language_code(s.as_deref());
    (l != "und").then_some(l)
}

fn audible(url: &str, mime: Option<&str>) -> bool {
    match mime {
        Some(m) if !m.trim().is_empty() => m.trim().to_ascii_lowercase().starts_with("audio/"),
        _ => {
            let path = url
                .split(['?', '#'])
                .next()
                .unwrap_or(url)
                .to_ascii_lowercase();
            ["mp3", "m4a", "aac", "ogg", "oga", "opus", "flac", "wav"]
                .iter()
                .any(|e| path.ends_with(&format!(".{e}")))
        }
    }
}

fn http_url(s: &str) -> Option<String> {
    let u = url::Url::parse(s.trim()).ok()?;
    matches!(u.scheme(), "http" | "https").then(|| u.to_string())
}

fn rss_episode(i: &Node) -> Option<Episode> {
    let enc = i.kid("enclosure")?;
    let url = http_url(enc.attr("url")?)?;
    if !audible(&url, enc.attr("type")) {
        return None;
    }
    Some(Episode {
        guid: i.text_of("guid").unwrap_or_else(|| url.clone()),
        title: i.text_of("title").unwrap_or_else(|| "Untitled".into()),
        published_at: i.text_of("pubDate").and_then(|d| date(&d)),
        duration_seconds: i.text_of("itunes:duration").and_then(|d| duration(&d)),
        number: i.text_of("itunes:episode").and_then(|n| n.parse().ok()),
        size: enc.attr("length").and_then(|l| l.trim().parse().ok()),
        link: i.text_of("link").and_then(|l| http_url(&l)),
        enclosure_url: url,
    })
}

fn atom_episode(e: &Node) -> Option<Episode> {
    let enc = e
        .each("link")
        .find(|l| l.attr("rel") == Some("enclosure"))?;
    let url = http_url(enc.attr("href")?)?;
    if !audible(&url, enc.attr("type")) {
        return None;
    }
    let alternate = e
        .each("link")
        .find(|l| matches!(l.attr("rel"), None | Some("alternate")))
        .and_then(|l| http_url(l.attr("href")?));
    Some(Episode {
        guid: e.text_of("id").unwrap_or_else(|| url.clone()),
        title: e.text_of("title").unwrap_or_else(|| "Untitled".into()),
        published_at: e
            .text_of("published")
            .or_else(|| e.text_of("updated"))
            .and_then(|d| date(&d)),
        duration_seconds: None,
        number: None,
        size: enc.attr("length").and_then(|l| l.trim().parse().ok()),
        link: alternate,
        enclosure_url: url,
    })
}

fn rss_show(c: &Node, feed_url: &str) -> Show {
    Show {
        title: c.text_of("title").unwrap_or_default(),
        author: c.text_of("itunes:author").or_else(|| c.text_of("author")),
        description: c
            .text_of("itunes:summary")
            .or_else(|| c.text_of("description"))
            .map(clip),
        artwork: c
            .kid("itunes:image")
            .and_then(|i| i.attr("href"))
            .map(str::to_owned)
            .or_else(|| c.kid("image").and_then(|i| i.text_of("url")))
            .and_then(|u| http_url(&u)),
        language: language(c.text_of("language")),
        feed_url: feed_url.to_owned(),
        episode_count: None,
    }
}

fn atom_show(f: &Node, feed_url: &str) -> Show {
    Show {
        title: f.text_of("title").unwrap_or_default(),
        author: f.kid("author").and_then(|a| a.text_of("name")),
        description: f.text_of("subtitle").map(clip),
        artwork: f
            .text_of("logo")
            .or_else(|| f.text_of("icon"))
            .and_then(|u| http_url(&u)),
        language: language(f.attr("xml:lang").map(str::to_owned)),
        feed_url: feed_url.to_owned(),
        episode_count: None,
    }
}

/// The show and its audio episodes; a feed with neither a channel nor entries is refused.
pub fn parse(body: &str, feed_url: &str) -> Result<Feed, String> {
    let root = xml::parse(body)?;
    let (mut show, mut episodes) = match root.name.as_str() {
        "rss" => {
            let c = root.kid("channel").ok_or("the feed has no channel")?;
            (
                rss_show(c, feed_url),
                c.each("item").filter_map(rss_episode).collect::<Vec<_>>(),
            )
        }
        "feed" => (
            atom_show(&root, feed_url),
            root.each("entry").filter_map(atom_episode).collect(),
        ),
        _ => return Err("not an RSS or Atom feed".into()),
    };
    if show.title.is_empty() {
        return Err("the feed has no title".into());
    }
    episodes.truncate(MAX_ITEMS);
    show.episode_count = u32::try_from(episodes.len()).ok();
    Ok(Feed { show, episodes })
}

/// A record without its null keys: the host reads an optional key as absent, never as null.
fn compact(v: Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(m.into_iter().filter(|(_, v)| !v.is_null()).collect()),
        v => v,
    }
}

fn https(u: Option<&str>) -> Option<&str> {
    u.filter(|u| u.starts_with("https://"))
}

impl Show {
    /// The show as a `search` hit and as the `work` record (`provider-plugins.md` rule 64).
    pub fn record(&self) -> Value {
        compact(json!({
            "externalId": self.feed_url,
            "title": self.title.chars().take(500).collect::<String>(),
            "author": self.author,
            "description": self.description,
            "artwork": https(self.artwork.as_deref()),
            "language": self.language,
            "feedUrl": https(Some(&self.feed_url)),
            "episodeCount": self.episode_count,
            "mediaType": "podcast",
        }))
    }
}

impl Episode {
    /// One `children` object (rule 65); none when the feed gave no date or an unusable guid, which
    /// the host would drop.
    pub fn record(&self) -> Option<Value> {
        let guid_ok = !self.guid.is_empty() && self.guid.len() <= 2048;
        let published = self.published_at.as_deref().filter(|_| guid_ok)?;
        Some(compact(json!({
            "guid": self.guid,
            "title": self.title,
            "publishedAt": published,
            "durationSeconds": self.duration_seconds.filter(|d| (1..=604_800).contains(d)),
            "enclosureUrl": https(Some(&self.enclosure_url)),
            "number": self.number,
        })))
    }

    pub fn extension(&self) -> &'static str {
        extension(&self.enclosure_url)
    }
}

/// The audio extension the library recognises, from the enclosure's path; mp3 when it names none.
pub fn extension(url: &str) -> &'static str {
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    ["m4a", "aac", "ogg", "oga", "opus", "flac", "wav"]
        .into_iter()
        .find(|e| path.ends_with(&format!(".{e}")))
        .unwrap_or("mp3")
}

#[cfg(test)]
mod tests {
    use super::*;

    const RSS: &str = include_str!("../tests/fixtures/feed.xml");
    const ATOM: &str = include_str!("../tests/fixtures/atom.xml");

    #[test]
    fn an_rss_feed_gives_the_show_and_its_audio_episodes() {
        let f = parse(RSS, "https://example.test/feed.xml").unwrap();
        assert_eq!(f.show.title, "The Show");
        assert_eq!(f.show.author.as_deref(), Some("Someone"));
        assert_eq!(f.show.language.as_deref(), Some("en"));
        assert_eq!(
            f.show.artwork.as_deref(),
            Some("https://example.test/art.jpg")
        );
        assert_eq!(f.episodes.len(), 2, "the video enclosure is left out");
        let e = &f.episodes[0];
        assert_eq!(e.guid, "ep-2");
        assert_eq!(e.title, "Second & last");
        assert_eq!(e.published_at.as_deref(), Some("2026-03-02T08:00:00Z"));
        assert_eq!(e.duration_seconds, Some(3723));
        assert_eq!(e.number, Some(2));
        assert_eq!(e.size, Some(1234));
        assert_eq!(f.episodes[1].guid, "https://example.test/1.m4a");
        assert_eq!(f.episodes[1].extension(), "m4a");
    }

    #[test]
    fn an_atom_feed_reads_its_enclosure_links() {
        let f = parse(ATOM, "https://example.test/atom").unwrap();
        assert_eq!(f.show.title, "Atom Show");
        assert_eq!(f.episodes.len(), 1);
        assert_eq!(
            f.episodes[0].published_at.as_deref(),
            Some("2026-01-05T10:00:00Z")
        );
    }

    #[test]
    fn durations_come_in_three_shapes() {
        assert_eq!(duration("3600"), Some(3600));
        assert_eq!(duration("62:03"), Some(3723));
        assert_eq!(duration("1:02:03.5"), Some(3723));
        assert_eq!(duration("long"), None);
    }

    #[test]
    fn a_page_that_is_not_a_feed_is_refused() {
        assert!(parse("<html><body/></html>", "https://a.test/").is_err());
    }

    #[test]
    fn the_work_record_carries_the_feed_as_its_id() {
        let f = parse(RSS, "https://example.test/feed.xml").unwrap();
        let r = f.show.record();
        assert_eq!(r["feedUrl"], "https://example.test/feed.xml");
        assert_eq!(r["externalId"], "https://example.test/feed.xml");
        assert_eq!(r["mediaType"], "podcast");
        assert_eq!(r["episodeCount"], 2);
        assert!(r.get("ids").is_none() && r.get("overview").is_none());
        let e = f.episodes[0].record().unwrap();
        assert_eq!(e["enclosureUrl"], f.episodes[0].enclosure_url);
        let http = Show {
            feed_url: "http://a.test/f".into(),
            artwork: Some("http://a.test/a.jpg".into()),
            ..f.show
        };
        let r = http.record();
        assert_eq!(r["externalId"], "http://a.test/f");
        assert!(r.get("feedUrl").is_none() && r.get("artwork").is_none());
    }
}
