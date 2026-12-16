//! The ListenBrainz lookups over an injected transport, so recorded bodies can stand in for the network.
use crate::map;
use fliks_plugin_sdk_provider::ProviderError;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub type R<T> = Result<T, ProviderError>;

/// ListenBrainz answers at most 100 recordings a call.
const RECORDINGS_PER_CALL: usize = 100;
const MAX_TOP: u32 = 50;
const TRENDING: usize = 30;

pub trait Http {
    fn get(&self, path: &str) -> R<Value>;
    fn post(&self, path: &str, body: &Value) -> R<Value>;
}

fn array(v: &Value, k: &str) -> Vec<Value> {
    v.get(k)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// The artist's most listened recordings, one title once, best first.
pub fn top_tracks(h: &impl Http, artist: Option<&str>, limit: u32) -> R<Value> {
    let id = artist
        .and_then(map::uuid)
        .ok_or(ProviderError::Unsupported)?;
    let body = h.get(&format!("/1/popularity/top-recordings-for-artist/{id}"))?;
    let mut seen = HashSet::new();
    let top: Vec<Value> = body
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| {
            r["recording_name"]
                .as_str()
                .is_some_and(|t| seen.insert(t.trim().to_lowercase()))
        })
        .filter_map(map::top_track)
        .take(limit.min(MAX_TOP) as usize)
        .collect();
    Ok(json!(top))
}

/// One popularity (0 to 100) per recording id, none for a track without a known recording.
pub fn track_popularity(h: &impl Http, ids: &[Option<String>]) -> R<Vec<Option<f32>>> {
    let mut known: Vec<String> = ids.iter().flatten().filter_map(|i| map::uuid(i)).collect();
    known.sort_unstable();
    known.dedup();
    let mut listens: HashMap<String, f64> = HashMap::new();
    for chunk in known.chunks(RECORDINGS_PER_CALL) {
        let rows = h.post(
            "/1/popularity/recording",
            &json!({ "recording_mbids": chunk }),
        )?;
        listens.extend(rows.as_array().into_iter().flatten().filter_map(|r| {
            let id = map::uuid(r["recording_mbid"].as_str()?)?;
            Some((id, r["total_listen_count"].as_f64()?))
        }));
    }
    Ok(ids
        .iter()
        .map(|i| {
            let n = listens.get(&map::uuid(i.as_deref()?)?)?;
            Some(map::popularity(*n))
        })
        .collect())
}

/// The week's most listened albums, artists or recordings, as search hits.
/// `target` is `artist`, `recording` or anything else for albums.
pub fn trending(h: &impl Http, target: &str) -> R<Value> {
    let (path, key) = match target {
        "artist" => ("artists", "artists"),
        "recording" => ("recordings", "recordings"),
        _ => ("release-groups", "release_groups"),
    };
    let body = h.get(&format!(
        "/1/stats/sitewide/{path}?count={TRENDING}&range=week"
    ))?;
    let rows = array(&body["payload"], key);
    let hits: Vec<Value> = match target {
        "artist" => rows.iter().filter_map(map::trending_artist).collect(),
        "recording" => {
            let ids: Vec<&str> = rows
                .iter()
                .filter_map(|r| r["recording_mbid"].as_str())
                .collect();
            let meta = h
                .get(&format!(
                    "/1/metadata/recording/?recording_mbids={}&inc=release+artist",
                    ids.join(",")
                ))
                .unwrap_or(Value::Null);
            rows.iter()
                .filter_map(|r| {
                    map::trending_recording(r, meta.get(r["recording_mbid"].as_str()?)?)
                })
                .collect()
        }
        _ => rows.iter().filter_map(map::trending_album).collect(),
    };
    Ok(json!(hits))
}
