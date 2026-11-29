//! The MDBList REST API (https://api.mdblist.com): the key travels as the `apikey` query parameter.
use fliks_plugin_sdk::bindings::wasi::http::types::Method;
use fliks_plugin_sdk::time::rfc3339;
use serde_json::{Map, Value, json};
use std::time::Duration;
use watched_sync::http::{Call, send};
use watched_sync::{R, Service, Sink, UNAUTHORIZED, WatchPlay};

const BASE: &str = "https://api.mdblist.com";
const PAGE: u32 = 1000;
/// Pages per run; a longer history resumes where it stopped on the next run.
const MAX_PAGES: u32 = 30;
/// Reads stay far under the 1 000 per 5 minutes cap; writes (300 per 5 minutes) get a full second.
const READ_GAP: Duration = Duration::from_millis(250);
const WRITE_GAP: Duration = Duration::from_secs(1);

pub struct Mdblist;

const UA: &str = concat!("Fliks-MDBList/", env!("CARGO_PKG_VERSION"));

fn key(auth: &Value) -> R<&str> {
    auth["apiKey"]
        .as_str()
        .ok_or_else(|| "no API key stored".to_owned())
}

fn call(method: Method, path: &str, key: &str, query: &str, body: Option<&Value>) -> R<Value> {
    let url = format!("{BASE}{path}?apikey={key}{query}");
    let gap = if body.is_some() { WRITE_GAP } else { READ_GAP };
    let r = send(
        &Call {
            method,
            url: &url,
            headers: &[],
            body,
            user_agent: UA,
        },
        gap,
    )?;
    match r.status {
        200..=299 => Ok(r.body),
        429 => Err(format!(
            "MDBList: {}",
            r.body["error"].as_str().unwrap_or("rate limited")
        )),
        401 | 403 => Err(UNAUTHORIZED.to_owned()),
        s => Err(format!("MDBList answered {s}")),
    }
}

/// Where a pull stands: a listing (`/sync/watched`, movies then episodes) or the journal replay.
/// `start` is the server time taken before the first read and becomes the next cursor.
#[derive(Debug, PartialEq)]
struct State {
    full: bool,
    kind: &'static str,
    start: String,
    cursor: String,
}

impl State {
    fn encode(&self) -> String {
        let mode = if self.full { "full" } else { "journal" };
        format!("{mode}|{}|{}|{}", self.kind, self.start, self.cursor)
    }

    fn decode(s: &str) -> Option<State> {
        let mut f = s.splitn(4, '|');
        let full = match f.next()? {
            "full" => true,
            "journal" => false,
            _ => return None,
        };
        let kind = match f.next()? {
            "episode" => "episode",
            _ => "movie",
        };
        Some(State {
            full,
            kind,
            start: f.next()?.to_owned(),
            cursor: f.next()?.to_owned(),
        })
    }

    /// The state after a page, `None` once the whole listing was read.
    fn next(&self, next_cursor: &str) -> Option<State> {
        let (kind, cursor) = match (next_cursor.is_empty(), self.full, self.kind) {
            (false, _, _) => (self.kind, next_cursor.to_owned()),
            (true, true, "movie") => ("episode", String::new()),
            (true, ..) => return None,
        };
        Some(State {
            full: self.full,
            kind,
            start: self.start.clone(),
            cursor,
        })
    }
}

/// The server clock, read before a listing so nothing done during it is missed by the next journal.
fn server_time(k: &str) -> R<String> {
    let body = call(Method::Get, "/sync/journal", k, "&limit=1", None)?;
    body["server_time"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "MDBList sent no server time".to_owned())
}

fn enc(s: &str) -> String {
    s.replace('+', "%2B")
}

impl Service for Mdblist {
    const NAME: &'static str = "mdblist";
    // At most 200 shows per POST; a batch never holds more shows than plays.
    const PUSH_BATCH: u32 = 100;

