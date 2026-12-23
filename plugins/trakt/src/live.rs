//! Live plays to `/scrobble/*` (`plugins.md` rule 86). A call that fails or comes late is dropped: `Reconcile` pushes
//! what was watched, and it alone renews the tokens.
use crate::api::{api_post, ids_json, now_secs};
use fliks_plugin_sdk::playback::{self, Change, Id, LivePlay};
use fliks_plugin_sdk::{info, scheduled, warn};
use serde_json::{Value, json};
use std::time::Duration;
use watched_sync::{R, UNAUTHORIZED, link_auth};

/// A quality change or a short pause within this ends as one call.
const DELAY_MS: u64 = 3_000;
/// A start older than this would show the wrong position.
const START_LATE_SECS: i64 = 60;
const LATE_SECS: i64 = 600;

pub fn event(name: &str, payload: &str) {
    let Some((change, play)) = playback::parse(name, payload) else {
        return;
    };
    // Past its completion a play has nothing left to say: a pause would reopen it on Trakt.
    if play.completed && change != Change::Completed {
        return;
    }
    let Some(body) = body(&play) else { return };
    let action = match change {
        Change::Started => "start",
        // `/stop` above 80 % marks a title watched, before Fliks does.
        Change::Paused | Change::Stopped => "pause",
        Change::Completed => "stop",
    };
    let call = json!({ "user": play.user_id, "action": action, "body": body, "atMs": play.at_ms });
    let live = format!("live:{}", play.user_id);
    let queued = if change == Change::Completed {
        let _ = scheduled::cancel(&live);
        scheduled::schedule(&format!("done:{}:{}", play.user_id, play.at_ms), 0, &call)
    } else {
        scheduled::schedule(&live, DELAY_MS, &call)
    };
    if let Err(e) = queued {
        warn!("trakt live play not queued: {}: {}", e.code, e.message);
    }
}

pub fn call(payload: &str) {
    if let Err(e) = scrobble(payload) {
        info!("trakt live play dropped: {e}");
    }
}

fn scrobble(payload: &str) -> R<()> {
    let c: Value = serde_json::from_str(payload).map_err(|e| e.to_string())?;
    let action = c["action"].as_str().ok_or("no action")?;
    let age = now_secs() - c["atMs"].as_i64().ok_or("no time")? / 1000;
    if age
        > if action == "start" {
            START_LATE_SECS
        } else {
            LATE_SECS
        }
    {
        return Err(format!("{action} is {age} s late"));
    }
    let user = c["user"].as_u64().and_then(|u| u32::try_from(u).ok());
    let Some(auth) = link_auth(user.ok_or("no user")?)? else {
        return Ok(());
    };
    if auth["expiresAt"].as_i64().is_some_and(|t| t <= now_secs()) {
        return Err(UNAUTHORIZED.into());
    }
    let r = api_post(
        &auth,
        &format!("/scrobble/{action}"),
        &c["body"],
        Duration::ZERO,
    )?;
    match r.status {
        // 409: Trakt already has this scrobble.
        200..300 | 409 => Ok(()),
        s => Err(format!("trakt answered {s} for {action}")),
    }
}

/// The scrobble body; `None` for what Trakt does not track.
fn body(p: &LivePlay) -> Option<Value> {
    let ids = |of: &[Id], providers: &[&str]| {
        ids_json(
            |k| {
                of.iter()
                    .find(|i| i.provider == k)
                    .map(|i| i.value.as_str())
            },
            providers,
        )
    };
    let done = match p.duration_seconds {
        Some(d) if d > 0.0 => (p.position_seconds / d * 100.0).clamp(0.0, 100.0),
        _ => 0.0,
    };
    // Trakt refuses a pause below 1 %.
    let progress = (done.max(1.0) * 100.0).round() / 100.0;
    match p.kind.as_str() {
        "movie" => {
            let ids = ids(&p.ids, &["tmdb", "imdb"]);
            (!ids.is_empty()).then(|| json!({ "movie": { "ids": ids }, "progress": progress }))
        }
        "series" => {
            let all = ["tmdb", "tvdb", "imdb"];
            let own = ids(&p.item_ids, &all);
            if !own.is_empty() {
                return Some(json!({ "episode": { "ids": own }, "progress": progress }));
            }
            let show = ids(&p.ids, &all);
            let unit = p.unit.as_ref()?;
            let number = unit.number.filter(|n| n.fract() == 0.0)? as u32;
            (!show.is_empty()).then_some(json!({
                "show": { "ids": show }, "episode": { "season": unit.group?, "number": number },
                "progress": progress,
            }))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fliks_plugin_sdk::playback::Unit;

    fn play(kind: &str, own: &[(&str, &str)], number: f64) -> LivePlay {
        let list = |l: &[(&str, &str)]| {
            l.iter()
                .map(|(p, v)| Id {
                    provider: (*p).into(),
                    value: (*v).into(),
                })
                .collect()
        };
        LivePlay {
            user_id: 1,
            session_id: "s".into(),
            kind: kind.into(),
            ids: list(&[("tmdb", "603"), ("openlibrary", "x")]),
            item_ids: list(own),
            unit: Some(Unit {
                group: Some(2),
                number: Some(number),
                label: None,
            }),
            position_seconds: 30.0,
            duration_seconds: Some(90.0),
            completed: false,
            at_ms: 0,
        }
    }

    #[test]
    fn names_a_play_the_way_trakt_reads_it() {
        assert_eq!(
            body(&play("movie", &[], 1.0)),
            Some(json!({"movie": {"ids": {"tmdb": 603}}, "progress": 33.33}))
        );
        assert_eq!(
            body(&play("series", &[("tvdb", "7")], 1.0)),
            Some(json!({"episode": {"ids": {"tvdb": 7}}, "progress": 33.33}))
        );
        assert_eq!(
            body(&play("series", &[], 5.0)),
            Some(
                json!({"show": {"ids": {"tmdb": 603}}, "episode": {"season": 2, "number": 5}, "progress": 33.33})
            )
        );
        assert_eq!(body(&play("series", &[], 5.5)), None);
        assert_eq!(body(&play("album", &[], 1.0)), None);
        let mut start = play("movie", &[], 1.0);
        start.position_seconds = 0.0;
        assert_eq!(body(&start).unwrap()["progress"], 1.0);
    }
}
