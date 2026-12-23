//! The Trakt `Service`: device linking, token refresh, history pull and push.
use fliks_plugin_sdk::bindings::wasi::http::types::Method;
use fliks_plugin_sdk::{ExternalId, host, warn};
use serde_json::{Map, Value, json};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use watched_sync::http::{Call, Reply, send};
use watched_sync::{Device, Poll, R, Service, Sink, UNAUTHORIZED, WatchPlay};

const API: &str = "https://api.trakt.tv";
const OAUTH: &str = "https://auth.trakt.tv/oauth";
const REDIRECT_URI: &str = "urn:ietf:wg:oauth:2.0:oob";
/// An authenticated GET is limited to 500 per 5 minutes, a POST to 1 per second.
const GET_GAP: Duration = Duration::from_millis(600);
pub const POST_GAP: Duration = Duration::from_millis(1100);
const REFRESH_BELOW_SECS: i64 = 86_400;
const PAGE_LIMIT: u32 = 100;
const USER_AGENT: &str = concat!("Fliks-Trakt/", env!("CARGO_PKG_VERSION"));
const DAY_SECS: i64 = 86_400;

pub struct Trakt;

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// The client id, and the secret when the Trakt app has one: Trakt creates apps without it.
fn config() -> R<(String, Option<String>)> {
    let keys = ["clientId".to_owned(), "clientSecret".to_owned()];
    let kv = host::config_get(Some(&keys)).map_err(|e| format!("{}: {}", e.code, e.message))?;
    let get = |k: &str| {
        kv.iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.trim().to_owned())
            .filter(|v| !v.is_empty())
    };
    let id = get("clientId").ok_or("the Trakt client id is not configured")?;
    Ok((id, get("clientSecret")))
}

/// `body` with the app's credentials.
fn signed(mut body: Value, (id, secret): (String, Option<String>)) -> Value {
    body["client_id"] = id.into();
    if let Some(secret) = secret {
        body["client_secret"] = secret.into();
    }
    body
}

fn post(url: &str, body: &Value, headers: &[(&str, String)], gap: Duration) -> R<Reply> {
    send(
        &Call {
            method: Method::Post,
            url,
            headers,
            body: Some(body),
            user_agent: USER_AGENT,
        },
        gap,
    )
}

fn api_headers(auth: &Value, client_id: &str) -> Vec<(&'static str, String)> {
    vec![
        ("trakt-api-key", client_id.to_owned()),
        ("trakt-api-version", "2".to_owned()),
        (
            "authorization",
            format!(
                "Bearer {}",
                auth["accessToken"].as_str().unwrap_or_default()
            ),
        ),
    ]
}

pub fn api_get(auth: &Value, path: &str) -> R<Value> {
    let (client_id, _) = config()?;
    let headers = api_headers(auth, &client_id);
    let url = format!("{API}{path}");
    let r = send(
        &Call {
            method: Method::Get,
            url: &url,
            headers: &headers,
            body: None,
            user_agent: USER_AGENT,
        },
        GET_GAP,
    )?;
    checked(path, r).map(|r| r.body)
}

/// The answer of a write; any status but 401 is the caller's to read.
pub fn api_post(auth: &Value, path: &str, body: &Value, gap: Duration) -> R<Reply> {
    let (client_id, _) = config()?;
    let headers = api_headers(auth, &client_id);
    let r = post(&format!("{API}{path}"), body, &headers, gap)?;
    if r.status == 401 {
        return Err(UNAUTHORIZED.to_owned());
    }
    Ok(r)
}

pub fn checked(path: &str, r: Reply) -> R<Reply> {
    match r.status {
        401 => Err(UNAUTHORIZED.to_owned()),
        200..300 => Ok(r),
        s => Err(format!("trakt answered {s} for {path}")),
    }
}

/// Every row of a list that Trakt pages, `limit` at a time, or still answers whole whatever the page asked.
pub fn api_pages(
    auth: &Value,
    path: &str,
    limit: usize,
    mut each: impl FnMut(&[Value]) -> R<()>,
) -> R<()> {
    let mut before = None;
    for page in 1.. {
        let body = api_get(auth, &format!("{path}?page={page}&limit={limit}"))?;
        let rows = body.as_array().map_or(&[][..], Vec::as_slice);
        if rows.is_empty() || rows.first() == before.as_ref() {
            break;
        }
        each(rows)?;
        if rows.len() != limit {
            break;
        }
        before = rows.first().cloned();
    }
    Ok(())
}

