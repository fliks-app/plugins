//! The Deezer autocomplete answer as music-search hits, over bytes so recorded bodies stand in for the network.
use fliks_plugin_sdk_provider::ProviderError;
use provider_common::http::{json_reply, status_error};
use serde_json::{Value, json};

pub type R<T> = Result<T, ProviderError>;

pub const HITS: u32 = 50;

pub fn params(q: &str, page: u32) -> Vec<(&'static str, String)> {
    let mut p = vec![("q", q.to_owned()), ("limit", HITS.to_string())];
    if page > 1 {
        p.push(("index", ((page - 1) * HITS).to_string()));
    }
    p
}

/// 503 is a rate limit; Deezer answers a quota error as a 200 with an `error` body (code 4).
pub fn reply(status: u16, retry_after: Option<&str>, body: &[u8]) -> R<String> {
    let retry = retry_after.and_then(|r| r.trim().parse().ok());
    if status == 503 {
        return Err(status_error(429, retry, ""));
    }
    let v = json_reply(status, retry_after, body)?;
    if let Some(e) = v.get("error") {
        return Err(match e["code"].as_u64() {
            Some(4) => status_error(429, retry, ""),
            _ => provider_common::http::upstream(None, e["message"].as_str().unwrap_or("error")),
        });
    }
    Ok(hits(&v).to_string())
}

fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
}

fn id(v: &Value) -> Option<String> {
    v["id"].as_u64().filter(|i| *i > 0).map(|i| i.to_string())
}

fn compact(v: Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(m.into_iter().filter(|(_, v)| !v.is_null()).collect()),
        v => v,
    }
}

fn credit(a: &Value) -> Option<Value> {
    Some(json!({"name": s(a, "name")?}))
}

/// `artist` is the credit of an album record that carries none of its own (a track's album).
fn album(a: &Value, artist: &Value) -> Option<Value> {
    let kind = s(a, "record_type").map(str::to_lowercase);
    let compilation = kind.as_deref() == Some("compile");
    Some(compact(json!({
        "hitType": "album",
        "externalId": id(a)?,
        "title": s(a, "title")?,
        "artists": credit(a.get("artist").unwrap_or(artist)).into_iter().collect::<Vec<_>>(),
        "posterUrl": s(a, "cover_medium"),
        "primaryType": if compilation { Some("album".into()) } else { kind },
        "secondaryTypes": compilation.then(|| json!(["compilation"])),
        "mediaType": "album",
        "sourceUrl": s(a, "link"),
    })))
}

fn artist(a: &Value) -> Option<Value> {
    Some(compact(json!({
        "hitType": "artist",
        "externalId": id(a)?,
        "name": s(a, "name")?,
        "imageUrl": s(a, "picture_medium"),
    })))
}

fn recording(t: &Value) -> Option<Value> {
    if t["readable"].as_bool() == Some(false) {
        return None;
    }
    let by = t.get("artist").unwrap_or(&Value::Null);
    let mut album = album(t.get("album")?, by)?;
    album.as_object_mut()?.remove("hitType");
    Some(compact(json!({
        "hitType": "recording",
        "externalId": id(t)?,
        "title": s(t, "title")?,
        "artists": credit(by).into_iter().collect::<Vec<_>>(),
        "durationMs": t["duration"].as_u64().filter(|d| *d > 0).map(|d| d * 1000),
        "album": album,
    })))
}

/// Albums first, then artists, then recordings, each in Deezer's ranking.
fn hits(v: &Value) -> Value {
    let data = |k: &str| v[k]["data"].as_array().map_or(&[][..], Vec::as_slice);
    let none = Value::Null;
    data("albums")
        .iter()
        .filter_map(|a| album(a, &none))
        .chain(data("artists").iter().filter_map(artist))
        .chain(data("tracks").iter().filter_map(recording))
        .collect()
}
