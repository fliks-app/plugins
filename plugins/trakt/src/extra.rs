//! Ratings both ways (`plugins.md` rule 85) and the watchlist into Fliks (rule 87), after the history of each run.
use crate::api::{
    POST_GAP, api_get, api_pages, api_post, checked, ids_json, ids_of, now_secs, parse_ms,
};
use fliks_plugin_sdk::ratings::{self, Rating};
use fliks_plugin_sdk::watchlist::{self, RequestOutcome, WatchTitle};
use fliks_plugin_sdk::{ExternalId, info};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use watched_sync::{DENIED, R, UNAUTHORIZED, host_error, patch_state};

/// The option of the account card: ask for the watchlist titles no library holds.
pub const REQUEST_MISSING: &str = "requestMissing";
const PLAYLIST: &str = "Trakt watchlist";
/// The most `watchlist-set` takes.
const MAX_TITLES: usize = 2_000;
/// An admin's requests are approved at once: a long watchlist would start as many downloads.
const MAX_REQUESTS: usize = 10;
const MAX_ASKS: usize = 50;
const PAGE: usize = 250;
const PUSH_PAGE: u32 = 100;
const IDS: [&str; 3] = ["tmdb", "tvdb", "imdb"];

pub fn sync(user: u32, auth: &Value, state: &Value) -> R<()> {
    let mut errors = Vec::new();
    for (what, r) in [
        ("ratings", ratings(user, auth, &state["cursors"])),
        ("watchlist", watchlist(user, auth, state)),
    ] {
        match r {
            Err(e) if e == UNAUTHORIZED || e == DENIED => return Err(e),
            r => errors.extend(r.err().map(|e| format!("{what}: {e}"))),
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

/// Pulls first, so an older rating of Trakt never beats the one pushed next.
fn ratings(user: u32, auth: &Value, cursors: &Value) -> R<()> {
    let act = api_get(auth, "/sync/last_activities")?;
    let stamps: Vec<&str> = ["movies", "shows", "seasons", "episodes"]
        .iter()
        .map(|k| act[*k]["rated_at"].as_str().unwrap_or_default())
        .collect();
    // Once a day whatever the stamps, for the titles the library gained.
    let stamp = format!("{}|{}", stamps.join("|"), now_secs() / 86_400);
    let mut after = cursors["ratingsAfter"].as_u64().unwrap_or(0);
    if cursors["ratings"] != stamp.as_str() {
        for kind in ["movies", "shows", "seasons", "episodes"] {
            api_pages(auth, &format!("/sync/ratings/{kind}"), PAGE, |rows| {
                for r in rows.iter().filter_map(rating_of) {
                    ratings::set(user, &r).map_err(host_error)?;
                }
                Ok(())
            })?;
        }
    }
    let save = |after: u64| {
        patch_state(
            user,
            &json!({ "cursors": { "ratings": stamp, "ratingsAfter": after } }),
        )
    };
    save(after)?;
    loop {
        let page = ratings::list(user, after, PUSH_PAGE).map_err(host_error)?;
        let (rated, cleared): (Vec<_>, Vec<_>) =
            page.ratings.iter().partition(|r| r.value.is_some());
        for (path, some) in [("/sync/ratings", rated), ("/sync/ratings/remove", cleared)] {
            if let Some(body) = ratings_body(&some) {
                checked(path, api_post(auth, path, &body, POST_GAP)?)?;
            }
        }
        if !page.ratings.is_empty() {
            after = page.next_after;
            save(after)?;
        }
        if page.ratings.len() < PUSH_PAGE as usize {
            return Ok(());
        }
    }
}

/// A row of `GET /sync/ratings/*`.
fn rating_of(row: &Value) -> Option<Rating> {
    let number = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
    let unit = |season: &Value, episode: Option<u32>| {
        Some(fliks_plugin_sdk::bindings::fliks::plugin::types::UnitRef {
            group: Some(number(season)?),
            number: episode.map(f64::from),
            end_number: None,
            label: None,
            absolute: None,
        })
    };
    let kind = row["type"].as_str()?;
    let (work, unit, item_ids) = match kind {
        "movie" | "show" => (&row[kind], None, vec![]),
        "season" => (
            &row["show"],
            Some(unit(&row["season"]["number"], None)?),
            vec![],
        ),
        "episode" => {
            let e = &row["episode"];
            let unit = unit(&e["season"], Some(number(&e["number"])?))?;
            (&row["show"], Some(unit), ids_of(&e["ids"]))
        }
        _ => return None,
    };
    let ids = ids_of(&work["ids"]);
    (!ids.is_empty()).then_some(Rating {
        kind: if kind == "movie" { "movie" } else { "series" }.into(),
        ids,
        unit,
        item_ids,
        value: Some(number(&row["rating"])?),
        rated_at_ms: parse_ms(row["rated_at"].as_str()?)?,
    })
}

fn ids(of: &[ExternalId], providers: &[&str]) -> Map<String, Value> {
    ids_json(
        |k| {
            of.iter()
                .find(|i| i.provider == k)
                .map(|i| i.value.as_str())
        },
        providers,
    )
}

/// The body of `/sync/ratings` and, for cleared ones, of its `/remove`; `None` when Trakt tracks none of them.
fn ratings_body(ratings: &[&Rating]) -> Option<Value> {
    let (mut movies, mut shows, mut episodes) = (vec![], vec![], vec![]);
    for r in ratings {
        let rated = |mut entry: Value| {
            if let Some(v) = r.value {
                entry["rating"] = v.into();
                entry["rated_at"] = fliks_plugin_sdk::time::rfc3339(r.rated_at_ms).into();
            }
            entry
        };
        let (group, number) = r
            .unit
            .as_ref()
            .map_or((None, None), |u| (u.group, u.number));
        match (r.kind.as_str(), group, number) {
            ("movie", ..) => {
                let ids = ids(&r.ids, &["tmdb", "imdb"]);
                movies.extend((!ids.is_empty()).then(|| rated(json!({ "ids": ids }))));
            }
            ("series", season, episode) => {
                let own = ids(&r.item_ids, &IDS);
                let show = ids(&r.ids, &IDS);
                if episode.is_some() && !own.is_empty() {
                    episodes.push(rated(json!({ "ids": own })));
                    continue;
                }
                if show.is_empty() {
                    continue;
                }
                match (season, episode) {
                    (None, None) => shows.push(rated(json!({ "ids": show }))),
                    (Some(s), None) => shows.push(
                        json!({ "ids": show, "seasons": [rated(json!({ "number": s }))] }),
                    ),
                    (Some(s), Some(n)) if n.fract() == 0.0 => shows.push(json!({ "ids": show,
                        "seasons": [{ "number": s, "episodes": [rated(json!({ "number": n as u32 }))] }] })),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    (!movies.is_empty() || !shows.is_empty() || !episodes.is_empty())
        .then(|| json!({ "movies": movies, "shows": shows, "episodes": episodes }))
}

fn watchlist(user: u32, auth: &Value, state: &Value) -> R<()> {
    let mut titles = Vec::new();
    for (path, row, kind) in [("movies", "movie", "movie"), ("shows", "show", "series")] {
        api_pages(auth, &format!("/sync/watchlist/{path}"), PAGE, |rows| {
            titles.extend(rows.iter().filter_map(|r| {
                let ids = ids_of(&r[row]["ids"]);
                (!ids.is_empty()).then(|| WatchTitle {
                    kind: kind.into(),
                    ids,
                    title: r[row]["title"].as_str().unwrap_or_default().to_owned(),
                })
            }));
            Ok(())
        })?;
    }
    titles.truncate(MAX_TITLES);
    // An account without a watchlist gets no empty playlist; one emptied later empties its own.
    if titles.is_empty() && state["watchlist"] != true {
        return Ok(());
    }
    let held = watchlist::set(user, PLAYLIST, &titles).map_err(host_error)?;
    if state["watchlist"] != true {
        patch_state(user, &json!({ "watchlist": true }))?;
    }
    let missing = titles.iter().zip(held).filter(|(_, held)| !held);
    request_missing(user, state, missing.map(|(t, _)| t))
}

/// Asks once for each title; a refused one is asked again only after the option went off and on.
fn request_missing<'a>(
    user: u32,
    state: &Value,
    missing: impl Iterator<Item = &'a WatchTitle>,
) -> R<()> {
    let list = |k: &str| -> BTreeSet<String> {
        let kept = state[k].as_array().into_iter().flatten();
        kept.filter_map(|v| v.as_str().map(str::to_owned)).collect()
    };
    let (mut asked, mut refused) = (list("asked"), list("refused"));
    if state["options"][REQUEST_MISSING] != true {
        return if refused.is_empty() {
            Ok(())
        } else {
            patch_state(user, &json!({ "refused": [] }))
        };
    }
    let (mut made, mut asks, mut failed) = (0, 0, None);
    for t in missing {
        let Some(id) = t.ids.iter().find(|i| i.provider == "tmdb") else {
            continue;
        };
        let key = format!("{}:{}", t.kind, id.value);
        if asked.contains(&key) || refused.contains(&key) {
            continue;
        }
        if made == MAX_REQUESTS || asks == MAX_ASKS {
            break;
        }
        asks += 1;
        match watchlist::request(user, t).map_err(host_error) {
            Ok(RequestOutcome::Requested) => {
                made += 1;
                asked.insert(key);
            }
            Ok(RequestOutcome::Already) => drop(asked.insert(key)),
            Ok(RequestOutcome::Refused) => drop(refused.insert(key)),
            Ok(RequestOutcome::Quota) => break,
            Err(e) => {
                failed = Some(e);
                break;
            }
        }
    }
    if asks > 0 {
        patch_state(user, &json!({ "asked": asked, "refused": refused }))?;
        info!("trakt user {user}: {made} watchlist titles requested");
    }
    failed.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rating_reads_back_as_it_is_sent() {
        let at = "2025-10-09T08:53:20.000Z";
        let show = json!({"title": "B", "ids": {"trakt": 2, "tvdb": 81189}});
        let rows = [
            json!({"type": "movie", "rating": 8, "rated_at": at, "movie": {"ids": {"tmdb": 603}}}),
            json!({"type": "show", "rating": 9, "rated_at": at, "show": show}),
            json!({"type": "season", "rating": 7, "rated_at": at, "season": {"number": 1}, "show": show}),
            json!({"type": "episode", "rating": 6, "rated_at": at, "show": show,
                   "episode": {"season": 1, "number": 2, "ids": {"tvdb": 77}}}),
            json!({"type": "episode", "rating": 5, "rated_at": at, "show": show,
                   "episode": {"season": 1, "number": 3, "ids": {}}}),
            json!({"type": "movie", "rating": 5, "rated_at": at, "movie": {"ids": {"slug": "x"}}}),
        ];
        let mut read: Vec<Rating> = rows.iter().filter_map(rating_of).collect();
        assert_eq!(read.len(), 5);
        let send = |r: &[Rating]| ratings_body(&r.iter().collect::<Vec<_>>()).unwrap();
        let s = json!({"tvdb": 81189});
        assert_eq!(
            send(&read),
            json!({
                "movies": [{"ids": {"tmdb": 603}, "rating": 8, "rated_at": at}],
                "shows": [
                    {"ids": s, "rating": 9, "rated_at": at},
                    {"ids": s, "seasons": [{"number": 1, "rating": 7, "rated_at": at}]},
                    {"ids": s, "seasons": [{"number": 1, "episodes": [{"number": 3, "rating": 5, "rated_at": at}]}]},
                ],
                "episodes": [{"ids": {"tvdb": 77}, "rating": 6, "rated_at": at}],
            })
        );
        read.truncate(1);
        read[0].value = None;
        assert_eq!(send(&read)["movies"], json!([{"ids": {"tmdb": 603}}]));
        read[0].kind = "album".into();
        assert_eq!(ratings_body(&[&read[0]]), None);
    }
}