/// `{accessToken, refreshToken, expiresAt}` (unix seconds) from a token response.
fn parse_token(body: &Value) -> R<Value> {
    let (Some(access), Some(refresh)) = (
        body["access_token"].as_str(),
        body["refresh_token"].as_str(),
    ) else {
        return Err("the token response has no tokens".into());
    };
    let created = body["created_at"].as_i64().unwrap_or_else(now_secs);
    let ttl = body["expires_in"].as_i64().unwrap_or(7 * 86_400);
    Ok(json!({ "accessToken": access, "refreshToken": refresh, "expiresAt": created + ttl }))
}

fn poll_status(status: u16, body: &Value) -> R<Poll> {
    match status {
        200 => parse_token(body).map(Poll::Linked),
        400 => Ok(Poll::Pending { interval: None }),
        429 => Ok(Poll::Pending { interval: Some(10) }),
        410 => Ok(Poll::Expired),
        418 => Ok(Poll::Denied),
        404 => Err("Trakt does not know this device code".into()),
        409 => Err("this device code was already used".into()),
        s => Err(format!("trakt answered {s}")),
    }
}

impl Service for Trakt {
    const NAME: &'static str = "trakt";
    // A batch is one POST per second; keep a run well inside the job deadline.
    const PUSH_BATCH: u32 = 50;
    const OPTIONS: &'static [&'static str] = &[crate::extra::REQUEST_MISSING];
    const SETTLE_MS: i64 = 120_000;

    fn refresh(auth: &mut Value) -> R<bool> {
        let left = auth["expiresAt"].as_i64().unwrap_or(0) - now_secs();
        if left > REFRESH_BELOW_SECS {
            return Ok(false);
        }
        let body = json!({
            "refresh_token": auth["refreshToken"], "redirect_uri": REDIRECT_URI,
            "grant_type": "refresh_token",
        });
        let body = signed(body, config()?);
        let r = post(&format!("{OAUTH}/token"), &body, &[], Duration::ZERO)?;
        // 400 is invalid_grant: the refresh token is spent or revoked.
        if r.status == 401 || r.status == 400 {
            return Err(UNAUTHORIZED.to_owned());
        }
        if r.status != 200 {
            return Err(format!("token refresh answered {}", r.status));
        }
        *auth = parse_token(&r.body)?;
        Ok(true)
    }

    fn device_start() -> R<Device> {
        let (client_id, _) = config()?;
        let r = post(
            &format!("{OAUTH}/device/code"),
            &json!({ "client_id": client_id }),
            &[],
            Duration::ZERO,
        )?;
        if r.status != 200 {
            return Err(format!("trakt answered {}", r.status));
        }
        let b = &r.body;
        let n = |k: &str| b[k].as_u64().and_then(|v| u32::try_from(v).ok());
        match (
            b["device_code"].as_str(),
            b["user_code"].as_str(),
            b["verification_url"].as_str(),
        ) {
            (Some(d), Some(u), Some(v)) => Ok(Device {
                device_code: d.to_owned(),
                user_code: u.to_owned(),
                verification_url: v.to_owned(),
                interval: n("interval").unwrap_or(5),
                expires_in: n("expires_in").unwrap_or(600),
            }),
            _ => Err("the device code response is incomplete".into()),
        }
    }

    fn device_poll(device_code: &str) -> R<Poll> {
        let body = signed(json!({ "code": device_code }), config()?);
        let r = post(&format!("{OAUTH}/device/token"), &body, &[], Duration::ZERO)?;
        poll_status(r.status, &r.body)
    }

    fn account(auth: &Value) -> R<Option<String>> {
        let s = api_get(auth, "/users/settings")?;
        Ok(s["user"]["ids"]["uuid"].as_str().map(str::to_owned))
    }

    fn revoke(auth: &Value) -> R<()> {
        let body = signed(json!({ "token": auth["accessToken"] }), config()?);
        post(&format!("{OAUTH}/revoke"), &body, &[], Duration::ZERO).map(|_| ())
    }

    fn pull(
        auth: &Value,
        since: Option<&str>,
        resume: Option<&str>,
        sink: &mut Sink,
    ) -> R<Option<String>> {
        let act = api_get(auth, "/sync/last_activities")?;
        let Some(latest) = latest_watch(&act) else {
            return Ok(None);
        };
        let today = now_secs() / DAY_SECS;
        let (stamp, full_day) = parse_cursor(since);
        // last_activities holds the time of the action, not the play date: a back-dated play
        // is only found by a full pull, so one runs once a day.
        let full = full_day.is_none_or(|d| today > d);
        if !full && stamp == Some(latest.as_str()) {
            return Ok(None);
        }
        let start = match (full, stamp) {
            (false, Some(s)) => s.get(..10).map(|d| format!("&start_at={d}")),
            _ => None,
        }
        .unwrap_or_default();
        let (resume_kind, resume_at) = resume.and_then(|r| r.split_once(':')).unwrap_or(("", ""));
        for kind in ["movies", "episodes"] {
            if resume_kind == "episodes" && kind == "movies" {
                continue;
            }
            let end_at = if kind == resume_kind && !resume_at.is_empty() {
                format!("&end_at={}", resume_at.get(..10).unwrap_or(resume_at))
            } else {
                String::new()
            };
            for page in 1.. {
                let path =
                    format!("/sync/history/{kind}?page={page}&limit={PAGE_LIMIT}{start}{end_at}");
                let items = api_get(auth, &path)?;
                let Some(items) = items.as_array().filter(|a| !a.is_empty()) else {
                    break;
                };
                // Newest first: the oldest row bounds what is applied, and the overlap is a no-op.
                let oldest = items.iter().filter_map(|i| i["watched_at"].as_str()).min();
                let plays: Vec<WatchPlay> = items.iter().filter_map(play_of).collect();
                let point = oldest.map(|o| format!("{kind}:{o}"));
                sink.apply(&plays, point.as_deref())?;
            }
        }
        let day = if full {
            today
        } else {
            full_day.unwrap_or(today)
        };
        Ok(Some(format!("{latest}|{day}")))
    }

    fn held(auth: &Value, from_ms: i64) -> R<Option<Vec<WatchPlay>>> {
        let from = fliks_plugin_sdk::time::rfc3339(from_ms);
        let day = from.get(..10).unwrap_or_default();
        let mut plays = Vec::new();
        for page in 1.. {
            let path = format!("/sync/history?page={page}&limit={PAGE_LIMIT}&start_at={day}");
            let rows = api_get(auth, &path)?;
            let Some(rows) = rows.as_array().filter(|a| !a.is_empty()) else {
                break;
            };
            plays.extend(rows.iter().filter_map(play_of));
        }
        Ok(Some(plays))
    }

    fn extra(user: u32, auth: &Value, state: &Value) -> R<()> {
        crate::extra::sync(user, auth, state)
    }

    fn push(auth: &Value, plays: &[WatchPlay]) -> R<()> {
        let Some(body) = push_body(plays) else {
            return Ok(());
        };
        let path = "/sync/history";
        let r = checked(path, api_post(auth, path, &body, POST_GAP)?)?;
        let nf = &r.body["not_found"];
        let missing = ["movies", "shows", "episodes"]
            .iter()
            .map(|k| nf[k].as_array().map_or(0, Vec::len))
            .sum::<usize>();
        if missing > 0 {
            warn!("trakt could not match {missing} of the pushed plays");
        }
        Ok(())
    }
}

