//! Simkl AUTH V1 PIN flow and the sync endpoints (https://api.simkl.org).
use fliks_plugin_sdk::bindings::wasi::http::types::Method;
use fliks_plugin_sdk::{ExternalId, host, time};
use serde_json::{Value, json};
use std::time::Duration;
use watched_sync::http::{Call, send};
use watched_sync::{Device, Poll, Pulled, R, Service, WatchPlay};

const API: &str = "https://api.simkl.com";
const APP: &str = concat!("app-name=fliks&app-version=", env!("CARGO_PKG_VERSION"));
/// 10 GET/s and 1 POST/s are the documented limits.
const GET_GAP: Duration = Duration::from_millis(150);
const POST_GAP: Duration = Duration::from_millis(1100);
/// Watchlist statuses that can hold watched episodes.
const SHOW_STATUSES: [&str; 4] = ["watching", "completed", "hold", "dropped"];

pub struct Simkl;

fn client_id() -> R<String> {
    let keys = ["clientId".to_owned()];
    host::config_get(Some(&keys))
        .map_err(|e| format!("{}: {}", e.code, e.message))?
        .into_iter()
        .find(|(k, _)| k == "clientId")
        .map(|(_, v)| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "the Simkl client id is not configured".to_owned())
}

fn enc(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

/// `query` is already encoded; the client id and app parameters are appended.
fn url(path: &str, query: &str, client: &str) -> String {
    let q = if query.is_empty() {
        String::new()
    } else {
        format!("{query}&")
    };
    format!("{API}{path}?{q}client_id={}&{APP}", enc(client))
}

fn call(
    method: Method,
    path: &str,
    query: &str,
    token: Option<&str>,
    body: Option<&Value>,
) -> R<watched_sync::http::Reply> {
    let client = client_id()?;
    let mut headers = vec![("simkl-api-key", client.clone())];
    if let Some(t) = token {
        headers.push(("authorization", format!("Bearer {t}")));
    }
    let gap = if body.is_some() { POST_GAP } else { GET_GAP };
    let u = url(path, query, &client);
    send(
        &Call {
            method,
            url: &u,
            headers: &headers,
            body,
        },
        gap,
    )
}

fn token(auth: &Value) -> R<&str> {
    auth["accessToken"]
        .as_str()
        .ok_or_else(|| "no access token".to_owned())
}

fn fail(what: &str, status: u16, body: &Value) -> String {
    let m = body["message"]
        .as_str()
        .or(body["error"].as_str())
        .unwrap_or("");
    format!("simkl {what}: HTTP {status} {m}")
}

fn parse_device(body: &Value) -> R<Device> {
    let user_code = body["user_code"]
        .as_str()
        .ok_or("simkl sent no PIN")?
        .to_owned();
    Ok(Device {
        device_code: user_code.clone(),
        user_code,
        verification_url: body["verification_url"]
            .as_str()
            .or(body["verification_uri"].as_str())
            .unwrap_or("https://simkl.com/pin")
            .to_owned(),
        interval: body["interval"].as_u64().map_or(5, |v| v as u32),
        expires_in: body["expires_in"].as_u64().map_or(900, |v| v as u32),
    })
}

fn parse_poll(body: &Value) -> Poll {
    if body["result"] == "OK"
        && let Some(t) = body["access_token"].as_str()
    {
        return Poll::Linked(json!({ "accessToken": t }));
    }
    let pending = body["message"]
        .as_str()
        .is_some_and(|m| m.to_lowercase().contains("pending"));
    if pending {
        Poll::Pending { interval: None }
    } else {
        Poll::Expired
    }
}

/// Milliseconds since the epoch of `YYYY-MM-DDTHH:MM:SS[.fff](Z or +hh:mm)`.
fn parse_ms(s: &str) -> Option<i64> {
    let (date, rest) = s.split_once(['T', ' '])?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let split = rest.find(['Z', '+', '-']).unwrap_or(rest.len());
    let (clock, zone) = rest.split_at(split);
    let mut c = clock.split(':');
    let (h, mi) = (
        c.next()?.parse::<i64>().ok()?,
        c.next()?.parse::<i64>().ok()?,
    );
    let sec: f64 = c.next().unwrap_or("0").parse().ok()?;
    let offset = match zone.as_bytes().first() {
        None | Some(b'Z') => 0,
        Some(sign) => {
            let (oh, om) = zone[1..].split_once(':')?;
            let v = oh.parse::<i64>().ok()? * 60 + om.parse::<i64>().ok()?;
            if *sign == b'-' { -v } else { v }
        }
    };
    // Howard Hinnant's days_from_civil.
    let (y, mp) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(((days * 24 + h) * 60 + mi - offset) * 60_000 + (sec * 1000.0).round() as i64)
}

fn ids_of(item: &Value) -> Vec<ExternalId> {
    ["tmdb", "tvdb", "imdb"]
        .iter()
        .filter_map(|p| {
            let v = &item["ids"][p];
            let value = v
                .as_str()
                .map(str::to_owned)
                .or_else(|| v.as_i64().map(|n| n.to_string()))?;
            (!value.is_empty() && value != "0").then(|| ExternalId {
                provider: (*p).to_owned(),
                value,
            })
        })
        .collect()
}

/// Movies come from the `movie` object of `completed` rows.
fn movie_plays(body: &Value) -> Vec<WatchPlay> {
    let mut out = vec![];
    for row in body["movies"].as_array().into_iter().flatten() {
        let ids = ids_of(&row["movie"]);
        let Some(at) = row["last_watched_at"].as_str().and_then(parse_ms) else {
            continue;
        };
        if !ids.is_empty() && row["status"] == "completed" {
            out.push(WatchPlay {
                ids,
                season: None,
                episode: None,
                played_at_ms: at,
            });
        }
    }
    out
}

/// One play per watched episode; an episode without its own `watched_at` takes the show's `last_watched_at`.
fn episode_plays(body: &Value) -> Vec<WatchPlay> {
    let mut out = vec![];
    for row in body["shows"].as_array().into_iter().flatten() {
        let ids = ids_of(&row["show"]);
        if ids.is_empty() {
            continue;
        }
        let last = row["last_watched_at"].as_str().and_then(parse_ms);
        for s in row["seasons"].as_array().into_iter().flatten() {
            let Some(season) = s["number"].as_u64().map(|n| n as u32) else {
                continue;
            };
            for e in s["episodes"].as_array().into_iter().flatten() {
                let at = e["watched_at"].as_str().and_then(parse_ms).or(last);
                if let (Some(episode), Some(at)) = (e["number"].as_u64(), at) {
                    out.push(WatchPlay {
                        ids: ids.clone(),
                        season: Some(season),
                        episode: Some(episode as u32),
                        played_at_ms: at,
                    });
                }
            }
        }
    }
    out
}

fn push_body(plays: &[WatchPlay]) -> Value {
    let (mut movies, mut shows) = (vec![], vec![]);
    for p in plays {
        let mut ids = serde_json::Map::new();
        for i in &p.ids {
            ids.insert(i.provider.clone(), json!(i.value));
        }
        if ids.is_empty() {
            continue;
        }
        let at = time::rfc3339(p.played_at_ms);
        match (p.season, p.episode) {
            (Some(s), Some(e)) => shows.push(json!({
                "ids": ids,
                "seasons": [{ "number": s, "episodes": [{ "number": e, "watched_at": at }] }],
            })),
            (None, None) => movies.push(json!({ "ids": ids, "watched_at": at })),
            _ => {}
        }
    }
    json!({ "movies": movies, "shows": shows })
}

fn get_items(path: &str, query: &str, auth: &Value, what: &str) -> R<watched_sync::http::Reply> {
    let r = call(Method::Get, path, query, Some(token(auth)?), None)?;
    if !(200..300).contains(&r.status) {
        return Err(fail(what, r.status, &r.body));
    }
    Ok(r)
}

fn shows_of(status: &str, since: &str, auth: &Value) -> R<Vec<WatchPlay>> {
    let base = format!("extended=full&episode_watched_at=yes{since}");
    let path = format!("/sync/all-items/shows/{status}");
    // `yes` fills the episodes of bulk-completed shows; a large library may refuse it.
    let r = call(
        Method::Get,
        &path,
        &format!("{base}&include_all_episodes=yes"),
        Some(token(auth)?),
        None,
    )?;
    let r = match r.status {
        200..=299 => r,
        400 if r.body["error"] == "max_items" => get_items(
            &path,
            &format!("{base}&include_all_episodes=original"),
            auth,
            "shows",
        )?,
        s => return Err(fail("shows", s, &r.body)),
    };
    Ok(episode_plays(&r.body))
}

impl Service for Simkl {
    const NAME: &'static str = "simkl";
    const PUSH_BATCH: u32 = 100;

    fn device_start() -> R<Device> {
        let r = call(Method::Get, "/oauth/pin", "", None, None)?;
        if r.status != 200 {
            return Err(fail("pin", r.status, &r.body));
        }
        parse_device(&r.body)
    }

    fn device_poll(device_code: &str) -> R<Poll> {
        let r = call(
            Method::Get,
            &format!("/oauth/pin/{}", enc(device_code)),
            "",
            None,
            None,
        )?;
        if r.status != 200 {
            return Err(fail("pin poll", r.status, &r.body));
        }
        Ok(parse_poll(&r.body))
    }

    fn pull(auth: &Value, since: Option<&str>) -> R<Pulled> {
        let act = get_items("/sync/activities", "", auth, "activities")?;
        let all = act.body["all"]
            .as_str()
            .ok_or("simkl activities without `all`")?
            .to_owned();
        if since == Some(all.as_str()) {
            return Ok(Pulled {
                plays: vec![],
                cursor: None,
            });
        }
        let from = since.map_or(String::new(), |s| format!("&date_from={}", enc(s)));
        let movies = get_items(
            "/sync/all-items/movies/completed",
            &format!("extended=full{from}"),
            auth,
            "movies",
        )?;
        let mut plays = movie_plays(&movies.body);
        for status in SHOW_STATUSES {
            plays.extend(shows_of(status, &from, auth)?);
        }
        Ok(Pulled {
            plays,
            cursor: Some(all),
        })
    }

    fn push(auth: &Value, plays: &[WatchPlay]) -> R<()> {
        let body = push_body(plays);
        if body["movies"].as_array().is_some_and(Vec::is_empty)
            && body["shows"].as_array().is_some_and(Vec::is_empty)
        {
            return Ok(());
        }
        let r = call(
            Method::Post,
            "/sync/history",
            "",
            Some(token(auth)?),
            Some(&body),
        )?;
        if !(200..300).contains(&r.status) {
            return Err(fail("history", r.status, &r.body));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn dates() {
        assert_eq!(parse_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_ms("2025-10-09T08:53:20.123Z"),
            Some(1_760_000_000_123)
        );
        assert_eq!(
            parse_ms("2025-10-09T10:53:20+02:00"),
            Some(1_760_000_000_000)
        );
        assert_eq!(parse_ms("nope"), None);
    }

    #[test]
    fn pin_start_and_poll() {
        let d = parse_device(&j(r#"{"result":"OK","device_code":"DEVICE_CODE","user_code":"5G6JAH","verification_url":"https://simkl.com/pin","expires_in":900,"interval":5}"#)).unwrap();
        assert_eq!(
            (d.device_code.as_str(), d.user_code.as_str(), d.interval),
            ("5G6JAH", "5G6JAH", 5)
        );
        assert!(matches!(
            parse_poll(&j(r#"{"result":"KO","message":"Authorization pending"}"#)),
            Poll::Pending { .. }
        ));
        assert!(matches!(
            parse_poll(&j(r#"{"result":"KO","message":"Wrong code"}"#)),
            Poll::Expired
        ));
        match parse_poll(&j(r#"{"result":"OK","access_token":"tok"}"#)) {
            Poll::Linked(a) => assert_eq!(a["accessToken"], "tok"),
            _ => panic!("not linked"),
        }
    }

    #[test]
    fn movies_and_episodes() {
        let m = movie_plays(&j(r#"{"movies":[
            {"status":"completed","last_watched_at":"2025-10-09T08:53:20Z","movie":{"ids":{"simkl":1,"imdb":"tt1","tmdb":"238"}}},
            {"status":"plantowatch","last_watched_at":null,"movie":{"ids":{"tmdb":"5"}}}]}"#));
        assert_eq!(m.len(), 1);
        assert_eq!(
            (m[0].id("tmdb"), m[0].id("imdb"), m[0].season),
            (Some("238"), Some("tt1"), None)
        );
        let e = episode_plays(&j(r#"{"shows":[{"last_watched_at":"2025-10-09T08:53:20Z",
            "show":{"ids":{"simkl":2,"tvdb":"153021"}},
            "seasons":[{"number":1,"episodes":[{"number":2,"watched_at":"2025-01-01T00:00:00Z"},{"number":3}]}]}]}"#));
        assert_eq!(e.len(), 2);
        assert_eq!(
            (e[0].season, e[0].episode, e[0].played_at_ms),
            (Some(1), Some(2), 1_735_689_600_000)
        );
        assert_eq!(e[1].played_at_ms, 1_760_000_000_000);
        assert_eq!(e[1].id("tvdb"), Some("153021"));
    }

    #[test]
    fn history_body() {
        let id = |p: &str, v: &str| ExternalId {
            provider: p.into(),
            value: v.into(),
        };
        let plays = [
            WatchPlay {
                ids: vec![id("tmdb", "238")],
                season: None,
                episode: None,
                played_at_ms: 0,
            },
            WatchPlay {
                ids: vec![id("tvdb", "9")],
                season: Some(1),
                episode: Some(2),
                played_at_ms: 0,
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
        assert_eq!(b["movies"][0]["ids"]["tmdb"], "238");
        assert_eq!(b["shows"][0]["seasons"][0]["episodes"][0]["number"], 2);
        assert_eq!(
            b["shows"][0]["seasons"][0]["episodes"][0]["watched_at"],
            "1970-01-01T00:00:00.000Z"
        );
    }
}