    fn api_key_link(k: &str) -> R<Value> {
        if !k.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err("This is not an MDBList API key".into());
        }
        call(Method::Get, "/user", k, "", None).map_err(|e| {
            if e == UNAUTHORIZED {
                "MDBList does not accept this API key".to_owned()
            } else {
                e
            }
        })?;
        Ok(json!({ "apiKey": k }))
    }

    fn account(auth: &Value) -> R<Option<String>> {
        let body = call(Method::Get, "/user", key(auth)?, "", None)?;
        Ok(body["user_id"].as_u64().map(|n| n.to_string()))
    }

    fn pull(
        auth: &Value,
        since: Option<&str>,
        resume: Option<&str>,
        sink: &mut Sink,
    ) -> R<Option<String>> {
        let k = key(auth)?;
        let mut st = match (resume.and_then(State::decode), since) {
            (Some(s), _) => s,
            (None, Some(_)) => State {
                full: false,
                kind: "movie",
                start: String::new(),
                cursor: String::new(),
            },
            (None, None) => State {
                full: true,
                kind: "movie",
                start: server_time(k)?,
                cursor: String::new(),
            },
        };
        for _ in 0..MAX_PAGES {
            let body = if st.full {
                let q = format!("&mediatype={}&limit={PAGE}&cursor={}", st.kind, st.cursor);
                call(Method::Get, "/sync/watched", k, &q, None)?
            } else {
                let mut q = format!("&limit={PAGE}");
                match (st.cursor.is_empty(), since) {
                    (false, _) => q.push_str(&format!("&cursor={}", st.cursor)),
                    (true, Some(s)) => q.push_str(&format!("&since={}", enc(s))),
                    (true, None) => {}
                }
                let body = call(Method::Get, "/sync/journal", k, &q, None)?;
                if body["requires_full_sync"].as_bool() == Some(true) {
                    st = State {
                        full: true,
                        kind: "movie",
                        start: server_time(k)?,
                        cursor: String::new(),
                    };
                    continue;
                }
                if st.start.is_empty() {
                    st.start = body["server_time"]
                        .as_str()
                        .ok_or("MDBList sent no server time")?
                        .to_owned();
                }
                body
            };
            let mut plays = Vec::new();
            if st.full {
                parse_page(&body, st.kind, &mut plays);
            } else {
                parse_journal(&body, &mut plays);
            }
            let next_cursor: String = body["pagination"]["next_cursor"]
                .as_str()
                .unwrap_or_default()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || "-_=".contains(*c))
                .collect();
            let next = st.next(&next_cursor);
            sink.apply(&plays, next.as_ref().map(State::encode).as_deref())?;
            match next {
                Some(n) => st = n,
                None => return Ok(Some(st.start)),
            }
        }
        Err("MDBList history is too long for one run, continuing next run".into())
    }

    fn push(auth: &Value, plays: &[WatchPlay]) -> R<()> {
        let body = push_body(plays);
        if body.as_object().is_some_and(|o| o.is_empty()) {
            return Ok(());
        }
        call(Method::Post, "/sync/watched", key(auth)?, "", Some(&body)).map(|_| ())
    }
}

/// `ids` object from `providers` (numeric except imdb); `None` without any.
fn ids_json<'a>(get: impl Fn(&str) -> Option<&'a str>, providers: &[&str]) -> Option<Value> {
    let mut m = Map::new();
    for &p in providers {
        let Some(v) = get(p) else { continue };
        if p == "imdb" {
            m.insert(p.into(), v.into());
        } else if let Ok(n) = v.parse::<u64>() {
            m.insert(p.into(), n.into());
        }
    }
    (!m.is_empty()).then_some(Value::Object(m))
}

/// A show's ids and, per season number, its episodes.
type Show = (Value, Vec<(u32, Vec<Value>)>);

fn push_body(plays: &[WatchPlay]) -> Value {
    let mut movies = Vec::new();
    // (show ids, season, [(episode, watched_at)]) in first-seen order.
    let mut shows: Vec<Show> = Vec::new();
    // Episodes MDBList matches by their own tmdb or tvdb id.
    let mut episodes = Vec::new();
    for p in plays {
        let at = rfc3339(p.played_at_ms);
        if p.season.is_some() || p.episode.is_some() {
            let own = ids_json(|k| p.episode_id(k), &["tmdb", "tvdb"]);
            if let Some(ids) = own {
                episodes.push(json!({ "ids": ids, "watched_at": at }));
                continue;
            }
        }
        let Some(ids) = ids_json(|k| p.id(k), &["tmdb", "tvdb", "imdb"]) else {
            continue;
        };
        match (p.season, p.episode) {
            (None, None) => movies.push(json!({ "ids": ids, "watched_at": at })),
            (Some(s), Some(e)) => {
                let i = shows
                    .iter()
                    .position(|(x, _)| *x == ids)
                    .unwrap_or_else(|| {
                        shows.push((ids, Vec::new()));
                        shows.len() - 1
                    });
                let seasons = &mut shows[i].1;
                let j = seasons
                    .iter()
                    .position(|(n, _)| *n == s)
                    .unwrap_or_else(|| {
                        seasons.push((s, Vec::new()));
                        seasons.len() - 1
                    });
                seasons[j].1.push(json!({ "number": e, "watched_at": at }));
            }
            _ => {}
        }
    }
    let mut body = Map::new();
    if !movies.is_empty() {
        body.insert("movies".into(), movies.into());
    }
    if !shows.is_empty() {
        let shows: Vec<Value> = shows
            .into_iter()
            .map(|(ids, seasons)| {
                let seasons: Vec<Value> = seasons
                    .into_iter()
                    .map(|(n, eps)| json!({ "number": n, "episodes": eps }))
                    .collect();
                json!({ "ids": ids, "seasons": seasons })
            })
            .collect();
        body.insert("shows".into(), shows.into());
    }
    if !episodes.is_empty() {
        body.insert("episodes".into(), episodes.into());
    }
    Value::Object(body)
}

