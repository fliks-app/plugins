//! ListenBrainz JSON to the discovery records and the search hits the host reads.
use serde_json::{Value, json};

const WEB: &str = "https://musicbrainz.org";
const CAA: &str = "https://coverartarchive.org";

fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k)?.as_str().map(str::trim).filter(|t| !t.is_empty())
}

/// An object without its null entries.
fn compact(v: Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(m.into_iter().filter(|(_, v)| !v.is_null()).collect()),
        v => v,
    }
}

/// A MusicBrainz id as the core stores it: a UUID in lower case.
pub fn uuid(id: &str) -> Option<String> {
    let id = id.trim().to_lowercase();
    let ok = id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        });
    ok.then_some(id)
}

/// 0 to 100 from a listen count: 100 million listens score 100.
pub fn popularity(listens: f64) -> f32 {
    (12.5 * (listens.max(0.0) + 1.0).log10()).min(100.0) as f32
}

fn cover_of_group(id: &str) -> String {
    format!("{CAA}/release-group/{id}/front-500")
}

fn url_of(kind: &str, id: &str) -> String {
    format!("{WEB}/{kind}/{id}")
}

/// A most listened recording of an artist; none without a valid recording id.
pub fn top_track(r: &Value) -> Option<Value> {
    let cover = s(r, "caa_release_mbid")
        .and_then(uuid)
        .map(|c| format!("{CAA}/release/{c}/front-250"));
    Some(compact(json!({
        "recordingId": uuid(s(r, "recording_mbid")?)?,
        "title": s(r, "recording_name")?,
        "durationMs": r.get("length").and_then(Value::as_u64).filter(|l| *l > 0),
        "listenCount": r.get("total_listen_count"),
        "albumTitle": s(r, "release_name"),
        "coverUrl": cover,
    })))
}

fn listened_artists(r: &Value) -> Vec<Value> {
    let ids = r.get("artist_mbids").and_then(Value::as_array);
    match s(r, "artist_name") {
        Some(name) => vec![compact(json!({
            "name": name,
            "id": ids.and_then(|i| i.first()?.as_str()).and_then(uuid),
        }))],
        None => vec![],
    }
}

/// A sitewide release group as an album record.
pub fn trending_album(r: &Value) -> Option<Value> {
    let id = s(r, "release_group_mbid").and_then(uuid)?;
    Some(compact(json!({
        "externalId": id,
        "title": s(r, "release_group_name")?,
        "posterUrl": cover_of_group(&id),
        "sourceUrl": url_of("release-group", &id),
        "artists": listened_artists(r),
        "popularity": r.get("listen_count").and_then(Value::as_f64).map(popularity),
        "mediaType": "album",
    })))
}

/// A sitewide artist as an artist hit.
pub fn trending_artist(r: &Value) -> Option<Value> {
    Some(json!({ "externalId": s(r, "artist_mbid").and_then(uuid)?, "name": s(r, "artist_name")? }))
}

/// A sitewide recording, with its release group from the recording metadata `meta`.
pub fn trending_recording(r: &Value, meta: &Value) -> Option<Value> {
    let rel = &meta["release"];
    let group = s(rel, "release_group_mbid").and_then(uuid)?;
    let artists = listened_artists(r);
    Some(compact(json!({
        "externalId": s(r, "recording_mbid").and_then(uuid)?,
        "title": s(r, "track_name")?,
        "durationMs": meta["recording"]["length"].as_u64().filter(|l| *l > 0),
        "artists": artists,
        "album": compact(json!({
            "externalId": group,
            "title": s(rel, "name")?,
            "firstReleaseDate": rel["year"].as_u64().map(|y| y.to_string()),
            "posterUrl": cover_of_group(&group),
            "sourceUrl": url_of("release-group", &group),
            "artists": artists,
            "mediaType": "album",
        })),
    })))
}
