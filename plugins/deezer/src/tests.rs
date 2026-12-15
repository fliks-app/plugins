//! The mapping against a recorded body (no network).
use crate::api::*;
use fliks_plugin_sdk_provider::ProviderError;
use serde_json::{Value, json};

fn fx(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn out() -> Vec<Value> {
    serde_json::from_str(&reply(200, None, &fx("autocomplete.json")).unwrap()).unwrap()
}

fn of<'a>(v: &'a [Value], t: &str) -> Vec<&'a Value> {
    v.iter().filter(|h| h["hitType"] == t).collect()
}

#[test]
fn albums_map_with_type_and_credit() {
    let v = out();
    let a = of(&v, "album");
    assert_eq!(a.len(), 3);
    assert_eq!(a[0]["externalId"], "1006");
    assert_eq!(a[0]["title"], "Sample Album1");
    assert_eq!(a[0]["artists"], json!([{"name": "Sample Artist1"}]));
    assert_eq!(a[0]["primaryType"], "single");
    assert_eq!(a[0]["mediaType"], "album");
    assert!(a[0]["posterUrl"].as_str().unwrap().contains("dzcdn.net"));
    assert!(
        a[0]["sourceUrl"]
            .as_str()
            .unwrap()
            .starts_with("https://www.deezer.com/album/")
    );
    assert_eq!(a[1]["primaryType"], "album");
    assert_eq!(a[1]["secondaryTypes"], json!(["compilation"]));
}

#[test]
fn artists_carry_their_picture() {
    let v = out();
    let a = of(&v, "artist");
    assert_eq!(a.len(), 3);
    assert_eq!(a[0]["externalId"], "1013");
    assert_eq!(a[0]["name"], "Sample Artist1");
    assert!(a[0]["imageUrl"].as_str().unwrap().contains("250x250"));
}

#[test]
fn recordings_embed_their_album_and_drop_unreadable() {
    let v = out();
    let r = of(&v, "recording");
    assert_eq!(r.len(), 2);
    assert_eq!(r[0]["externalId"], "1001");
    assert_eq!(r[0]["album"]["externalId"], "1003");
    assert_eq!(r[0]["title"], "Sample Track1");
    assert_eq!(r[0]["artists"], json!([{"name": "Sample Artist1"}]));
    assert_eq!(r[0]["durationMs"], json!(355_000));
    assert_eq!(r[0]["album"]["title"], "Sample Album1");
    assert_eq!(
        r[0]["album"]["artists"],
        json!([{"name": "Sample Artist1"}])
    );
    assert!(r[0]["album"].get("hitType").is_none());
}

#[test]
fn statuses_and_error_bodies_map_to_the_provider_contract() {
    assert!(matches!(
        reply(200, None, &fx("quota.json")),
        Err(ProviderError::RateLimited(_))
    ));
    assert!(matches!(
        reply(503, Some("2"), b""),
        Err(ProviderError::RateLimited(Some(2)))
    ));
    assert!(matches!(
        reply(429, None, b"{}"),
        Err(ProviderError::RateLimited(None))
    ));
    assert!(matches!(
        reply(200, None, br#"{"error":{"code":800,"message":"no data"}}"#),
        Err(ProviderError::Upstream(_))
    ));
}

#[test]
fn paging_sets_the_offset() {
    let get =
        |p: &[(&str, String)], k: &str| p.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone());
    assert_eq!(get(&params("x", 1), "index"), None);
    assert_eq!(get(&params("x", 3), "index").as_deref(), Some("100"));
    assert_eq!(get(&params("x", 1), "limit").as_deref(), Some("50"));
}