fn external_ids(ids: &Value) -> Vec<fliks_plugin_sdk::ExternalId> {
    let mut out = Vec::new();
    for p in ["tmdb", "tvdb", "imdb"] {
        let v = match &ids[p] {
            Value::String(s) if !s.is_empty() => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => continue,
        };
        out.push(fliks_plugin_sdk::ExternalId {
            provider: p.into(),
            value: v,
        });
    }
    out
}

fn parse_page(body: &Value, kind: &str, out: &mut Vec<WatchPlay>) {
    let key = if kind == "movie" {
        "movies"
    } else {
        "episodes"
    };
    for item in body[key].as_array().into_iter().flatten() {
        let Some(at) = ["watched_at", "last_watched_at"]
            .iter()
            .find_map(|f| item[*f].as_str())
            .and_then(parse_ms)
        else {
            continue;
        };
        let (ids, season, episode, episode_ids) = if kind == "movie" {
            (external_ids(&item["movie"]["ids"]), None, None, Vec::new())
        } else {
            let e = &item["episode"];
            let (Some(s), Some(n)) = (e["season"].as_u64(), e["number"].as_u64()) else {
                continue;
            };
            (
                external_ids(&e["show"]["ids"]),
                Some(s as u32),
                Some(n as u32),
                external_ids(&e["ids"]),
            )
        };
        if !ids.is_empty() {
            out.push(WatchPlay {
                ids,
                episode_ids,
                season,
                episode,
                played_at_ms: at,
            });
        }
    }
}

/// Journal rows that add a watched movie or episode; removals and show/season rows are ignored.
fn parse_journal(body: &Value, out: &mut Vec<WatchPlay>) {
    for row in body["journal"].as_array().into_iter().flatten() {
        if row["category"] != "watched" || row["status"] != "added" {
            continue;
        }
        let (season, episode) = match row["item_type"].as_str() {
            Some("movie") => (None, None),
            Some("episode") => match (row["season"].as_u64(), row["episode"].as_u64()) {
                (Some(s), Some(e)) => (u32::try_from(s).ok(), u32::try_from(e).ok()),
                _ => continue,
            },
            _ => continue,
        };
        let Some(at) = ["value_at", "action_at"]
            .iter()
            .find_map(|f| row[*f].as_str())
            .and_then(parse_ms)
        else {
            continue;
        };
        let ids = external_ids(&row["ids"]);
        let episode_ids = external_ids(&json!({
            "tmdb": row["episode_tmdb_id"], "tvdb": row["episode_tvdb_id"]
        }));
        if !ids.is_empty() {
            out.push(WatchPlay {
                ids,
                episode_ids,
                season,
                episode,
                played_at_ms: at,
            });
        }
    }
}

