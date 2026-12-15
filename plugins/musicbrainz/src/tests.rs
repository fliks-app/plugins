//! The lookups against recorded bodies through a fake transport (no network).
use crate::api::*;
use crate::map::{self, Target};
use fliks_plugin_sdk_provider::ProviderError;
use serde_json::{Value, json};
use std::cell::RefCell;

const GROUP: &str = "11111111-1111-4111-8111-111111111111";
const RELEASE: &str = "44444444-4444-4444-8444-444444444444";
const REC_A: &str = "fa294381-91cb-4e44-ba5f-abb570e378f3";
const REC_B: &str = "8ca3832b-0000-4000-8000-000000000000";
const ARTIST: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";

fn fx(name: &str) -> Value {
    let p = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

#[derive(Default)]
struct Fake {
    /// Every `query` text asked of MusicBrainz.
    queries: RefCell<Vec<String>>,
    popularity: Option<Value>,
    /// The answer of a text search, in place of the default fixture.
    search: Option<Value>,
    top: Option<Value>,
    /// The answer of a recording metadata lookup.
    meta: Option<Value>,
    /// The `(recording, offset)` of every release browse.
    browses: RefCell<Vec<(String, String)>>,
}

impl Fake {
    fn queries(&self) -> Vec<String> {
        self.queries.borrow().clone()
    }
}

impl Http for Fake {
    fn caa(&self, _path: &str) -> R<Value> {
        Err(ProviderError::NotFound)
    }

    fn mb(&self, path: &str, query: &[(&str, String)]) -> R<Value> {
        self.queries.borrow_mut().extend(
            query
                .iter()
                .filter(|(k, _)| *k == "query")
                .map(|(_, v)| v.clone()),
        );
        let has = |k: &str| query.iter().any(|(n, _)| *n == k);
        if let Some(b) = &self.search
            && (path == "/recording" || has("query"))
        {
            return Ok(b.clone());
        }
        if path == "/release"
            && let Some((_, rec)) = query.iter().find(|(k, _)| *k == "recording")
        {
            let off = query
                .iter()
                .find(|(k, _)| *k == "offset")
                .unwrap()
                .1
                .clone();
            self.browses.borrow_mut().push((rec.clone(), off.clone()));
            return Ok(match (rec.as_str(), off.as_str()) {
                (REC_A, "0") => fx("release_browse_p1.json"),
                (REC_A, "100") => fx("release_browse_p2.json"),
                (REC_B, "0") => {
                    let mut b = fx("release_browse_p2.json");
                    b["release-count"] = json!(50);
                    b
                }
                _ => json!({"release-count": 0, "releases": []}),
            });
        }
        if path == "/release"
            && let Some((_, v)) = query.iter().find(|(k, _)| *k == "query")
            && let Some(code) = v.strip_prefix("barcode:")
        {
            return Ok(match code {
                "123456789012" => json!({"releases": []}),
                _ => {
                    let mut b = fx("isrc.json");
                    b["releases"] = b["recordings"][0]["releases"].take();
                    b
                }
            });
        }
        Ok(match path {
            "/isrc/USAAA2400002" => fx("isrc_recordings.json"),
            "/artist" => fx("search_artist.json"),
            "/recording" => fx("search_recording.json"),
            "/release-group" if has("query") => fx("search.json"),
            "/release-group" => fx("rg_browse.json"),
            "/release" if has("query") => fx("reid_search.json"),
            "/release" => fx("releases.json"),
            "/url" => {
                let r = query.iter().find(|(k, _)| *k == "resource").unwrap();
                if r.1.contains("0000") {
                    fx("url.json")
                } else {
                    return Err(ProviderError::NotFound);
                }
            }
            "/isrc/USAAA2400001" => fx("isrc.json"),
            p if p == format!("/release-group/{GROUP}") => fx("group.json"),
            p if p == format!("/release/{RELEASE}") && has("inc") => {
                if query.iter().any(|(_, v)| v.contains("recordings")) {
                    fx("release.json")
                } else {
                    fx("release_group.json")
                }
            }
            p if p == format!("/artist/{ARTIST}") => fx("artist.json"),
            _ => return Err(ProviderError::NotFound),
        })
    }

    fn lb(&self, _path: &str, _body: &Value) -> Option<Value> {
        self.popularity.clone()
    }

    fn lb_get(&self, path: &str) -> Option<Value> {
        if path.starts_with("/1/metadata/recording/") {
            return self.meta.clone();
        }
        self.top.clone()
    }
}

fn ids(v: &[Value]) -> Vec<&str> {
    v.iter()
        .map(|a| a["externalId"].as_str().unwrap())
        .collect()
}

#[test]
fn search_reranks_by_exact_title_type_and_releases() {
    let h = Fake::default();
    let hits = search(
        &h,
        "Placeholder Album",
        None,
        Some("Example Artist"),
        None,
        Some(2004),
        1,
    )
    .unwrap();
    // The exact title as an album comes before the live variant the search ranked first.
    assert_eq!(
        ids(&hits),
        [
            GROUP,
            "33333333-3333-4333-8333-333333333333",
            "22222222-2222-4222-8222-222222222222"
        ]
    );
    let q = h.queries().remove(0);
    assert!(q.contains(r#"(releasegroup:"Placeholder" OR artist:"Placeholder") AND (releasegroup:"Album" OR artist:"Album")"#));
    assert!(q.contains("artist:\"Example Artist\""));
    assert!(q.contains("firstreleasedate:2004"));
    assert!(!q.contains("firstreleasedate:2004*"));
}

#[test]
fn a_hit_is_an_album_record() {
    let h = Fake::default();
    let a = &search(&h, "Placeholder Album", None, None, None, None, 1).unwrap()[0];
    assert_eq!(a["externalId"], GROUP);
    assert_eq!(a["primaryType"], "album");
    assert_eq!(a["secondaryTypes"], json!([]));
    assert_eq!(a["firstReleaseDate"], "2004-05-01");
    assert_eq!(a["releaseCount"], 12);
    assert_eq!(a["mediaType"], "album");
    assert_eq!(
        a["posterUrl"],
        format!("https://coverartarchive.org/release-group/{GROUP}/front-500")
    );
    assert_eq!(
        a["sourceUrl"],
        format!("https://musicbrainz.org/release-group/{GROUP}")
    );
    assert_eq!(a["artists"][0]["joinPhrase"], " feat. ");
    assert_eq!(a["artists"][1]["name"], "Guest Person");
    assert_eq!(a["artists"][1]["creditedName"], "Guest");
    assert_eq!(a["artists"][1]["sortName"], "Person, Guest");
    assert!(a["artists"][0].get("creditedName").is_none());
}

#[test]
fn author_id_wins_over_the_author_name() {
    let h = Fake::default();
    search(&h, "x", None, Some("Name"), Some(ARTIST), None, 1).unwrap();
    let q = h.queries().remove(0);
    assert!(q.contains(&format!("arid:{ARTIST}")) && !q.contains("artist:"));
}

#[test]
fn listenbrainz_popularity_is_reported_not_ranked() {
    let pop = |n: f64| {
        Some(json!([
            {"release_group_mbid": "33333333-3333-4333-8333-333333333333", "total_listen_count": n},
            {"release_group_mbid": "22222222-2222-4222-8222-222222222222", "total_listen_count": 1.0},
        ]))
    };
    let run = |n| {
        let h = Fake {
            popularity: pop(n),
            ..Fake::default()
        };
        search(&h, "Placeholder Album", None, None, None, None, 1).unwrap()
    };
    let (a, b) = (run(9_000_000.0), run(0.0));
    assert_eq!(ids(&a), ids(&b));
    assert_eq!(a[1]["popularity"], 9_000_000.0);
    assert_eq!(b[1]["popularity"], 0.0);
}

#[test]
fn a_pool_ranks_the_same_on_every_page() {
    let g = |i: usize| json!({"id": format!("{i:08x}-0000-4000-8000-000000000000"), "title": "Same", "score": 100});
    let pool: Vec<Value> = (0..60).rev().map(g).collect();
    let page = |skip, n: f64| {
        let h = Fake {
            popularity: Some(json!([
                {"release_group_mbid": format!("{:08x}-0000-4000-8000-000000000000", 59), "total_listen_count": n},
            ])),
            ..Fake::default()
        };
        hits(&pool, "same", skip, &h)
    };
    let first: Vec<Value> = page(0, 0.0).into_iter().chain(page(25, 0.0)).collect();
    let again: Vec<Value> = page(0, 1e9).into_iter().chain(page(25, 1e9)).collect();
    let order = |v: &[Value]| {
        v.iter()
            .map(|a| a["externalId"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(order(&first), order(&again));
    assert_eq!(first.len(), 50);
    assert_eq!(
        first[0]["externalId"],
        "00000000-0000-4000-8000-000000000000"
    );
}

#[test]
fn search_text_is_escaped() {
    assert_eq!(map::escape(r#"a+b "c" (d)/e"#), r#"a\+b \"c\" \(d\)\/e"#);
}

#[test]
fn token_query_requires_each_word_in_a_field() {
    let f = ["recording", "artist"];
    assert_eq!(
        map::token_query("Manhattan-Kaboul renaud", &f),
        r#"(recording:"Manhattan-Kaboul" OR artist:"Manhattan-Kaboul") AND (recording:"renaud" OR artist:"renaud")"#
    );
    assert_eq!(
        map::token_query("l'été  café", &["recording"]),
        r#"(recording:"l'été") AND (recording:"café")"#
    );
    assert_eq!(
        map::token_query(r#"say "hi" a\b"#, &["recording"]),
        r#"(recording:"say") AND (recording:"\"hi\"") AND (recording:"a\\b")"#
    );
    assert_eq!(
        map::token_query("solo", &["recording"]),
        r#"(recording:"solo")"#
    );
    assert_eq!(map::token_query("  ", &["recording"]), "");
}

#[test]
fn targets_are_told_from_text() {
    assert_eq!(map::target(GROUP), Target::Id(GROUP.into()));
    assert_eq!(
        map::target(&format!(
            "https://musicbrainz.org/release-group/{}?x=1",
            GROUP.to_uppercase()
        )),
        Target::Group(GROUP.into())
    );
    assert_eq!(
        map::target(&format!("https://beta.musicbrainz.org/release/{RELEASE}")),
        Target::Release(RELEASE.into())
    );
    assert_eq!(
        map::target(&format!("https://musicbrainz.org/artist/{ARTIST}")),
        Target::Artist(ARTIST.into())
    );
    assert_eq!(map::target("https://example.org/artist/x"), Target::Text);
    assert_eq!(map::target("https://musicbrainz.org/label/x"), Target::Text);
    assert_eq!(map::target("placeholder"), Target::Text);
}

#[test]
fn a_group_url_a_release_url_and_a_bare_id_resolve() {
    let h = Fake::default();
    let url = format!("https://musicbrainz.org/release-group/{GROUP}");
    assert_eq!(
        ids(&search(&h, &url, None, None, None, None, 1).unwrap()),
        [GROUP]
    );
    let rel = format!("https://musicbrainz.org/release/{RELEASE}");
    assert_eq!(
        ids(&search(&h, &rel, None, None, None, None, 1).unwrap()),
        [GROUP]
    );
    // A bare release id is no group, then a release.
    assert_eq!(
        ids(&search(&h, RELEASE, None, None, None, None, 1).unwrap()),
        [GROUP]
    );
    // A bare artist id is neither: its release groups.
    let a = search(&h, ARTIST, None, None, None, None, 1).unwrap();
    assert_eq!(ids(&a), [GROUP]);
}

#[test]
fn work_maps_the_group() {
    let a = work(&Fake::default(), GROUP).unwrap();
    assert_eq!(a["secondaryTypes"], json!(["compilation"]));
    assert!(
        a.get("overview").is_none(),
        "the annotation is editor notes"
    );
    assert_eq!(a["genres"], json!(["electronic", "ambient", "idm"]));
    assert_eq!(a["releaseCount"], 2);
    assert!(matches!(
        work(&Fake::default(), "nope"),
        Err(ProviderError::NotFound)
    ));
}

#[test]
fn track_popularity_comes_from_one_recording_batch() {
    let h = Fake {
        popularity: Some(json!([
            {"recording_mbid": "77777777-7777-4777-8777-777777777777", "total_listen_count": 1234.0},
        ])),
        ..Fake::default()
    };
    let t = edition(&h, RELEASE).unwrap()["tracks"].clone();
    assert_eq!(t[0]["popularity"], 1234.0);
    assert!(t[1].get("popularity").is_none());
    let none = edition(&Fake::default(), RELEASE).unwrap();
    assert!(none["tracks"][0].get("popularity").is_none());
}

#[test]
fn children_are_the_releases() {
    let c = children(&Fake::default(), GROUP).unwrap();
    assert_eq!(c.len(), 3);
    assert_eq!(c[0]["country"], "XW");
    assert_eq!(c[0]["status"], "official");
    assert_eq!(c[0]["media"], "cd");
    assert_eq!(c[0]["barcode"], "012345678905");
    assert_eq!(c[0]["catalogNumber"], "CAT-1");
    assert_eq!(c[0]["label"], "Example Label");
    assert_eq!(c[0]["trackCount"], 3);
    assert_eq!(c[0]["discCount"], 2);
    assert_eq!(c[1]["country"], "FR");
    assert_eq!(c[1]["status"], "pseudo-release");
    assert_eq!(c[1]["media"], "vinyl");
    assert_eq!(c[1]["disambiguation"], "deluxe");
    assert!(c[0].get("disambiguation").is_none());
    assert!(c[1].get("barcode").is_none());
}

#[test]
fn the_edition_carries_the_tracklist_with_credits_and_works() {
    let e = edition(&Fake::default(), RELEASE).unwrap();
    assert_eq!(e["externalId"], RELEASE);
    assert_eq!(e["language"], "eng");
    assert_eq!(e["disambiguation"], "placeholder edition");
    assert_eq!(e["releaseGroupId"], "22222222-aaaa-4aaa-8aaa-000000000003");
    assert_eq!(
        e["coverUrl"],
        format!("https://coverartarchive.org/release/{RELEASE}/front-500")
    );
    let t = e["tracks"].as_array().unwrap();
    assert_eq!(t.len(), 3);
    let first = &t[0];
    assert_eq!(first["discNumber"], 1);
    assert_eq!(first["discTitle"], "First disc");
    assert_eq!(first["position"], 1);
    assert_eq!(first["number"], 1);
    assert_eq!(first["durationMs"], 181_000);
    assert_eq!(first["isrc"], "USAAA2400001");
    assert_eq!(first["recordingId"], "77777777-7777-4777-8777-777777777777");
    assert_eq!(
        first["releaseTrackId"],
        "66666666-6666-4666-8666-666666666666"
    );
    assert_eq!(first["artists"][0]["name"], "Example Artist");
    let credits: Vec<(&str, &str, Option<&str>)> = first["credits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["name"].as_str().unwrap(),
                c["role"].as_str().unwrap(),
                c["instrument"].as_str(),
            )
        })
        .collect();
    assert_eq!(
        credits,
        [
            ("Guest Person", "performer", Some("guitar, bass guitar")),
            ("Example Artist", "performer", Some("vocals")),
            ("Placeholder Conductor", "conductor", None),
            ("Placeholder Composer", "composer", None),
            ("Placeholder Lyricist", "lyricist", None),
        ]
    );
    let w = &first["works"][0];
    assert_eq!(w["title"], "Placeholder Movement");
    assert_eq!(w["parentTitle"], "Placeholder Suite");
    assert_eq!(w["parentId"], "99999999-9999-4999-8999-999999999999");
    assert_eq!(w["composer"]["name"], "Placeholder Composer");
    // The printed number `A2` is a label; a zero length is no duration; the disc restarts the numbers, not the position.
    assert_eq!(t[1]["label"], "A2");
    assert!(t[1].get("number").is_none() && t[1].get("durationMs").is_none());
    assert_eq!(
        (t[2]["discNumber"].as_u64(), t[2]["position"].as_u64()),
        (Some(2), Some(3))
    );
}

#[test]
fn the_person_is_the_artist() {
    let p = person(&Fake::default(), ARTIST).unwrap();
    assert_eq!(p["id"], ARTIST);
    assert_eq!(p["type"], "group");
    assert_eq!(p["birthday"], "1999-04");
    assert_eq!(p["deathday"], "2010");
    assert_eq!(p["placeOfBirth"], "Example City");
    assert_eq!(p["biography"], "A placeholder biography.");
    assert_eq!(p["disambiguation"], "placeholder");
}

#[test]
fn credits_are_the_discography_without_broken_entries() {
    let c = credits(&Fake::default(), ARTIST).unwrap();
    assert_eq!(ids(c["albums"].as_array().unwrap()), [GROUP]);
}

#[test]
fn top_recordings_match_groups_by_title_and_search_the_misses_once() {
    let h = Fake {
        top: Some(fx("top_recordings.json")),
        ..Fake::default()
    };
    let c = credits(&h, ARTIST).unwrap();
    let top = c["topRecordings"].as_array().unwrap();
    // The repeated title and the record without a UUID are dropped.
    assert_eq!(top.len(), 3);
    assert_eq!(top[0]["albumExternalId"], GROUP);
    assert_eq!(
        (top[0]["durationMs"].clone(), top[0]["listenCount"].clone()),
        (json!(183000), json!(900))
    );
    assert_eq!(
        top[0]["coverUrl"],
        format!("https://coverartarchive.org/release/{RELEASE}/front-250")
    );
    assert_eq!(
        top[1]["albumExternalId"],
        "66666666-6666-4666-8666-666666666666"
    );
    assert_eq!(top[2]["albumTitle"], "Unknown Album");
    assert!(top[2].get("albumExternalId").is_none());
    assert_eq!(
        h.queries(),
        ["reid:(55555555-5555-4555-8555-555555555555)"],
        "the one unmatched release is searched, once"
    );
}

#[test]
fn credits_without_listenbrainz_still_return_the_albums() {
    let c = credits(&Fake::default(), ARTIST).unwrap();
    assert!(c.get("topRecordings").is_none());
    assert_eq!(c["albums"].as_array().unwrap().len(), 1);
}

#[test]
fn find_by_resolves_a_barcode_with_or_without_the_leading_zero() {
    let h = Fake::default();
    // Same pick as an ISRC: the official plain album.
    assert_eq!(
        find_by(&h, "barcode", "0 123456 789012")
            .unwrap()
            .as_deref(),
        Some("11111111-1111-4111-8111-111111111111")
    );
    // A 12-digit UPC that finds nothing is retried as an EAN-13.
    assert_eq!(
        find_by(&h, "barcode", "123456789012").unwrap().as_deref(),
        Some("11111111-1111-4111-8111-111111111111")
    );
    assert_eq!(find_by(&h, "barcode", "-").unwrap(), None);
}

#[test]
fn find_by_resolves_urls_and_isrc() {
    let h = Fake::default();
    // A Spotify URL attached to a release resolves through the release's group.
    assert_eq!(
        find_by(&h, "spotify", "0000000000000000000000")
            .unwrap()
            .as_deref(),
        Some(GROUP)
    );
    assert_eq!(find_by(&h, "deezer", "42").unwrap(), None);
    // The official plain album wins over a single, a compilation and a bootleg album.
    assert_eq!(
        find_by(&h, "isrc", "US-AAA-24-00001").unwrap().as_deref(),
        Some(GROUP)
    );
    assert_eq!(find_by(&h, "isrc", "USZZZ2400001").unwrap(), None);
    assert_eq!(find_by(&h, "imdb", "tt1").unwrap(), None);
}

#[test]
fn replies_map_to_provider_errors() {
    assert!(matches!(
        reply(503, Some("7"), b"{}"),
        Err(ProviderError::RateLimited(Some(7)))
    ));
    assert!(matches!(
        reply(404, None, b"{}"),
        Err(ProviderError::NotFound)
    ));
    assert!(matches!(
        reply(500, None, b"{\"error\":\"x\"}"),
        Err(ProviderError::Upstream(_))
    ));
    assert!(reply(200, None, b"{\"a\":1}").is_ok());
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn every_record_passes_the_host_checks() {
    use fliks_domain::music::provider as host;
    let h = Fake::default();
    for a in search(&h, "Placeholder Album", None, None, None, None, 1).unwrap() {
        host::album(&a).unwrap();
    }
    host::album(&work(&h, GROUP).unwrap()).unwrap();
    let kids = children(&h, GROUP).unwrap();
    assert_eq!(host::releases(&kids).kept.len(), 2);
    let e = host::edition(&edition(&h, RELEASE).unwrap()).unwrap();
    assert_eq!((e.tracks.len(), e.dropped), (3, 0));
    assert_eq!(e.tracks[0].credits.len(), 6);
    assert_eq!(
        e.tracks[0].works[0].composer.as_ref().unwrap().role,
        "composer"
    );
    host::person(&person(&h, ARTIST).unwrap()).unwrap();
    let c = credits(&h, ARTIST).unwrap();
    assert_eq!(host::albums(c["albums"].as_array().unwrap()).kept.len(), 1);
}

#[test]
fn an_artist_search_keeps_the_records_with_an_id_and_a_name() {
    let h = Fake::default();
    let hits = search_artists(&h, "Example (Artist)", 2).unwrap();
    assert_eq!(ids(&hits), [ARTIST, "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb"]);
    assert_eq!(
        (
            hits[0]["artistType"].clone(),
            hits[0]["country"].clone(),
            hits[0]["sortName"].clone()
        ),
        (json!("group"), json!("GB"), json!("Artist, Example"))
    );
    assert_eq!(hits[0]["disambiguation"], "placeholder band");
    assert!(hits[1].get("country").is_none());
    assert_eq!(h.queries(), [r"Example \(Artist\)"]);
}

#[test]
fn a_recording_is_listed_under_its_best_release_group_and_once_per_title() {
    let h = Fake::default();
    let hits = search_recordings(&h, "placeholder song", 1).unwrap();
    // The orphan has no release group, and the second record repeats the title of the first.
    assert_eq!(hits.len(), 1);
    let r = &hits[0];
    assert_eq!(r["externalId"], "dddddddd-dddd-4ddd-8ddd-dddddddddddd");
    assert_eq!(
        (r["title"].clone(), r["durationMs"].clone()),
        (json!("Placeholder Song"), json!(183000))
    );
    assert_eq!(r["artists"][0]["name"], "Example Artist");
    let a = &r["album"];
    assert_eq!(
        a["externalId"], "22222222-aaaa-4aaa-8aaa-000000000003",
        "official plain album first"
    );
    assert_eq!(
        r["release"]["externalId"],
        "11111111-aaaa-4aaa-8aaa-000000000003"
    );
    assert_eq!(r["release"]["title"], "Placeholder Album");
    assert_eq!(
        (a["title"].clone(), a["mediaType"].clone()),
        (json!("Placeholder Album"), json!("album"))
    );
    assert_eq!(a["firstReleaseDate"], "2004-05-01");
    assert_eq!(a["artists"][0]["name"], "Example Artist");
    assert!(
        a["posterUrl"]
            .as_str()
            .unwrap()
            .contains("coverartarchive.org/release-group/")
    );
}

#[test]
fn an_exact_album_title_outranks_repeated_words() {
    let single = json!({"title": "Bad Bad", "score": 100, "primary-type": "Single", "count": 1});
    let album = json!({"title": "Bad", "score": 62, "primary-type": "Album", "count": 47});
    assert!(map::score(&album, "bad") > map::score(&single, "bad"));
}

#[test]
fn an_exact_recording_on_an_official_album_comes_first() {
    let rel = |status: &str, kind: &str| json!({"status": status, "release-group": {"id": GROUP, "primary-type": kind}});
    let repeated =
        json!({"title": "Bad Bad Bad", "score": 100, "releases": [rel("Official", "Single")]});
    let single = json!({"title": "Bad", "score": 90, "releases": [rel("Official", "Single")]});
    let album = json!({"title": "Bad", "score": 90, "releases": [rel("Bootleg", "Single"), rel("Official", "Album")]});
    let s = |r: &Value| map::recording_score(r, "bad");
    assert!(s(&single) > s(&repeated));
    assert!(s(&album) > s(&single));
}

/// Live answers of 2026-11-12, cut to a few artists: the known one is first despite covers and repeated words.
#[test]
fn a_known_album_beats_repeated_words_and_namesakes() {
    let h = Fake {
        search: Some(fx("search_bad.json")),
        ..Fake::default()
    };
    let a = &search(&h, "bad", None, None, None, None, 1).unwrap()[0];
    assert_eq!(
        (a["title"].as_str(), a["artists"][0]["name"].as_str()),
        (Some("Bad"), Some("Michael Jackson"))
    );
}

#[test]
fn a_known_song_beats_its_covers_and_repeated_words() {
    for (text, fixture, by) in [
        ("bad", "search_recording_bad.json", "Michael Jackson"),
        ("africa", "search_recording_africa.json", "Toto"),
    ] {
        let h = Fake {
            search: Some(fx(fixture)),
            ..Fake::default()
        };
        let r = &search_recordings(&h, text, 1).unwrap()[0];
        assert_eq!(r["artists"][0]["name"], by, "{text}");
        assert!(r["title"].as_str().unwrap().eq_ignore_ascii_case(text));
    }
}

#[test]
fn text_searches_rank_a_pool_of_a_hundred_and_page_through_it() {
    assert_eq!(pool_of(1), (0, 0));
    assert_eq!(pool_of(4), (0, 75));
    assert_eq!(pool_of(5), (100, 0));
    let h = Fake::default();
    search(&h, "x", None, None, None, None, 1).unwrap();
    search_recordings(&h, "x", 1).unwrap();
    let q = h.queries();
    assert!(q[0].contains("primarytype:album^5"));
    assert!(
        q[1].starts_with(r#"(recording:"x" OR artist:"x" OR release:"x") AND (tag:[a TO z]^10"#)
    );
    // A page past the pool is empty, never a repeat of the first one.
    assert!(
        search_recordings(&h, "placeholder song", 2)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_title_shared_by_an_album_and_its_single_matches_the_album() {
    let albums = [
        json!({"title": "Thriller", "externalId": "single", "primaryType": "single", "secondaryTypes": []}),
        json!({"title": "Thriller", "externalId": "live", "primaryType": "album", "secondaryTypes": ["live"]}),
        json!({"title": "Thriller", "externalId": "studio", "primaryType": "album", "secondaryTypes": []}),
    ];
    assert_eq!(groups_by_title(&albums)["thriller"], "studio");
}

#[test]
fn trending_recordings_carry_their_release_group_and_skip_the_unknown() {
    let rec = "6f33dc05-cdc0-4a2f-8039-e8fed082eec6";
    let h = Fake {
        top: Some(json!({"payload": {"recordings": [
            {"recording_mbid": rec, "track_name": "Swim", "artist_name": "Band", "artist_mbids": [ARTIST]},
            {"recording_mbid": RELEASE, "track_name": "No metadata", "artist_name": "Band"},
        ]}})),
        meta: Some(json!({rec: {
            "recording": {"length": 159007},
            "release": {"release_group_mbid": GROUP, "name": "Album", "year": 2026},
        }})),
        ..Default::default()
    };
    let hits = trending(&h, "recording").unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["album"]["externalId"], GROUP);
    assert_eq!(hits[0]["album"]["firstReleaseDate"], "2026");
    assert_eq!(hits[0]["durationMs"], 159007);
    assert_eq!(hits[0]["artists"][0]["id"], ARTIST);
}

#[test]
fn trending_albums_and_artists_map_the_sitewide_rows() {
    let h = Fake {
        top: Some(json!({"payload": {
            "release_groups": [{"release_group_mbid": GROUP, "release_group_name": "Album", "artist_name": "Band", "listen_count": 12}],
            "artists": [{"artist_mbid": ARTIST, "artist_name": "Band"}],
        }})),
        ..Default::default()
    };
    let albums = trending(&h, "album").unwrap();
    assert_eq!(
        (
            albums[0]["externalId"].clone(),
            albums[0]["popularity"].clone()
        ),
        (json!(GROUP), json!(12))
    );
    assert_eq!(trending(&h, "artist").unwrap()[0]["name"], "Band");
    assert!(trending(&Fake::default(), "album").is_err());
}

#[test]
fn recording_releases_pages_the_browse_by_release_count() {
    let h = Fake::default();
    let ids = recording_releases(&h, "musicbrainz", &REC_A.to_uppercase()).unwrap();
    assert_eq!(ids.len(), 150);
    assert_eq!(ids[0], "10000000-0000-4000-8000-000000000000");
    let b = h.browses.borrow();
    assert_eq!(
        *b,
        vec![(REC_A.into(), "0".into()), (REC_A.into(), "100".into())]
    );
}

#[test]
fn recording_releases_of_an_isrc_browses_each_recording_deduped() {
    let h = Fake::default();
    let ids = recording_releases(&h, "isrc", "US-AAA-24-00002").unwrap();
    // REC_A's 150 plus REC_B's last 50, which REC_A already holds.
    assert_eq!(ids.len(), 150);
    let b = h.browses.borrow();
    assert_eq!(
        b.iter().map(|(r, _)| r.as_str()).collect::<Vec<_>>(),
        [REC_A, REC_A, REC_B]
    );
}

#[test]
fn recording_releases_is_not_found_for_unknown_ids() {
    let h = Fake::default();
    let nf = |r: R<Vec<String>>| matches!(r, Err(ProviderError::NotFound));
    assert!(nf(recording_releases(
        &h,
        "musicbrainz",
        "00000000-0000-4000-8000-000000000000"
    )));
    assert!(nf(recording_releases(&h, "musicbrainz", "not-a-uuid")));
    assert!(nf(recording_releases(&h, "isrc", "USZZZ2400001")));
    assert!(nf(recording_releases(&h, "tmdb", REC_A)));
}

/// Recorded `/recording` pools of real queries; the expected hit must rank first.
#[test]
fn recorded_queries_rank_the_expected_recording() {
    let dir = format!("{}/tests/fixtures/rank", env!("CARGO_MANIFEST_DIR"));
    let cases: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(format!("{dir}/cases.json")).unwrap())
            .unwrap();
    let (mut top1, mut mrr) = (0, 0.0);
    for c in &cases {
        let body: Value = serde_json::from_str(
            &std::fs::read_to_string(format!("{dir}/{}", c["file"].as_str().unwrap())).unwrap(),
        )
        .unwrap();
        let h = Fake {
            search: Some(body),
            ..Fake::default()
        };
        let query = c["query"].as_str().unwrap();
        let hits = search_recordings(&h, query, 1).unwrap();
        let has = |v: &str, f: &str| {
            let v = v.to_lowercase().replace('\u{2010}', "-");
            f.split('|').any(|p| v.contains(p))
        };
        let rank = hits.iter().position(|r| {
            let by = r["artists"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| a["name"].as_str().unwrap())
                .collect::<Vec<_>>()
                .join(" ");
            has(r["title"].as_str().unwrap(), c["title"].as_str().unwrap())
                && has(&by, c["artist"].as_str().unwrap())
        });
        println!(
            "{:<40} {}",
            query,
            rank.map_or("-".to_owned(), |r| (r + 1).to_string())
        );
        top1 += usize::from(rank == Some(0));
        mrr += rank.map_or(0.0, |r| 1.0 / (r + 1) as f64);
        assert_eq!(rank, Some(0), "{query}");
    }
    println!(
        "top1={top1}/{} mrr={:.3}",
        cases.len(),
        mrr / cases.len() as f64
    );
}

#[test]
fn listenbrainz_is_not_called_without_a_token() {
    assert!(crate::lb_request(crate::Method::Get, "/1/x", None).is_none());
}
