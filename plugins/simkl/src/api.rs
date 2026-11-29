//! Simkl AUTH V2 device flow and the sync endpoints (https://api.simkl.org).
use fliks_plugin_sdk::bindings::wasi::http::types::Method;
use fliks_plugin_sdk::{ExternalId, host, rt, time};
use serde_json::{Value, json};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use watched_sync::http::{Call, Reply, fits_deadline, send};
use watched_sync::{Device, Poll, R, Service, Sink, UNAUTHORIZED, WatchPlay};

const API: &str = "https://api.simkl.com";
const APP: &str = concat!("app-name=fliks&app-version=", env!("CARGO_PKG_VERSION"));
const UA: &str = concat!("Fliks-Simkl/", env!("CARGO_PKG_VERSION"));
/// 10 GET/s and 1 POST/s are the documented limits.
const GET_GAP: Duration = Duration::from_millis(150);
const POST_GAP: Duration = Duration::from_millis(1100);
/// `400 RATE_LIMIT` is the per-user write lock, held while the previous write runs.
const WRITE_LOCK_WAIT: Duration = Duration::from_secs(20);
const DAY_MS: i64 = 86_400_000;
const DEVICE_INTERVAL: u32 = 5;
const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
/// Watchlist statuses that can hold watched episodes.
const SHOW_STATUSES: [&str; 4] = ["watching", "completed", "hold", "dropped"];
/// One pull page per show status, then the completed movies.
const PULL_STEPS: usize = SHOW_STATUSES.len() + 1;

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
) -> R<Reply> {
    let client = client_id()?;
    let mut headers = vec![("simkl-api-key", client.clone())];
    if let Some(t) = token {
        headers.push(("authorization", format!("Bearer {t}")));
    }
    let gap = if body.is_some() { POST_GAP } else { GET_GAP };
    let u = url(path, query, &client);
    let mut r = send_call(&method, &u, &headers, body, gap)?;
    if is_write_lock(&r) && fits_deadline(WRITE_LOCK_WAIT) {
        rt::block_on(rt::sleep(WRITE_LOCK_WAIT));
        r = send_call(&method, &u, &headers, body, gap)?;
    }
    Ok(r)
}

fn send_call(
    method: &Method,
    u: &str,
    headers: &[(&str, String)],
    body: Option<&Value>,
    gap: Duration,
) -> R<Reply> {
    send(
        &Call {
            method: method.clone(),
            url: u,
            headers,
            body,
            user_agent: UA,
        },
        gap,
    )
}

fn is_write_lock(r: &Reply) -> bool {
    r.status == 400
        && r.body["error"]
            .as_str()
            .is_some_and(|e| e.eq_ignore_ascii_case("rate_limit"))
}