/// `2025-10-21T12:00:00Z`, with optional fraction and `+hh:mm` offset, to Unix ms.
fn parse_ms(s: &str) -> Option<i64> {
    let (date, rest) = s.split_once(['T', ' '])?;
    let mut d = date.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let split = rest.find(['Z', '+', '-']).unwrap_or(rest.len());
    let (time, zone) = rest.split_at(split);
    let mut t = time.split(':');
    let h: i64 = t.next()?.parse().ok()?;
    let mi: i64 = t.next()?.parse().ok()?;
    let sec_s = t.next().unwrap_or("0");
    let secs: f64 = sec_s.parse().ok()?;
    let off = match zone.as_bytes().first() {
        Some(b'+' | b'-') => {
            let sign = if zone.starts_with('-') { -1 } else { 1 };
            let (oh, om) = zone[1..].split_once(':').unwrap_or((&zone[1..], "0"));
            sign * (oh.parse::<i64>().ok()? * 60 + om.parse::<i64>().ok()?)
        }
        _ => 0,
    };
    // Days from civil (Howard Hinnant).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(((days * 24 + h) * 60 + mi - off) * 60_000 + (secs * 1000.0).round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fliks_plugin_sdk::ExternalId;

    fn id(p: &str, v: &str) -> ExternalId {
        ExternalId {
            provider: p.into(),
            value: v.into(),
        }
    }

    #[test]
    fn parses_timestamps() {
        assert_eq!(parse_ms("2025-10-21T12:00:00Z"), Some(1_761_048_000_000));
        assert_eq!(
            parse_ms("2025-10-21T14:00:00.500+02:00"),
            Some(1_761_048_000_500)
        );
        assert_eq!(parse_ms("nope"), None);
    }

    #[test]
    fn parses_a_page() {
        let movies = json!({ "movies": [
            { "watched_at": "2025-10-21T12:00:00Z", "movie": { "ids": { "imdb": "tt0372784", "tmdb": 272 } } },
            { "watched_at": null, "movie": { "ids": { "tmdb": 1 } } }
        ]});
        let mut out = Vec::new();
        parse_page(&movies, "movie", &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id("tmdb"), Some("272"));
        assert_eq!(out[0].id("imdb"), Some("tt0372784"));
        assert_eq!(out[0].season, None);

        let eps = json!({ "episodes": [{ "last_watched_at": "2025-10-21T12:00:00Z",
            "episode": { "season": 2, "number": 5, "ids": { "tmdb": 62085, "tvdb": null }, "show": { "ids": { "tmdb": 1396, "tvdb": 81189 } } } }]});
        let mut out = Vec::new();
        parse_page(&eps, "episode", &mut out);
        assert_eq!((out[0].season, out[0].episode), (Some(2), Some(5)));
        assert_eq!(out[0].id("tvdb"), Some("81189"));
        assert_eq!(out[0].episode_id("tmdb"), Some("62085"));
    }

    #[test]
    fn parses_the_journal() {
        let body = json!({ "journal": [
            { "category": "watched", "item_type": "movie", "status": "added", "action_at": "2025-10-22T00:00:00Z",
              "value_at": "2025-10-21T12:00:00Z", "ids": { "tmdb": 272 } },
            { "category": "watched", "item_type": "movie", "status": "removed", "action_at": "2025-10-22T00:00:00Z", "ids": { "tmdb": 1 } },
            { "category": "rated", "item_type": "movie", "status": "added", "action_at": "2025-10-22T00:00:00Z", "ids": { "tmdb": 2 } },
            { "category": "watched", "item_type": "show", "status": "added", "action_at": "2025-10-22T00:00:00Z", "ids": { "tmdb": 3 } },
            { "category": "watched", "item_type": "episode", "status": "added", "action_at": "2025-10-21T12:00:00Z",
              "season": 2, "episode": 5, "ids": { "tmdb": 1396 }, "episode_tmdb_id": 62085 }
        ]});
        let mut out = Vec::new();
        parse_journal(&body, &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].played_at_ms, 1_761_048_000_000);
        assert_eq!((out[1].season, out[1].episode), (Some(2), Some(5)));
        assert_eq!(out[1].id("tmdb"), Some("1396"));
        assert_eq!(out[1].episode_id("tmdb"), Some("62085"));
    }

    #[test]
    fn walks_the_states() {
        let full = State {
            full: true,
            kind: "movie",
            start: "2025-10-21T12:00:00+00:00".into(),
            cursor: String::new(),
        };
        assert_eq!(
            State::decode(&full.encode()).unwrap().encode(),
            full.encode()
        );
        let eps = full.next("").unwrap();
        assert_eq!((eps.kind, eps.cursor.as_str()), ("episode", ""));
        assert_eq!(eps.next("abc").unwrap().cursor, "abc");
        assert_eq!(eps.next(""), None);
        let journal = State { full: false, ..eps };
        assert_eq!(journal.next(""), None);
        assert_eq!(State::decode("bogus|x|y|z"), None);
    }

    #[test]
    fn builds_the_push_body() {
        let plays = [
            WatchPlay {
                ids: vec![id("tmdb", "272")],
                episode_ids: vec![],
                season: None,
                episode: None,
                played_at_ms: 1_761_048_000_000,
            },
            WatchPlay {
                ids: vec![id("tmdb", "1396")],
                episode_ids: vec![],
                season: Some(1),
                episode: Some(1),
                played_at_ms: 1_761_048_000_000,
            },
            WatchPlay {
                ids: vec![id("tmdb", "1396")],
                episode_ids: vec![],
                season: Some(1),
                episode: Some(2),
                played_at_ms: 1_761_048_000_000,
            },
            WatchPlay {
                ids: vec![],
                episode_ids: vec![],
                season: None,
                episode: None,
                played_at_ms: 0,
            },
        ];
        let b = push_body(&plays);
        assert_eq!(b["movies"].as_array().unwrap().len(), 1);
        assert_eq!(b["movies"][0]["ids"]["tmdb"], 272);
        assert_eq!(b["shows"].as_array().unwrap().len(), 1);
        assert_eq!(
            b["shows"][0]["seasons"][0]["episodes"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(b["shows"][0]["seasons"][0]["episodes"][1]["number"], 2);
        assert_eq!(push_body(&plays[3..]), json!({}));

        let own = WatchPlay {
            episode_ids: vec![id("tmdb", "62085"), id("imdb", "tt1")],
            ..plays[1].clone()
        };
        let b = push_body(&[own]);
        assert_eq!(b["episodes"][0]["ids"], json!({ "tmdb": 62085 }));
        assert!(b.get("shows").is_none());
    }
}