/// `<last_activities stamp>|<unix day of the last full pull>`; an older bare stamp has no full pull.
fn parse_cursor(c: Option<&str>) -> (Option<&str>, Option<i64>) {
    let Some(c) = c else { return (None, None) };
    match c.split_once('|') {
        Some((s, d)) => (Some(s), d.parse().ok()),
        None => (Some(c), None),
    }
}

/// The later of the movie and episode `watched_at` activity stamps (same UTC format, so a string compare).
fn latest_watch(act: &Value) -> Option<String> {
    let m = act["movies"]["watched_at"].as_str();
    let e = act["episodes"]["watched_at"].as_str();
    m.max(e).map(str::to_owned)
}

pub fn ids_of(ids: &Value) -> Vec<ExternalId> {
    ["tmdb", "tvdb", "imdb"]
        .into_iter()
        .filter_map(|p| {
            let value = match &ids[p] {
                Value::Number(n) => n.to_string(),
                Value::String(s) if !s.is_empty() => s.clone(),
                _ => return None,
            };
            Some(ExternalId {
                provider: p.to_owned(),
                value,
            })
        })
        .collect()
}

/// A history row as a play: a movie by its ids, an episode by its show's ids, its numbers and its own ids.
fn play_of(item: &Value) -> Option<WatchPlay> {
    let played_at_ms = parse_ms(item["watched_at"].as_str()?)?;
    let (ids, season, episode, episode_ids) = match item["type"].as_str()? {
        "movie" => (ids_of(&item["movie"]["ids"]), None, None, vec![]),
        "episode" => {
            let n = |k: &str| {
                item["episode"][k]
                    .as_u64()
                    .and_then(|v| u32::try_from(v).ok())
            };
            (
                ids_of(&item["show"]["ids"]),
                Some(n("season")?),
                Some(n("number")?),
                ids_of(&item["episode"]["ids"]),
            )
        }
        _ => return None,
    };
    (!ids.is_empty()).then_some(WatchPlay {
        ids,
        season,
        episode,
        episode_ids,
        played_at_ms,
    })
}