/// A `/oauth2/*` POST; the body carries the client id, so there is no query string.
fn oauth(path: &str, mut body: Value) -> R<Reply> {
    body["client_id"] = client_id()?.into();
    send_call(
        &Method::Post,
        &format!("{API}{path}"),
        &[],
        Some(&body),
        Duration::ZERO,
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

/// 401 means the token is dead (revoked or never valid): the user must link again.
fn check(what: &str, r: &Reply) -> R<()> {
    match r.status {
        200..=299 => Ok(()),
        401 => Err(UNAUTHORIZED.to_owned()),
        s => Err(fail(what, s, &r.body)),
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn parse_device(body: &Value) -> R<Device> {
    let text = |k: &str| body[k].as_str().map(str::to_owned);
    Ok(Device {
        device_code: text("device_code").ok_or("simkl sent no device code")?,
        user_code: text("user_code").ok_or("simkl sent no user code")?,
        verification_url: text("verification_uri")
            .unwrap_or_else(|| "https://simkl.com/pin".into()),
        interval: body["interval"]
            .as_u64()
            .map_or(DEVICE_INTERVAL, |v| v as u32),
        expires_in: body["expires_in"].as_u64().map_or(900, |v| v as u32),
    })
}

/// The credentials to store from a token response; the refresh token repeats on a refresh.
fn auth_of(body: &Value, keep_refresh: Option<&str>) -> R<Value> {
    let access = body["access_token"]
        .as_str()
        .ok_or("simkl sent no access token")?;
    let refresh = body["refresh_token"]
        .as_str()
        .or(keep_refresh)
        .ok_or("simkl sent no refresh token")?;
    let ttl = body["expires_in"].as_i64().unwrap_or(7 * 86_400);
    Ok(json!({
        "accessToken": access,
        "refreshToken": refresh,
        "expiresAt": now_ms() + ttl * 1000,
    }))
}

/// RFC 8628 polling answers; `slow_down` asks for 5 s more than the current interval.
fn parse_poll(status: u16, body: &Value) -> R<Poll> {
    if (200..300).contains(&status) {
        if !body["scope"]
            .as_str()
            .is_some_and(|s| s.contains("media:write"))
        {
            return Err("simkl granted read-only access".into());
        }
        return auth_of(body, None).map(Poll::Linked);
    }
    match body["error"].as_str() {
        Some("authorization_pending") => Ok(Poll::Pending { interval: None }),
        Some("slow_down") => Ok(Poll::Pending {
            interval: Some(DEVICE_INTERVAL + 5),
        }),
        Some("expired_token") => Ok(Poll::Expired),
        Some("access_denied") => Ok(Poll::Denied),
        _ => Err(fail("device poll", status, body)),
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
                episode_ids: vec![],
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
                        episode_ids: ids_of(e),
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
            match i.provider.as_str() {
                "tmdb" | "tvdb" => {
                    let v = i
                        .value
                        .parse::<u64>()
                        .map_or_else(|_| json!(i.value), |n| json!(n));
                    ids.insert(i.provider.clone(), v);
                }
                "imdb" => {
                    ids.insert("imdb".into(), json!(i.value));
                }
                _ => {}
            }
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

fn get_items(path: &str, query: &str, auth: &Value, what: &str) -> R<Reply> {
    let r = call(Method::Get, path, query, Some(token(auth)?), None)?;
    check(what, &r)?;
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
    let r = if r.status == 400 && r.body["error"] == "max_items" {
        let q = format!("{base}&include_all_episodes=original");
        call(Method::Get, &path, &q, Some(token(auth)?), None)?
    } else {
        r
    };
    check("shows", &r)?;
    Ok(episode_plays(&r.body))
}

impl Service for Simkl {
    const NAME: &'static str = "simkl";
    const PUSH_BATCH: u32 = 100;

    fn refresh(auth: &mut Value) -> R<bool> {
        if auth["expiresAt"].as_i64().unwrap_or(0) - now_ms() > DAY_MS {
            return Ok(false);
        }
        let refresh = auth["refreshToken"]
            .as_str()
            .ok_or_else(|| UNAUTHORIZED.to_owned())?
            .to_owned();
        let r = oauth(
            "/oauth2/token",
            json!({ "grant_type": "refresh_token", "refresh_token": refresh }),
        )?;
        if r.body["error"] == "invalid_grant" {
            return Err(UNAUTHORIZED.to_owned());
        }
        check("refresh", &r)?;
        *auth = auth_of(&r.body, Some(&refresh))?;
        Ok(true)
    }

    fn device_start() -> R<Device> {
        let r = oauth(
            "/oauth2/device",
            json!({ "scope": "media:read media:write" }),
        )?;
        check("device", &r)?;
        parse_device(&r.body)
    }

    fn device_poll(device_code: &str) -> R<Poll> {
        let r = oauth(
            "/oauth2/token",
            json!({ "grant_type": DEVICE_GRANT, "device_code": device_code }),
        )?;
        parse_poll(r.status, &r.body)
    }

    fn revoke(auth: &Value) -> R<()> {
        let Some(t) = auth["refreshToken"]
            .as_str()
            .or(auth["accessToken"].as_str())
        else {
            return Ok(());
        };
        let r = oauth("/oauth2/revoke", json!({ "token": t }))?;
        check("revoke", &r)
    }

    fn account(auth: &Value) -> R<Option<String>> {
        let r = get_items("/users/settings", "", auth, "settings")?;
        Ok(r.body["account"]["id"].as_i64().map(|id| id.to_string()))
    }

    fn pull(
        auth: &Value,
        since: Option<&str>,
        resume: Option<&str>,
        sink: &mut Sink,
    ) -> R<Option<String>> {
        let act = get_items("/sync/activities", "", auth, "activities")?;
        let all = act.body["all"]
            .as_str()
            .ok_or("simkl activities without `all`")?
            .to_owned();
        if since == Some(all.as_str()) {
            return Ok(None);
        }
        let from = since.map_or(String::new(), |s| format!("&date_from={}", enc(s)));
        // The resume point is the number of steps already applied.
        let first = resume.and_then(|r| r.parse::<usize>().ok()).unwrap_or(0);
        for step in first..PULL_STEPS {
            let plays = match SHOW_STATUSES.get(step) {
                Some(status) => shows_of(status, &from, auth)?,
                None => {
                    let movies = get_items(
                        "/sync/all-items/movies/completed",
                        &format!("extended=full{from}"),
                        auth,
                        "movies",
                    )?;
                    movie_plays(&movies.body)
                }
            };
            sink.apply(&plays, Some(&(step + 1).to_string()))?;
        }
        Ok(Some(all))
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
        check("history", &r)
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
    fn device_start_and_poll() {
        let d = parse_device(&j(r#"{"device_code":"DC","user_code":"BDWP-HQPK","verification_uri":"https://simkl.com/pin","expires_in":900,"interval":5}"#)).unwrap();
        assert_eq!(
            (d.device_code.as_str(), d.user_code.as_str(), d.interval),
            ("DC", "BDWP-HQPK", 5)
        );
        let err = |e: &str| j(&format!(r#"{{"error":"{e}"}}"#));
        assert!(matches!(
            parse_poll(400, &err("authorization_pending")),
            Ok(Poll::Pending { interval: None })
        ));
        assert!(matches!(
            parse_poll(400, &err("slow_down")),
            Ok(Poll::Pending { interval: Some(10) })
        ));
        assert!(matches!(
            parse_poll(400, &err("expired_token")),
            Ok(Poll::Expired)
        ));
        assert!(matches!(
            parse_poll(400, &err("access_denied")),
            Ok(Poll::Denied)
        ));
        assert!(parse_poll(400, &err("invalid_client")).is_err());
        let ok = j(
            r#"{"access_token":"at","refresh_token":"rt","expires_in":604800,"scope":"media:read media:write"}"#,
        );
        match parse_poll(200, &ok) {
            Ok(Poll::Linked(a)) => {
                assert_eq!(
                    (&a["accessToken"], &a["refreshToken"]),
                    (&json!("at"), &json!("rt"))
                );
                assert!(a["expiresAt"].as_i64().unwrap() > now_ms() + 6 * DAY_MS);
            }
            _ => panic!("not linked"),
        }
        let read_only = j(r#"{"access_token":"at","refresh_token":"rt","scope":"media:read"}"#);
        assert!(parse_poll(200, &read_only).is_err());
    }

    #[test]
    fn refresh_keeps_the_refresh_token() {
        let body = j(r#"{"access_token":"new","expires_in":604800}"#);
        let a = auth_of(&body, Some("rt")).unwrap();
        assert_eq!(
            (&a["accessToken"], &a["refreshToken"]),
            (&json!("new"), &json!("rt"))
        );
        assert!(auth_of(&body, None).is_err());
    }

    #[test]
    fn status_handling() {
        let reply = |status, body: &str| Reply {
            status,
            body: j(body),
        };
        assert_eq!(check("x", &reply(401, "{}")), Err(UNAUTHORIZED.to_owned()));
        assert!(check("x", &reply(500, "{}")).is_err());
        assert!(check("x", &reply(200, "{}")).is_ok());
        assert!(is_write_lock(&reply(400, r#"{"error":"RATE_LIMIT"}"#)));
        assert!(is_write_lock(&reply(400, r#"{"error":"rate_limit"}"#)));
        assert!(!is_write_lock(&reply(429, r#"{"error":"rate_limit"}"#)));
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
        assert!(e[0].episode_ids.is_empty());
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
                episode_ids: vec![],
                season: None,
                episode: None,
                played_at_ms: 0,
            },
            WatchPlay {
                ids: vec![id("tvdb", "9"), id("anidb", "7")],
                episode_ids: vec![id("tvdb", "99")],
                season: Some(1),
                episode: Some(2),
                played_at_ms: 0,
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
        assert_eq!(b["movies"][0]["ids"]["tmdb"], 238);
        assert_eq!(b["shows"][0]["ids"]["tvdb"], 9);
        assert!(b["shows"][0]["ids"]["anidb"].is_null());
        assert_eq!(b["shows"][0]["seasons"][0]["episodes"][0]["number"], 2);
        assert_eq!(
            b["shows"][0]["seasons"][0]["episodes"][0]["watched_at"],
            "1970-01-01T00:00:00.000Z"
        );
    }
}
