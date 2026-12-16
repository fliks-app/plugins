use crate::api::*;
use crate::map;
use fliks_plugin_sdk_provider::ProviderError;
use serde_json::{Value, json};
use std::cell::RefCell;

const GROUP: &str = "11111111-1111-4111-8111-111111111111";
const ARTIST: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const REC_A: &str = "77777777-7777-4777-8777-777777777777";
const REC_B: &str = "88888888-8888-4888-8888-888888888888";

#[derive(Default)]
struct Fake {
    /// The answer of every GET, by path prefix.
    get: Vec<(&'static str, Value)>,
    post: Option<Value>,
    posts: RefCell<Vec<Value>>,
}

impl Http for Fake {
    fn get(&self, path: &str) -> R<Value> {
        self.get
            .iter()
            .find(|(p, _)| path.starts_with(p))
            .map(|(_, v)| v.clone())
            .ok_or(ProviderError::NotFound)
    }

    fn post(&self, _path: &str, body: &Value) -> R<Value> {
        self.posts.borrow_mut().push(body.clone());
        self.post.clone().ok_or(ProviderError::NotFound)
    }
}

fn top_fx() -> Value {
    let p = format!(
        "{}/tests/fixtures/top_recordings.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

#[test]
fn popularity_is_zero_to_a_hundred_by_log_of_listens() {
    assert_eq!(map::popularity(0.0), 0.0);
    assert!((map::popularity(9.0) - 12.5).abs() < 1e-4);
    assert_eq!(map::popularity(1e12), 100.0);
}

#[test]
fn top_tracks_drop_repeated_titles_and_unknown_recordings() {
    let h = Fake {
        get: vec![("/1/popularity/top-recordings-for-artist/", top_fx())],
        ..Fake::default()
    };
    let top = top_tracks(&h, Some(ARTIST), 10).unwrap();
    let top = top.as_array().unwrap();
    assert_eq!(top.len(), 3);
    assert_eq!(top[0]["title"], "Placeholder Song");
    assert_eq!(
        (top[0]["durationMs"].clone(), top[0]["listenCount"].clone()),
        (json!(183000), json!(900))
    );
    assert_eq!(
        top[0]["coverUrl"],
        "https://coverartarchive.org/release/44444444-4444-4444-8444-444444444444/front-250"
    );
    assert_eq!(top[2]["albumTitle"], "Unknown Album");
    assert!(top[2].get("coverUrl").is_none());
    assert_eq!(
        top_tracks(&h, Some(ARTIST), 2)
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn top_tracks_need_an_artist_id() {
    let h = Fake::default();
    assert!(matches!(
        top_tracks(&h, None, 10),
        Err(ProviderError::Unsupported)
    ));
}

#[test]
fn track_popularity_is_one_batch_in_input_order() {
    let h = Fake {
        post: Some(json!([{"recording_mbid": REC_A, "total_listen_count": 9.0}])),
        ..Fake::default()
    };
    let ids = [
        Some(REC_A.to_owned()),
        None,
        Some(REC_B.to_owned()),
        Some(REC_A.to_owned()),
    ];
    let p = track_popularity(&h, &ids).unwrap();
    assert!((p[0].unwrap() - 12.5).abs() < 1e-4);
    assert_eq!((p[1], p[2]), (None, None));
    assert_eq!(p[3], p[0]);
    assert_eq!(h.posts.borrow().len(), 1);
    assert_eq!(
        h.posts.borrow()[0]["recording_mbids"],
        json!([REC_A, REC_B])
    );
}

#[test]
fn track_popularity_without_recordings_sends_nothing() {
    let h = Fake::default();
    assert_eq!(track_popularity(&h, &[None]).unwrap(), vec![None]);
    assert!(h.posts.borrow().is_empty());
}

#[test]
fn trending_recordings_carry_their_release_group_and_skip_the_unknown() {
    let rec = "6f33dc05-cdc0-4a2f-8039-e8fed082eec6";
    let h = Fake {
        get: vec![
            (
                "/1/stats/sitewide/recordings",
                json!({"payload": {"recordings": [
                    {"recording_mbid": rec, "track_name": "Swim", "artist_name": "Band", "artist_mbids": [ARTIST]},
                    {"recording_mbid": REC_A, "track_name": "No metadata", "artist_name": "Band"},
                ]}}),
            ),
            (
                "/1/metadata/recording/",
                json!({rec: {
                    "recording": {"length": 159007},
                    "release": {"release_group_mbid": GROUP, "name": "Album", "year": 2026},
                }}),
            ),
        ],
        ..Fake::default()
    };
    let hits = trending(&h, "recording").unwrap();
    let hits = hits.as_array().unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["album"]["externalId"], GROUP);
    assert_eq!(hits[0]["album"]["firstReleaseDate"], "2026");
    assert_eq!(hits[0]["durationMs"], 159007);
    assert_eq!(hits[0]["artists"][0]["id"], ARTIST);
}

#[test]
fn trending_albums_and_artists_map_the_sitewide_rows() {
    let h = Fake {
        get: vec![
            (
                "/1/stats/sitewide/release-groups",
                json!({"payload": {"release_groups": [
                    {"release_group_mbid": GROUP, "release_group_name": "Album", "artist_name": "Band", "listen_count": 9},
                ]}}),
            ),
            (
                "/1/stats/sitewide/artists",
                json!({"payload": {"artists": [
                    {"artist_mbid": ARTIST, "artist_name": "Band"},
                ]}}),
            ),
        ],
        ..Fake::default()
    };
    let albums = trending(&h, "album").unwrap();
    assert_eq!(albums[0]["externalId"], GROUP);
    assert_eq!(albums[0]["popularity"], 12.5);
    assert_eq!(trending(&h, "artist").unwrap()[0]["name"], "Band");
    assert!(trending(&Fake::default(), "album").is_err());
}