pub fn ids_json<'a>(
    get: impl Fn(&str) -> Option<&'a str>,
    providers: &[&str],
) -> Map<String, Value> {
    providers
        .iter()
        .filter_map(|p| {
            let v = get(p)?;
            let v = if *p == "imdb" {
                Value::from(v)
            } else {
                Value::from(v.parse::<u64>().ok()?)
            };
            Some(((*p).to_owned(), v))
        })
        .collect()
}

/// One `POST /sync/history` body; `None` when no play carries a usable id.
fn push_body(plays: &[WatchPlay]) -> Option<Value> {
    let (mut movies, mut shows, mut episodes) = (Vec::new(), Vec::new(), Vec::new());
    for p in plays {
        let at = fliks_plugin_sdk::time::rfc3339(p.played_at_ms);
        match (p.season, p.episode) {
            (Some(season), Some(number)) => {
                let own = ids_json(|k| p.episode_id(k), &["tmdb", "tvdb", "imdb"]);
                let ids = ids_json(|k| p.id(k), &["tmdb", "tvdb", "imdb"]);
                if !own.is_empty() {
                    episodes.push(json!({ "ids": own, "watched_at": at }));
                } else if !ids.is_empty() {
                    shows.push(json!({ "ids": ids, "seasons": [
                        { "number": season, "episodes": [{ "number": number, "watched_at": at }] }
                    ]}));
                }
            }
            _ => {
                let ids = ids_json(|k| p.id(k), &["tmdb", "imdb"]);
                if !ids.is_empty() {
                    movies.push(json!({ "ids": ids, "watched_at": at }));
                }
            }
        }
    }
    (!movies.is_empty() || !shows.is_empty() || !episodes.is_empty())
        .then(|| json!({ "movies": movies, "shows": shows, "episodes": episodes }))
}

