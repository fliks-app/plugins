//! The MDBList REST API (https://api.mdblist.com): the key travels as the `apikey` query parameter.
use fliks_plugin_sdk::bindings::wasi::http::types::Method;
use fliks_plugin_sdk::time::rfc3339;
use serde_json::{Map, Value, json};
use std::time::Duration;
use watched_sync::http::{Call, send};
use watched_sync::{Pulled, R, Service, WatchPlay};

const BASE: &str = "https://api.mdblist.com";
const PAGE: u32 = 1000;
/// Pages per media type and run; a history past 30 000 items fails loudly instead of syncing partly.
const MAX_PAGES: u32 = 30;
/// Reads stay far under the 1 000 per 5 minutes cap; writes (300 per 5 minutes) get a full second.
const READ_GAP: Duration = Duration::from_millis(250);
const WRITE_GAP: Duration = Duration::from_secs(1);

pub struct Mdblist;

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
        },
        gap,
    )?;
    match r.status {
        200..=299 => Ok(r.body),
        429 => Err(format!(
            "MDBList: {}",
            r.body["error"].as_str().unwrap_or("rate limited")
        )),
        401 | 403 => Err("MDBList refused the API key".into()),
        s => Err(format!("MDBList answered {s}")),
    }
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
            if e.contains("API key") {
                "MDBList does not accept this API key".to_owned()
            } else {
                e
            }
        })?;
        Ok(json!({ "apiKey": k }))
    }

    fn pull(auth: &Value, since: Option<&str>) -> R<Pulled> {
        let k = key(auth)?;
        let mut plays = Vec::new();
        for kind in ["movie", "episode"] {
            let mut cursor = String::new();
            for page in 0.. {
                if page == MAX_PAGES {
                    return Err("MDBList history is too long for one run".into());
                }
                let mut q = format!("&mediatype={kind}&limit={PAGE}&cursor={cursor}");
                if let Some(s) = since {
                    q.push_str(&format!("&since={}", s.replace('+', "%2B")));
                }
                let body = call(Method::Get, "/sync/watched", k, &q, None)?;
                parse_page(&body, kind, &mut plays);
                match body["pagination"]["next_cursor"].as_str() {
                    Some(c) if !c.is_empty() => {
                        cursor = c
                            .chars()
                            .filter(|c| c.is_ascii_alphanumeric() || "-_=".contains(*c))
                            .collect()
                    }
                    _ => break,
                }
            }
        }
        let cursor = plays.iter().map(|p| p.played_at_ms).max().map(rfc3339);
        Ok(Pulled { plays, cursor })
    }

    fn push(auth: &Value, plays: &[WatchPlay]) -> R<()> {
        let body = push_body(plays);
        if body.as_object().is_some_and(|o| o.is_empty()) {
            return Ok(());
        }
        call(Method::Post, "/sync/watched", key(auth)?, "", Some(&body)).map(|_| ())
    }
}

/// `ids` object for the three providers MDBList and the core share; `None` without any.
fn ids_json(play: &WatchPlay) -> Option<Value> {
    let mut m = Map::new();
    for p in ["tmdb", "tvdb", "imdb"] {
        let Some(v) = play.id(p) else { continue };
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
    for p in plays {
        let Some(ids) = ids_json(p) else { continue };
        let at = rfc3339(p.played_at_ms);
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
        let (ids, season, episode) = if kind == "movie" {
            (external_ids(&item["movie"]["ids"]), None, None)
        } else {
            let e = &item["episode"];
            let (Some(s), Some(n)) = (e["season"].as_u64(), e["number"].as_u64()) else {
                continue;
            };
            (
                external_ids(&e["show"]["ids"]),
                Some(s as u32),
                Some(n as u32),
            )
        };
        if !ids.is_empty() {
            out.push(WatchPlay {
                ids,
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
            "episode": { "season": 2, "number": 5, "show": { "ids": { "tmdb": 1396, "tvdb": 81189 } } } }]});
        let mut out = Vec::new();
        parse_page(&eps, "episode", &mut out);
        assert_eq!((out[0].season, out[0].episode), (Some(2), Some(5)));
        assert_eq!(out[0].id("tvdb"), Some("81189"));
    }

    #[test]
    fn builds_the_push_body() {
        let plays = [
            WatchPlay {
                ids: vec![id("tmdb", "272")],
                season: None,
                episode: None,
                played_at_ms: 1_761_048_000_000,
            },
            WatchPlay {
                ids: vec![id("tmdb", "1396")],
                season: Some(1),
                episode: Some(1),
                played_at_ms: 1_761_048_000_000,
            },
            WatchPlay {
                ids: vec![id("tmdb", "1396")],
                season: Some(1),
                episode: Some(2),
                played_at_ms: 1_761_048_000_000,
            },
            WatchPlay {
                ids: vec![],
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
    }
}
