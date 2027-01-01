//! What is down, stated to the core's health checks, which tell the admins once when it opens and
//! once when it closes: every indexer, or a download client.

use crate::db::{DownloadClientRow, state};
use crate::error::R;
use crate::util::now_ms;
use crate::{config, throttle};
use fliks_plugin_sdk::health::{self, Issue};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const STATE: &str = "client_outages";
/// A client restarting or updating is back well before this.
const DOWN_AFTER_MS: i64 = 5 * 60_000;
/// Clients are polled every minute: past this, nobody was watching and the wait starts again.
const UNWATCHED_MS: i64 = 3 * 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Outage {
    since: i64,
    last: i64,
    down: bool,
}

/// A client's outage after a poll it did or did not answer.
fn step(prev: Option<Outage>, answered: bool, now: i64) -> Option<Outage> {
    if answered {
        return None;
    }
    Some(match prev {
        Some(o) if o.down || now - o.last <= UNWATCHED_MS => Outage {
            last: now,
            down: o.down || now - o.since >= DOWN_AFTER_MS,
            ..o
        },
        _ => Outage {
            since: now,
            last: now,
            down: false,
        },
    })
}

type Outages = BTreeMap<i64, Outage>;

fn outages(clients: &[DownloadClientRow], silent: &[i64]) -> R<Outages> {
    let stored = state::get(STATE)?;
    let prev: Outages = stored
        .clone()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    let now = now_ms();
    let next: Outages = clients
        .iter()
        .filter_map(|c| {
            let o = step(prev.get(&c.id).copied(), !silent.contains(&c.id), now)?;
            Some((c.id, o))
        })
        .collect();
    if !next.is_empty() {
        state::set(STATE, &serde_json::json!(next))?;
    } else if stored.is_some() {
        state::delete(STATE)?;
    }
    Ok(next)
}

fn issues(clients: &[DownloadClientRow], silent: &[i64]) -> R<Vec<Issue>> {
    let outages = outages(clients, silent)?;
    if !config::alert_when_down() {
        return Ok(vec![]);
    }
    let mut out: Vec<Issue> = clients
        .iter()
        .filter(|c| outages.get(&c.id).is_some_and(|o| o.down))
        .map(|c| {
            Issue::new(&format!("client:{}", c.id), "download.alerts.client_down")
                .param("name", &c.name)
                .link("/admin/settings/plugins/fliks.download/download-clients")
        })
        .collect();
    if throttle::all_down()? {
        out.push(
            Issue::new("indexers", "download.alerts.indexers_down")
                .link("/admin/settings/plugins/fliks.download/indexers"),
        );
    }
    Ok(out)
}

/// States what is down after a poll of the enabled `clients`, `silent` being those that did not answer.
pub fn report(clients: &[DownloadClientRow], silent: &[i64]) {
    let stated =
        issues(clients, silent).and_then(|issues| health::issues_set(&issues).map_err(Into::into));
    if let Err(e) = stated {
        warn!("Alerts: not stated: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;

    /// The state after polls one minute apart, from `start`.
    fn polls(mut o: Option<Outage>, start: i64, answers: &[bool]) -> Option<Outage> {
        for (i, a) in answers.iter().enumerate() {
            o = step(o, *a, start + i as i64 * MIN);
        }
        o
    }

    #[test]
    fn a_blip_is_not_an_outage() {
        assert!(!polls(None, 0, &[false; 5]).unwrap().down);
        assert_eq!(polls(None, 0, &[false, false, false, true]), None);
        let again = polls(None, 0, &[false, false, false, false, true, false, false]);
        assert!(!again.unwrap().down, "an answer starts the wait again");
    }

    #[test]
    fn five_minutes_of_silence_is_down_until_an_answer() {
        let o = polls(None, 0, &[false; 6]);
        assert!(o.unwrap().down);
        assert!(polls(o, 6 * MIN, &[false; 30]).unwrap().down);
        assert_eq!(step(o, true, 6 * MIN), None);
    }

    #[test]
    fn time_nobody_watched_does_not_count() {
        let o = polls(None, 0, &[false, false]);
        let back = step(o, false, 60 * MIN).unwrap();
        assert!(!back.down, "the server was off, its client may be starting");
        let down = polls(None, 0, &[false; 6]);
        assert!(
            step(down, false, 600 * MIN).unwrap().down,
            "still down, not a new outage"
        );
    }
}