/// Unix milliseconds of `YYYY-MM-DDTHH:MM:SS[.fff]Z`.
pub fn parse_ms(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (h, mi, sec) = (n(11, 13)?, n(14, 16)?, n(17, 19)?);
    let frac = match s.get(19..)?.strip_prefix('.') {
        Some(f) => {
            let digits: String = f.chars().take_while(char::is_ascii_digit).take(3).collect();
            format!("{digits:0<3}").parse::<i64>().ok()?
        }
        None => 0,
    };
    // Howard Hinnant's days_from_civil.
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some(((days * 24 + h) * 60 + mi) * 60_000 + sec * 1000 + frac)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_times() {
        assert_eq!(parse_ms("1970-01-01T00:00:00.000Z"), Some(0));
        assert_eq!(
            parse_ms("2025-10-09T08:53:20.123Z"),
            Some(1_760_000_000_123)
        );
        assert_eq!(parse_ms("2000-02-29T00:00:00Z"), Some(951_782_400_000));
        assert_eq!(parse_ms("nope"), None);
    }

    #[test]
    fn maps_history_rows() {
        let page: Value = serde_json::from_str(
            r#"[
              {"id":1,"watched_at":"2025-10-09T08:53:20.123Z","action":"watch","type":"movie",
               "movie":{"title":"A","ids":{"trakt":1,"slug":"a","imdb":"tt1","tmdb":603}}},
              {"id":2,"watched_at":"2025-10-09T08:53:20.000Z","action":"watch","type":"episode",
               "episode":{"season":2,"number":5,"ids":{"trakt":9,"tvdb":77,"tmdb":555}},
               "show":{"title":"B","ids":{"trakt":2,"tvdb":81189,"imdb":"tt2","tmdb":1396}}},
              {"id":3,"watched_at":"2025-10-09T08:53:20.000Z","action":"watch","type":"movie",
               "movie":{"title":"C","ids":{"trakt":3,"slug":"c"}}}
            ]"#,
        )
        .unwrap();
        let plays: Vec<WatchPlay> = page
            .as_array()
            .unwrap()
            .iter()
            .filter_map(play_of)
            .collect();
        assert_eq!(plays.len(), 2);
        assert_eq!(plays[0].id("tmdb"), Some("603"));
        assert_eq!((plays[0].season, plays[0].episode), (None, None));
        assert_eq!(plays[0].played_at_ms, 1_760_000_000_123);
        assert_eq!(plays[1].id("tvdb"), Some("81189"));
        assert_eq!((plays[1].season, plays[1].episode), (Some(2), Some(5)));
        assert_eq!(plays[1].episode_id("tvdb"), Some("77"));
        assert_eq!(plays[1].episode_id("tmdb"), Some("555"));
        assert!(plays[0].episode_ids.is_empty());
    }

    #[test]
    fn builds_the_push_body() {
        let id = |p: &str, v: &str| ExternalId {
            provider: p.into(),
            value: v.into(),
        };
        let plays = [
            WatchPlay {
                ids: vec![id("tmdb", "603"), id("tvdb", "5")],
                season: None,
                episode: None,
                episode_ids: vec![],
                played_at_ms: 0,
            },
            WatchPlay {
                ids: vec![id("tvdb", "81189")],
                season: Some(2),
                episode: Some(5),
                episode_ids: vec![],
                played_at_ms: 0,
            },
            WatchPlay {
                ids: vec![id("tvdb", "81189")],
                season: Some(2),
                episode: Some(6),
                episode_ids: vec![id("tvdb", "78"), id("tmdb", "556"), id("trakt", "1")],
                played_at_ms: 0,
            },
            WatchPlay {
                ids: vec![id("tvdb", "5")],
                season: None,
                episode: None,
                episode_ids: vec![],
                played_at_ms: 0,
            },
        ];
        let body = push_body(&plays).unwrap();
        assert_eq!(
            body,
            json!({
                "movies": [{"ids": {"tmdb": 603}, "watched_at": "1970-01-01T00:00:00.000Z"}],
                "shows": [{"ids": {"tvdb": 81189}, "seasons": [
                    {"number": 2, "episodes": [{"number": 5, "watched_at": "1970-01-01T00:00:00.000Z"}]}
                ]}],
                "episodes": [{"ids": {"tmdb": 556, "tvdb": 78}, "watched_at": "1970-01-01T00:00:00.000Z"}],
            })
        );
        assert!(push_body(&plays[3..]).is_none());
    }

    #[test]
    fn sends_the_secret_only_when_the_app_has_one() {
        let body = |secret: Option<&str>| {
            signed(json!({"code": "c"}), ("id".into(), secret.map(Into::into)))
        };
        assert_eq!(body(None), json!({"code": "c", "client_id": "id"}));
        assert_eq!(
            body(Some("s")),
            json!({"code": "c", "client_id": "id", "client_secret": "s"})
        );
    }

    #[test]
    fn maps_poll_statuses() {
        let tok =
            json!({"access_token":"a","refresh_token":"r","expires_in":100,"created_at":1000});
        let Ok(Poll::Linked(auth)) = poll_status(200, &tok) else {
            panic!("linked")
        };
        assert_eq!(auth["expiresAt"], 1100);
        assert!(matches!(
            poll_status(400, &Value::Null),
            Ok(Poll::Pending { interval: None })
        ));
        assert!(matches!(
            poll_status(429, &Value::Null),
            Ok(Poll::Pending { interval: Some(_) })
        ));
        assert!(matches!(poll_status(410, &Value::Null), Ok(Poll::Expired)));
        assert!(matches!(poll_status(418, &Value::Null), Ok(Poll::Denied)));
        assert!(poll_status(404, &Value::Null).is_err());
    }

    #[test]
    fn parses_cursors() {
        assert_eq!(parse_cursor(None), (None, None));
        assert_eq!(
            parse_cursor(Some("2025-01-01T00:00:00.000Z")),
            (Some("2025-01-01T00:00:00.000Z"), None)
        );
        assert_eq!(
            parse_cursor(Some("2025-01-01T00:00:00.000Z|20000")),
            (Some("2025-01-01T00:00:00.000Z"), Some(20000))
        );
    }

    #[test]
    fn picks_the_latest_watch_stamp() {
        let act = json!({"movies":{"watched_at":"2025-01-02T00:00:00.000Z"},"episodes":{"watched_at":"2025-03-01T00:00:00.000Z"}});
        assert_eq!(
            latest_watch(&act).as_deref(),
            Some("2025-03-01T00:00:00.000Z")
        );
        assert_eq!(latest_watch(&json!({})), None);
    }
}
