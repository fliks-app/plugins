//! Golden vectors recorded from the TypeScript plugin at v0.12.1 (`tests/vectors/gen/gen.ts`),
//! and the manifest template against the published 0.12.1 manifest.

use fk_plugin_download::db::{HistoryRow, IndexerRow, MIGRATIONS};
use fk_plugin_download::{client, grab, poller, routes, throttle, torznab, util};
use fliks_plugin_route::{Matcher, ParamValue};
use fliks_plugin_sdk::bindings::fliks::plugin::types::{
    Creator, ExternalId, Family, Rejection, ReleaseCoverage, ReleaseLanguage, ScoredRelease,
    SkipReason, Span, Target, Unit, UnitRef, Want, WantDecision,
};
use serde_json::{Map, Value, json};
use std::collections::HashSet;

fn golden() -> Value {
    serde_json::from_str(include_str!("vectors/golden.json")).unwrap()
}

fn cases<'a>(g: &'a Value, k: &str) -> &'a Vec<Value> {
    g[k].as_array().unwrap_or_else(|| panic!("no {k} vectors"))
}

#[test]
fn migrations_are_byte_identical() {
    let g = golden();
    let recorded = cases(&g, "migrations");
    assert_eq!(recorded.len(), 8);
    for (i, m) in recorded.iter().enumerate() {
        assert_eq!(MIGRATIONS[i].0, m["name"].as_str().unwrap());
        assert_eq!(
            MIGRATIONS[i].1,
            m["up"].as_str().unwrap(),
            "{} differs",
            MIGRATIONS[i].0
        );
    }
    let names: Vec<&str> = MIGRATIONS[8..12].iter().map(|m| m.0).collect();
    assert_eq!(
        names,
        [
            "0009_indexer_throttle",
            "0010_poller_state",
            "0011_download_history_import_lease",
            "0012_item_history"
        ]
    );
    assert_eq!(MIGRATIONS[12].0, "0013_indexer_caps_books");
}

#[test]
fn html_entities() {
    for c in cases(&golden(), "htmlEntities") {
        assert_eq!(
            util::decode_html_entities(c["input"].as_str().unwrap()),
            c["output"].as_str().unwrap(),
            "{c}"
        );
    }
}

#[test]
fn encode_uri_component() {
    for c in cases(&golden(), "encodeUriComponent") {
        assert_eq!(
            util::encode_uri_component(c["input"].as_str().unwrap()),
            c["output"].as_str().unwrap()
        );
    }
}

#[test]
fn torznab_query() {
    for c in cases(&golden(), "torznabQuery") {
        let i = &c["input"];
        let s = |k: &str| i[k].as_str();
        let n = |k: &str| i[k].as_u64().map(|v| v as u32);
        let q = torznab::Query {
            t: s("t").unwrap(),
            q: s("q"),
            season: n("season"),
            ep: n("ep"),
            cat: s("cat").unwrap(),
            api_key: s("apiKey").unwrap(),
            tvdb_id: n("tvdbId"),
            imdb_id: s("imdbId"),
            tmdb_id: n("tmdbId"),
            supported_params: s("supportedParams"),
            ..Default::default()
        };
        assert_eq!(
            torznab::build_query(&q),
            c["output"].as_str().unwrap(),
            "{c}"
        );
    }
    for c in cases(&golden(), "describeQuery") {
        assert_eq!(
            torznab::describe_query(c["input"].as_str().unwrap()),
            c["output"].as_str().unwrap()
        );
    }
}

fn indexer(id: i64, settings: &Value) -> IndexerRow {
    serde_json::from_value(json!({
        "id": id, "name": "test-indexer", "implementation": "torznab", "settings": settings,
        "enableRss": true, "enableSearch": true, "enableInteractiveSearch": true, "priority": 25,
        "enabled": true, "capsSearchFallback": false, "capsMovieSearch": false, "capsTvSearch": false,
        "capsMovieSearchParams": null, "capsTvSearchParams": null, "capsBookSearch": false,
        "capsBookSearchParams": null, "capsCategories": null, "capsProbedAt": null,
        "requestDelay": 2, "createdAt": "", "updatedAt": "",
    }))
    .unwrap()
}

#[test]
fn torznab_items() {
    for c in cases(&golden(), "torznabItems") {
        let ix = indexer(7, &c["settings"]);
        let got =
            serde_json::to_value(torznab::parse_items(c["xml"].as_str().unwrap(), &ix)).unwrap();
        assert_eq!(got, c["output"]);
    }
}

fn base64(s: &str) -> Vec<u8> {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut out, mut buf, mut bits) = (vec![], 0u32, 0);
    for c in s.bytes().filter(|c| *c != b'=') {
        buf = (buf << 6) | alphabet.iter().position(|a| *a == c).unwrap() as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    out
}

#[test]
fn torrent_hashes() {
    let g = golden();
    for c in cases(&g, "magnetHash") {
        assert_eq!(
            client::magnet_hash(c["input"].as_str().unwrap()).as_deref(),
            c["output"].as_str()
        );
    }
    for c in cases(&g, "infoHash") {
        assert_eq!(
            client::info_hash(&base64(c["input"].as_str().unwrap())).as_deref(),
            c["output"].as_str()
        );
    }
}

#[test]
fn torrent_names() {
    for c in cases(&golden(), "torrentName") {
        assert_eq!(
            poller::normalise_name(c["input"].as_str().unwrap()),
            c["output"].as_str().unwrap()
        );
    }
}

#[test]
fn stall_strikes() {
    for c in cases(&golden(), "stallStrikes") {
        let samples: Vec<(i64, i64)> = c["input"]["samples"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                (
                    s["downloadedBytes"].as_i64().unwrap(),
                    util::parse_date_ms(s["checkedAt"].as_str().unwrap()).unwrap(),
                )
            })
            .collect();
        let min = c["input"]["minBytesPerSecond"].as_f64().unwrap();
        assert_eq!(
            client::stalled_strikes(&samples, min),
            c["output"].as_i64().unwrap(),
            "{c}"
        );
    }
}

#[test]
fn qbit_base_url() {
    for c in cases(&golden(), "qbitBaseUrl") {
        let s = c["input"].as_object().unwrap().clone();
        assert_eq!(client::base_url(&s).as_deref(), c["output"].as_str(), "{c}");
    }
}

#[test]
fn progress_state() {
    for c in cases(&golden(), "progressState") {
        assert_eq!(
            client::progress_state(c["input"].as_str().unwrap()),
            c["output"].as_str().unwrap()
        );
    }
}

#[test]
fn coverage_columns() {
    for c in cases(&golden(), "coverageColumns") {
        let span = |v: &Value| {
            v.as_object().map(|o| Span {
                first: o["from"].as_f64().unwrap(),
                last: o["to"].as_f64().unwrap(),
            })
        };
        let cov = c["input"].as_object().map(|o| ReleaseCoverage {
            groups: span(&o["seasons"]),
            units: span(&o["episodes"]),
            complete: o["completeSeries"].as_bool().unwrap(),
        });
        let got = serde_json::to_value(grab::coverage_columns(cov.as_ref())).unwrap();
        assert_eq!(got, c["output"], "{c}");
    }
}

#[test]
fn secret_settings() {
    for c in cases(&golden(), "secretSettings") {
        let existing = c["input"]["existing"].as_object();
        let incoming = c["input"]["incoming"].as_object().unwrap();
        assert_eq!(
            Value::Object(util::merge_secrets(
                existing,
                incoming,
                &["apiKey"],
                util::base_origin
            )),
            c["merged"],
            "{c}"
        );
        assert_eq!(
            Value::Object(util::redact_secrets(existing, &["apiKey"])),
            c["redacted"],
            "{c}"
        );
    }
}

/// Every key but the ones the port changes equals the published 0.12.1 manifest, except the
/// renamed `coreRefs`, the per-kind `releasePicker`, the season/episode to group/item rename and
/// the additions checked below; strings may only be added.
#[test]
fn template_matches_the_published_manifest() {
    let renamed = include_str!("vectors/manifest-0.12.1.json")
        .replace("/:id/seasons/:seasonId/", "/:id/groups/:groupId/")
        .replace("/:id/episodes/:episodeId/", "/:id/items/:itemId/")
        .replace("media.season.actions", "media.group.actions")
        .replace("fliks-download.season.", "fliks-download.group.")
        .replace("download.season.", "download.group.")
        .replace("\"season.", "\"group.");
    let mut old: Value = serde_json::from_str(&renamed).unwrap();
    let mut new: Value = serde_json::from_str(include_str!("../plugin.template.json")).unwrap();
    // The grab buttons are core-owned since the provider contract: only settings and nav remain.
    let buttons = |c: &Value| {
        ["media.actions", "media.group.actions", "media.item.actions"]
            .contains(&c["slot"].as_str().unwrap_or_default())
    };
    let dropped = |v: &mut Value| {
        let all = v["ui"]["contributions"].as_array_mut().unwrap();
        all.extract_if(.., |c| buttons(c)).count()
    };
    assert_eq!(dropped(&mut new), 0);
    assert_eq!(dropped(&mut old), 3);
    assert_eq!(
        (
            &new["pluginApi"],
            &new["fliks"],
            &new["runtime"],
            &new["network"]
        ),
        (
            &json!(3),
            &json!(">=7.10.0 <8.0.0"),
            &json!("wasm"),
            &json!({ "internal": true })
        )
    );
    let secrets = new["database"]
        .as_object_mut()
        .unwrap()
        .remove("secrets")
        .unwrap();
    assert_eq!(
        secrets,
        json!([
            { "table": "indexers", "column": "settings", "jsonPath": "apiKey" },
            { "table": "indexer_sources", "column": "settings", "jsonPath": "apiKey" },
            { "table": "download_clients", "column": "settings", "jsonPath": "password" }
        ])
    );
    let core_refs = new["database"]
        .as_object_mut()
        .unwrap()
        .remove("coreRefs")
        .unwrap();
    assert_eq!(core_refs, json!(["item_groups", "items", "media", "users"]));
    old["database"].as_object_mut().unwrap().remove("coreRefs");
    // A new scope would hold the boot auto-update for an admin.
    assert_eq!(
        new["scopes"],
        json!([
            "media:read",
            "acquisition:candidates",
            "releases:score",
            "ingest:write",
            "events:emit",
            "config:rw"
        ])
    );
    let picker = new["ui"].as_object_mut().unwrap().remove("releasePicker");
    let item = json!({
        "search": "/:id/items/:itemId/releases",
        "grab": "/:id/items/:itemId/grab"
    });
    let work = json!({ "search": "/:id/releases", "grab": "/:id/grab" });
    assert_eq!(
        picker,
        Some(json!({
            "movie": { "work": work },
            "series": {
                "group": {
                    "search": "/:id/groups/:groupId/releases",
                    "grab": "/:id/groups/:groupId/grab"
                },
                "item": item
            },
            "book": { "work": work },
            "comic": { "work": work, "item": item },
            "album": { "work": work, "item": item }
        }))
    );
    old["ui"].as_object_mut().unwrap().remove("releasePicker");
    // The queue and history UI moved to the core: its routes, nav entries, pages and permission go,
    // and the plugin states its four actions.
    let actions: Vec<Value> = new["routes"]
        .as_array_mut()
        .unwrap()
        .extract_if(.., |r| {
            r["path"].as_str().is_some_and(|p| p.starts_with("/queue/"))
        })
        .collect();
    assert_eq!(actions.len(), 6);
    let queue_ui = |p: &str| p.starts_with("/queue") || p.starts_with("/history");
    old["routes"]
        .as_array_mut()
        .unwrap()
        .retain(|r| !queue_ui(r["path"].as_str().unwrap()));
    old["ui"]["contributions"]
        .as_array_mut()
        .unwrap()
        .retain(|c| {
            ![
                "fliks-download.nav.queue",
                "fliks-download.settings.history",
            ]
            .contains(&c["id"].as_str().unwrap())
        });
    old["ui"]["configPages"]
        .as_array_mut()
        .unwrap()
        .retain(|p| !["queue", "history"].contains(&p["id"].as_str().unwrap()));
    old["permissions"]
        .as_array_mut()
        .unwrap()
        .retain(|p| p != "queue");
    new.as_object_mut().unwrap().remove("acquisition");
    // Removed since: the core runs the automatic search, so no SearchMissing job and no immediate-search toggle.
    old["jobs"]
        .as_array_mut()
        .unwrap()
        .retain(|j| j["name"] != "SearchMissing");
    // Changed since: finished downloads are looked for every 10 s, and followed during an import.
    new["jobs"]
        .as_array_mut()
        .unwrap()
        .retain(|j| j["name"] != "FollowTransfers");
    for m in [&mut old, &mut new] {
        for j in m["jobs"].as_array_mut().unwrap() {
            if j["name"] == "ImportCompleted" {
                j.as_object_mut().unwrap().remove("cron");
            }
        }
    }
    // Added since: the alert of a service that is down.
    for page in new["ui"]["configPages"].as_array_mut().unwrap() {
        if let Some(fields) = page.get_mut("fields").and_then(Value::as_array_mut) {
            fields.retain(|f| f["key"] != "alert_when_down");
        }
    }
    for page in old["ui"]["configPages"].as_array_mut().unwrap() {
        if let Some(fields) = page.get_mut("fields").and_then(Value::as_array_mut) {
            // The stall restart settings went with the dead `search:<media>` call.
            fields.retain(|f| {
                ![
                    "requestsAutoGrabOnApproval",
                    "stall_auto_restart",
                    "stall_include_manual_grabs",
                ]
                .contains(&f["key"].as_str().unwrap())
            });
        }
    }
    let (old_i18n, new_i18n) = (old["i18n"].clone(), new["i18n"].clone());
    // Renamed since to "Torrent manager": `name`, `description` and `download.description` differ.
    for k in [
        "name",
        "description",
        "pluginApi",
        "fliks",
        "runtime",
        "memoryMb",
        "scopes",
        "network",
        "version",
        "files",
        "i18n",
    ] {
        old.as_object_mut().unwrap().remove(k);
        new.as_object_mut().unwrap().remove(k);
    }
    assert_eq!(new, old);
    for (lang, strings) in old_i18n.as_object().unwrap() {
        for (k, v) in strings.as_object().unwrap() {
            let removed = k.starts_with("download.config.general.immediate_search")
                || k.starts_with("download.config.queue.")
                || k.starts_with("download.config.history.")
                || k.starts_with("download.status.")
                || k.starts_with("download.config.stall.auto_restart")
                || k.starts_with("download.config.stall.include_manual_grabs")
                || k == "download.jobs.search_missing"
                || k == "download.indexers.test.unexpected_response"
                || k == "download.description";
            if removed || k.starts_with("download.media.") || k.starts_with("download.group.") {
                continue;
            }
            assert_eq!(&new_i18n[lang][k], v, "{lang} {k}");
        }
    }
}

/// The host's own manifest validation, so a shape it refuses fails here and not at install.
#[test]
fn template_passes_the_host_validation() {
    let t: Value = serde_json::from_str(include_str!("../plugin.template.json")).unwrap();
    fliks_plugin_manifest::manifest::validate_shape(&t).unwrap();
}

#[test]
fn only_a_book_want_carries_a_language_to_the_host() {
    assert_eq!(grab::host_language(Some(Family::Image), Some("fr")), None);
    assert_eq!(grab::host_language(Some(Family::Video), Some("fr")), None);
    assert_eq!(
        grab::host_language(Some(Family::Text), Some("fr")),
        Some("fr")
    );
    assert_eq!(
        grab::host_language(Some(Family::Audio), Some("fr")),
        Some("fr")
    );
    assert_eq!(grab::host_language(None, Some("fr")), Some("fr"));
}

#[test]
fn routes_equal_the_manifest_both_ways() {
    let t: Value = serde_json::from_str(include_str!("../plugin.template.json")).unwrap();
    let manifest: Vec<(String, String)> = t["routes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["method"].as_str().unwrap().to_owned(),
                r["path"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let table: Vec<(String, String)> = routes::table()
        .into_iter()
        .map(|(m, p, _)| (m.to_owned(), p.to_owned()))
        .collect();
    assert_eq!(table.len(), 37);
    assert_eq!(table, manifest);
}

#[test]
fn every_job_has_a_handler() {
    let t: Value = serde_json::from_str(include_str!("../plugin.template.json")).unwrap();
    let jobs: Vec<&str> = t["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| j["name"].as_str().unwrap())
        .collect();
    assert_eq!(jobs.len(), 5);
    for j in jobs {
        assert!(
            fk_plugin_download::job_handler(j).is_some(),
            "{j} has no handler"
        );
    }
    assert!(fk_plugin_download::job_handler("Nope").is_none());
}

fn target(want: Option<WantDecision>) -> Target {
    Target {
        media_id: 1,
        kind: "movie".into(),
        family: Family::Video,
        language: None,
        title: String::new(),
        original_title: None,
        alternative_titles: vec![],
        creators: vec![],
        year: None,
        runtime_minutes: None,
        external_ids: vec![],
        edition_ids: vec![],
        library_id: 1,
        want: want.map(|decision| Want {
            decision,
            family: Family::Video,
            language: None,
            allowed_quality_ids: vec![],
            allowed_language_ids: vec![],
            min_resolution: 0,
            resolution_upgrade_only: false,
        }),
        expected_titles: vec![],
        search_title: String::new(),
        scope: vec![],
        search_units: vec![],
    }
}

fn unit(group: Option<u32>, number: Option<f64>) -> Unit {
    Unit {
        ref_: UnitRef {
            group,
            number,
            end_number: None,
            label: None,
            absolute: None,
        },
        group_id: group.map(|_| 20),
        item_id: number.map(|_| 50),
        title: None,
        air_date: None,
        unit_count: None,
        isrc: None,
        duration_ms: None,
    }
}

fn ranked(id: u64, rejections: u64) -> grab::Ranked {
    let raw = release(&json!({ "title": id.to_string() }));
    let scored = ScoredRelease {
        id: id.to_string(),
        quality_id: 0,
        quality_name: String::new(),
        rank: 0,
        allowed: true,
        custom_format_score: 0,
        blocklisted: false,
        languages: vec![],
        language_allowed: true,
        whole_group: false,
        coverage: None,
        size_deviation: None,
        video_codec: None,
        rejections: (0..rejections)
            .map(|_| Rejection {
                code: "x".into(),
                params: vec![],
            })
            .collect(),
        label: "best".into(),
        lost_on: None,
    };
    grab::Ranked { raw, scored }
}

#[test]
fn pick_release() {
    for c in cases(&golden(), "pickRelease") {
        let want = match c["input"]["want"]["decision"].as_str() {
            None => None,
            Some("missing") => Some(WantDecision::Missing),
            Some("upgrade") => Some(WantDecision::Upgrade),
            Some("skip") => Some(WantDecision::Skip),
            Some(d) => panic!("{d}"),
        };
        let sorted: Vec<_> = c["input"]["sorted"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| ranked(r["id"].as_u64().unwrap(), r["rejections"].as_u64().unwrap()))
            .collect();
        let got: Vec<u64> = grab::pick(&sorted, &target(want))
            .into_iter()
            .map(|i| sorted[i].scored.id.parse().unwrap())
            .collect();
        let expected: Vec<u64> = c["output"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap())
            .collect();
        assert_eq!(got, expected, "{c}");
    }
}

/// The releases the core's sweep keeps from an answer: the first three with no rejection, `allowed`
/// not false and not `blocklisted`.
fn core_keeps(answer: &[grab::Ranked]) -> Vec<String> {
    answer
        .iter()
        .map(|r| grab::to_wire(r, ""))
        .filter(|r| {
            r["rejections"].as_array().is_none_or(Vec::is_empty)
                && r["allowed"] != false
                && r["blocklisted"] != true
        })
        .take(3)
        .map(|r| r["id"].as_str().unwrap().to_owned())
        .collect()
}

fn picked(sorted: &[grab::Ranked], t: &Target) -> Vec<String> {
    let ids = grab::pick(sorted, t).into_iter();
    ids.map(|i| sorted[i].scored.id.clone()).collect()
}

#[test]
fn the_full_answer_leaves_the_core_the_releases_pick_takes() {
    let mut season = target(Some(WantDecision::Missing));
    season.kind = "series".into();
    season.scope = vec![unit(Some(1), None)];
    let mut book = target(Some(WantDecision::Missing));
    book.kind = "book".into();
    book.family = Family::Text;
    for c in cases(&golden(), "pickRelease") {
        let want = c["input"]["want"]["decision"].as_str().map(|d| match d {
            "missing" => WantDecision::Missing,
            "upgrade" => WantDecision::Upgrade,
            _ => WantDecision::Skip,
        });
        let sorted: Vec<_> = c["input"]["sorted"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| ranked(r["id"].as_u64().unwrap(), r["rejections"].as_u64().unwrap()))
            .collect();
        for t in [target(want), season.clone(), book.clone()] {
            let answer = grab::auto_answer(sorted.clone(), &t);
            assert_eq!(core_keeps(&answer), picked(&sorted, &t), "{} {c}", t.kind);
        }
    }

    // Single episodes and packs of the season, some rejected by the core's scoring.
    let mut sorted: Vec<_> = (1..=8)
        .map(|id| ranked(id, u64::from(id % 3 == 0)))
        .collect();
    for i in [2, 4, 6, 7] {
        sorted[i].scored.whole_group = true;
    }
    let answer = grab::auto_answer(sorted.clone(), &season);
    assert_eq!(answer.len(), 8);
    assert_eq!(core_keeps(&answer), picked(&sorted, &season));
    assert_eq!(core_keeps(&answer), ["5", "7", "8"]);
    assert_eq!(answer[0].scored.rejections[0].code, "NOT_FULL_SEASON");
    assert_eq!(
        answer[5].scored.rejections.len(),
        2,
        "the core's code, then the plugin's"
    );

    // Formats of the other family, and of the wanted one that the ingest refuses.
    let titles = [
        "Book.m4b",
        "Book.djvu",
        "Book.epub",
        "Book.pdf",
        "Book.mp3",
        "Book.mobi",
    ];
    let sorted: Vec<_> = titles
        .iter()
        .enumerate()
        .map(|(i, title)| {
            let mut r = ranked(i as u64, 0);
            r.raw.title = (*title).into();
            r
        })
        .collect();
    let answer = grab::auto_answer(sorted.clone(), &book);
    assert_eq!(core_keeps(&answer), picked(&sorted, &book));
    assert_eq!(core_keeps(&answer), ["2", "3", "5"]);
    let codes: Vec<_> = answer
        .iter()
        .map(|r| r.scored.rejections.first().map(|r| r.code.as_str()))
        .collect();
    assert_eq!(
        codes[..2],
        [Some("FORMAT_FAMILY_MISMATCH"), Some("FORMAT_NOT_SUPPORTED")]
    );
}

#[test]
fn movies_series_and_books_of_a_served_family_are_acquired() {
    use grab::{Media, family_of, family_str};
    assert_eq!(Media::of("movie", Family::Video), Some(Media::Movie));
    assert_eq!(Media::of("series", Family::Video), Some(Media::Series));
    assert_eq!(Media::of("book", Family::Text), Some(Media::Ebook));
    assert_eq!(Media::of("book", Family::Audio), Some(Media::Audiobook));
    assert_eq!(Media::of("album", Family::Audio), Some(Media::Album));
    for (kind, family) in [
        ("book", Family::Video),
        ("book", Family::Image),
        ("comic", Family::Text),
        ("album", Family::Text),
        ("", Family::Video),
    ] {
        assert_eq!(Media::of(kind, family), None, "{kind}");
    }
    for f in [Family::Video, Family::Audio, Family::Text, Family::Image] {
        assert_eq!(family_of(family_str(f)), Some(f));
    }
}

#[test]
fn a_target_is_the_work_a_season_or_an_episode() {
    use grab::Piece;
    let mut t = target(None);
    assert_eq!(grab::piece(&t), Piece::Work);
    t.scope = vec![unit(Some(2), None)];
    assert_eq!(grab::piece(&t), Piece::Season(2));
    t.scope = vec![unit(Some(2), Some(5.0))];
    assert_eq!(grab::piece(&t), Piece::Episode(2, 5));
    assert_eq!(grab::numbers(&t), (Some(2), Some(5)));
}

#[test]
fn torznab_ids_come_from_the_external_ids() {
    let id = |provider: &str, value: &str| ExternalId {
        provider: provider.into(),
        value: value.into(),
    };
    let list = [
        id("isbn", "9780000000002"),
        id("imdb", "tt0000001"),
        id("tmdb", "603"),
        id("tvdb", "bad"),
    ];
    let ids = torznab::Ids::of(&list);
    assert_eq!(
        (ids.imdb, ids.tmdb, ids.tvdb),
        (Some("tt0000001"), Some(603), None)
    );
    let none = torznab::Ids::of(&[]);
    assert_eq!((none.imdb, none.tmdb, none.tvdb), (None, None, None));
}

fn history_row(item: Option<i64>, season: Option<i64>) -> HistoryRow {
    serde_json::from_value(json!({
        "id": 1, "sourceTitle": "t", "quality": "q", "language": null, "torrentHash": null,
        "size": null, "infoUrl": null, "status": "grabbed", "statusMessage": null,
        "grabSource": "auto", "mediaId": 1, "itemId": item, "seasonId": season,
        "indexerId": null, "downloadClientId": null, "createdAt": "", "updatedAt": "",
        "coverSeasonFrom": null, "coverSeasonTo": null, "coverEpisodeFrom": null,
        "coverEpisodeTo": null, "coverCompleteSeries": null
    }))
    .unwrap()
}

#[test]
fn the_wire_episode_id_is_the_item_only_when_grouped() {
    assert_eq!(history_row(Some(7), Some(3)).episode_id(), Some(7));
    assert_eq!(history_row(Some(7), None).episode_id(), None);
    assert_eq!(history_row(None, Some(3)).episode_id(), None);
}

#[test]
fn season_target_picks_packs_only() {
    let mut t = target(Some(WantDecision::Missing));
    t.kind = "series".into();
    t.scope = vec![unit(Some(1), None)];
    let mut sorted: Vec<_> = (1..=3).map(|id| ranked(id, 0)).collect();
    sorted[1].scored.whole_group = true;
    assert_eq!(grab::pick(&sorted, &t), vec![1]);
}

fn release(v: &Value) -> torznab::Release {
    let mut r = json!({
        "title": "T", "downloadUrl": "https://t/x", "indexerId": 1, "indexerName": "ix", "size": 10,
        "seeders": 2, "leechers": 1, "publishDate": "2024-01-01T00:00:00.000Z", "freeleech": false,
        "downloadVolumeFactor": 1,
    });
    r.as_object_mut()
        .unwrap()
        .extend(v.as_object().unwrap().clone());
    torznab::Release {
        title: r["title"].as_str().unwrap().into(),
        download_url: r["downloadUrl"].as_str().unwrap().into(),
        info_url: None,
        indexer_id: r["indexerId"].as_i64().unwrap(),
        indexer_name: r["indexerName"].as_str().unwrap().into(),
        size: r["size"].as_i64().unwrap(),
        seeders: r["seeders"].as_i64().unwrap(),
        leechers: r["leechers"].as_i64().unwrap(),
        publish_date: r["publishDate"].as_str().map(str::to_owned),
        freeleech: r["freeleech"].as_bool().unwrap(),
        download_volume_factor: r["downloadVolumeFactor"].as_f64().unwrap(),
    }
}

#[test]
fn score_request() {
    for c in cases(&golden(), "scoreRequest") {
        let input = &c["input"];
        let releases: Vec<_> = input["releases"]
            .as_array()
            .unwrap()
            .iter()
            .map(release)
            .collect();
        let indexers: Vec<_> = input["settings"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(id, s)| indexer(id.parse().unwrap(), s))
            .collect();
        let blocked: HashSet<String> = releases
            .iter()
            .filter(|r| {
                input["blocked"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|b| b.as_str().unwrap().eq_ignore_ascii_case(&r.title))
            })
            .map(|r| r.title.clone())
            .collect();
        let got = grab::score_request(&releases, &indexers, &blocked);
        let expected = c["output"].as_array().unwrap();
        assert_eq!(got.len(), expected.len());
        for (g, e) in got.iter().zip(expected) {
            assert_eq!(
                (g.id.as_str(), g.title.as_str(), g.source_ref.as_str()),
                (
                    e["id"].as_str().unwrap(),
                    e["title"].as_str().unwrap(),
                    e["sourceRef"].as_str().unwrap()
                )
            );
            assert_eq!(
                (g.size, g.seeders, g.leechers, g.blocked),
                (
                    e["size"].as_u64().unwrap(),
                    e["seeders"].as_u64().unwrap() as u32,
                    e["leechers"].as_u64().unwrap() as u32,
                    e["blocked"].as_bool().unwrap()
                ),
                "{e}"
            );
            assert_eq!(g.publish_date, e["publishDate"].as_str().unwrap());
            assert_eq!(g.freeleech, e["freeleech"].as_bool());
            assert_eq!(g.download_volume_factor, e["downloadVolumeFactor"].as_f64());
            assert_eq!(
                g.min_seeders.map(f64::from),
                e["minSeeders"].as_f64().map(f64::ceil),
                "{e}"
            );
            assert_eq!(
                g.unknown_language_iso_code.as_deref(),
                e["unknownLanguageIsoCode"].as_str(),
                "{e}"
            );
        }
    }
}

#[test]
fn retry_after() {
    let now = util::parse_date_ms("2023-11-14T22:13:20Z").unwrap();
    let different: Vec<String> = cases(&golden(), "retryAfter")
        .iter()
        .filter(|c| {
            throttle::parse_retry_after(c["input"].as_str().unwrap(), now)
                != c["output"].as_i64().unwrap()
        })
        .map(|c| c.to_string())
        .collect();
    assert!(different.is_empty(), "{}", different.join("\n"));
}

/// The host's own matcher, tried in table order with the method upper-cased, as `Router::handle`.
fn resolve(method: &str, path: &str) -> Option<Map<String, Value>> {
    let method = method.to_ascii_uppercase();
    routes::table()
        .into_iter()
        .filter(|(m, _, _)| *m == method)
        .find_map(|(_, p, _)| Matcher::new(p).unwrap().matches(path))
        .map(|params| {
            params
                .into_iter()
                .map(|(k, v)| match v {
                    ParamValue::One(s) => (k, json!(s)),
                    ParamValue::Many(p) => (k, json!(p)),
                })
                .collect()
        })
}

#[test]
fn route_match() {
    // The queue and history routes moved to the core: their frozen matches no longer apply.
    let moved = |c: &Value| {
        let p = c["path"].as_str().unwrap();
        (p.starts_with("/queue") || p.starts_with("/history")) && !c["output"].is_null()
    };
    let different: Vec<String> = cases(&golden(), "routeMatch")
        .iter()
        .filter(|c| !moved(c))
        .filter_map(|c| {
            let got = resolve(c["method"].as_str().unwrap(), c["path"].as_str().unwrap())
                .map_or(Value::Null, Value::Object);
            (got != c["output"]).then(|| format!("{c} -> {got}"))
        })
        .collect();
    // DL7: the host's matcher ignores case and a trailing `/`, and a capture is never empty.
    assert_eq!(different.len(), 3, "{}", different.join("\n"));
    for path in ["/1/Releases", "/1/releases", "//releases"] {
        assert!(different.iter().any(|d| d.contains(path)), "{path}");
    }
}

#[test]
fn wire_lists_every_release_language() {
    let mut r = ranked(1, 0);
    r.scored.languages = vec![
        ReleaseLanguage {
            id: 5,
            name: "Italian".into(),
        },
        ReleaseLanguage {
            id: 2,
            name: "French".into(),
        },
    ];
    assert_eq!(
        grab::to_wire(&r, "rel-x")["languages"],
        json!([{"id": 5, "name": "Italian"}, {"id": 2, "name": "French"}])
    );
}

fn issue(label: Option<&str>, number: f64) -> Target {
    let mut t = target(Some(WantDecision::Missing));
    t.kind = "comic".into();
    t.family = Family::Image;
    t.search_title = "Star Gardens".into();
    let mut u = unit(None, Some(number));
    u.ref_.label = label.map(str::to_owned);
    t.scope = vec![u];
    t
}

#[test]
fn a_comic_issue_is_searched_padded_then_bare() {
    let q = |t: &Target, c| grab::issue_queries(t, c);
    assert_eq!(
        q(&issue(Some("3"), 3.0), None),
        ["Star Gardens 003", "Star Gardens 3"]
    );
    assert_eq!(
        q(&issue(Some("1.5"), 1.5), None),
        ["Star Gardens 001.5", "Star Gardens 1.5"]
    );
    assert_eq!(
        q(&issue(Some("annual 2"), 2.0), None),
        ["Star Gardens annual 002", "Star Gardens annual 2"]
    );
    assert_eq!(q(&issue(Some("-1"), -1.0), None), ["Star Gardens -1"]);
    assert_eq!(q(&issue(Some("120"), 120.0), None), ["Star Gardens 120"]);
    assert_eq!(q(&issue(None, 7.0), None)[0], "Star Gardens 007");
    assert_eq!(q(&issue(Some("3"), 3.0), Some(" my words ")), ["my words"]);
    let mut volume = issue(None, 0.0);
    volume.scope.clear();
    assert_eq!(q(&volume, None), ["Star Gardens"]);
}

#[test]
fn a_comic_is_acquired_as_a_comic_in_its_own_category() {
    assert_eq!(
        grab::Media::of("comic", Family::Image).map(grab::Media::as_str),
        Some("comic")
    );
    assert!(grab::Media::of("comic", Family::Text).is_none());
}

fn track(disc: u32, number: f64) -> Target {
    let mut t = target(Some(WantDecision::Missing));
    t.kind = "album".into();
    t.family = Family::Audio;
    t.search_title = "Night Drive".into();
    t.creators = vec![Creator {
        name: " The Fixtures ".into(),
        role: "artist".into(),
    }];
    t.scope = vec![unit(Some(disc), Some(number))];
    t
}

#[test]
fn an_album_is_searched_by_artist_and_title_then_title_alone() {
    let q = |t: &Target, c| grab::album_queries(t, c);
    assert_eq!(
        q(&track(1, 3.0), None),
        ["The Fixtures Night Drive", "Night Drive"]
    );
    assert_eq!(q(&track(1, 3.0), Some(" my words ")), ["my words"]);
    let mut various = track(1, 3.0);
    various.creators[0].name = "Various Artists".into();
    assert_eq!(q(&various, None), ["Night Drive"]);
}

#[test]
fn a_track_is_searched_by_its_own_title() {
    let mut t = track(1, 3.0);
    t.scope[0].title = Some(" Red Lights ".into());
    assert_eq!(
        grab::album_queries(&t, None),
        ["The Fixtures Red Lights", "Red Lights"]
    );
}

#[test]
fn a_track_want_is_the_album_work_not_an_episode() {
    use grab::Piece;
    let mut t = track(2, 5.0);
    assert_eq!(grab::piece(&t), Piece::Work);
    t.scope = vec![unit(Some(0), Some(1.0))];
    assert_eq!(grab::piece(&t), Piece::Work);
}

#[test]
fn an_album_pick_keeps_the_allowed_and_unrejected() {
    let mut denied = ranked(1, 0);
    denied.scored.allowed = false;
    let sorted = [denied, ranked(2, 1), ranked(3, 0)];
    assert_eq!(grab::pick(&sorted, &track(1, 1.0)), [2]);
    assert!(poller::MUSIC_EXTS.contains(&".wav"));
}

#[test]
fn a_comic_pick_keeps_the_allowed_and_unrejected() {
    let mut denied = ranked(1, 0);
    denied.scored.allowed = false;
    let sorted = [denied, ranked(2, 1), ranked(3, 0)];
    assert_eq!(grab::pick(&sorted, &issue(Some("3"), 3.0)), [2]);
}

#[test]
fn a_comic_match_is_the_issue_with_the_same_decimal_number_and_label() {
    let m = |label: &str, number: f64| UnitRef {
        group: None,
        number: Some(number),
        end_number: None,
        label: Some(label.into()),
        absolute: None,
    };
    let t = issue(Some("1.5"), 1.5);
    assert!(grab::same_issue(&t, &m("1.5", 1.5)));
    assert!(!grab::same_issue(&t, &m("1", 1.0)), "1.5 is not issue 1");
    let annual = issue(Some("annual 2"), 2.0);
    assert!(grab::same_issue(&annual, &m("Annual 2", 2.0)));
    assert!(
        !grab::same_issue(&annual, &m("2", 2.0)),
        "an annual is not issue 2"
    );
    assert!(poller::COMIC_EXTS.contains(&".pdf"));
}

#[test]
fn an_rss_run_asks_each_unit_once_and_nothing_the_host_skips() {
    let m = |media: u32, unit: Option<UnitRef>, skip: Option<SkipReason>| grab::Match {
        skip,
        media_id: media,
        season_number: unit.as_ref().and_then(|u| u.group),
        episode_number: unit.as_ref().and_then(|u| u.number).map(|n| n as u32),
        unit,
        coverage: None,
    };
    let ep = |item: f64| Some(unit(Some(1), Some(item)).ref_);
    let mut asks = grab::Asks::default();
    asks.add("Show S01E01", &m(1, ep(1.0), None));
    asks.add("Show S01E01 again", &m(1, ep(1.0), None));
    asks.add("Show S01E02", &m(1, ep(2.0), None));
    asks.add("Other S01E01", &m(2, ep(1.0), None));
    asks.add("Skipped S01E01", &m(3, ep(1.0), Some(SkipReason::OnDisk)));
    let got: Vec<(u32, Option<f64>)> = asks
        .list()
        .iter()
        .map(|a| (a.media_id, a.unit.as_ref().and_then(|u| u.number)))
        .collect();
    assert_eq!(got, [(1, Some(1.0)), (1, Some(2.0)), (2, Some(1.0))]);

    let mut books = grab::Asks::default();
    books.add("Dune (EPUB)", &m(4, None, None));
    books.add("Dune [M4B]", &m(4, None, None));
    books.add("Dune", &m(4, None, None));
    let families: Vec<Option<Family>> = books.list().iter().map(|a| a.family).collect();
    assert_eq!(families, [Some(Family::Text), Some(Family::Audio), None]);
}

#[test]
fn a_refused_ask_page_is_retried_one_by_one() {
    use fk_plugin_download::error::Error;
    let mut asks = grab::Asks::default();
    for media in 1..=3 {
        let m = grab::Match {
            skip: None,
            media_id: media,
            season_number: None,
            episode_number: None,
            unit: None,
            coverage: None,
        };
        asks.add("Title", &m);
    }
    let mut calls: Vec<Vec<u32>> = vec![];
    let r = asks.send_with(
        |c| {
            let ids: Vec<u32> = c.iter().map(|a| a.media_id).collect();
            calls.push(ids.clone());
            if ids.contains(&2) {
                return Err(Error::Host {
                    code: "ERR_VALIDATION".into(),
                    message: "bad unit".into(),
                });
            }
            Ok(())
        },
        || false,
    );
    assert!(r.is_ok());
    assert_eq!(calls, [vec![1, 2, 3], vec![1], vec![2], vec![3]]);
    assert!(
        grab::Asks::default()
            .send_with(|_| panic!("empty call"), || false)
            .is_ok()
    );
}

fn special(units: &[(Option<u32>, Option<f64>, Option<&str>)], title: Option<&str>) -> Target {
    let mut t = target(Some(WantDecision::Missing));
    t.kind = "series".into();
    t.search_title = "Star Gardens".into();
    let mut u = unit(Some(0), Some(3.0));
    u.title = title.map(str::to_owned);
    t.scope = vec![u];
    t.search_units = units
        .iter()
        .map(|(group, number, label)| UnitRef {
            group: *group,
            number: *number,
            end_number: None,
            label: label.map(str::to_owned),
            absolute: None,
        })
        .collect();
    t
}

fn texts(t: &Target, custom: Option<&str>) -> Vec<(grab::Piece, String)> {
    grab::asks(t, custom)
}

#[test]
fn a_special_is_searched_by_every_unit_the_core_sends() {
    use grab::Piece::Episode;
    let t = special(
        &[
            (Some(0), Some(3.0), None),
            (Some(0), Some(3.0), Some("Holiday Moors")),
            (Some(5), Some(9.0), None),
            (Some(0), Some(3.0), Some("Christmas")),
            (Some(0), Some(3.0), Some("S05 Special")),
        ],
        Some("Vacances"),
    );
    assert_eq!(
        texts(&t, None),
        [
            (Episode(0, 3), "Star Gardens Vacances".into()),
            (Episode(0, 3), "Star Gardens Holiday Moors".into()),
            (Episode(5, 9), "Star Gardens".into()),
            (Episode(0, 3), "Star Gardens Christmas".into()),
            (Episode(0, 3), "Star Gardens S05 Special".into()),
        ]
    );
}

#[test]
fn a_special_drops_a_repeated_query_ignoring_case() {
    let t = special(
        &[
            (Some(0), Some(3.0), Some("holiday moors")),
            (Some(0), Some(3.0), None),
        ],
        Some("Holiday Moors"),
    );
    assert_eq!(texts(&t, None).len(), 1);
}

#[test]
fn a_special_without_a_title_keeps_its_labels_and_scene_number() {
    let t = special(&[(Some(0), Some(3.0), None)], None);
    assert!(texts(&t, None).is_empty());
    let t = special(
        &[(Some(0), Some(3.0), None), (Some(2), Some(1.0), None)],
        None,
    );
    assert_eq!(texts(&t, None).len(), 1);
    let t = special(&[(Some(0), Some(3.0), Some("Christmas"))], None);
    assert_eq!(texts(&t, None).len(), 1);
}

#[test]
fn a_custom_query_stands_alone_for_a_special() {
    let t = special(
        &[
            (Some(0), Some(3.0), Some("Christmas")),
            (Some(0), Some(3.0), None),
        ],
        Some("Vacances"),
    );
    assert_eq!(
        texts(&t, Some(" my words ")),
        [
            (grab::Piece::Episode(0, 3), "my words".into()),
            (grab::Piece::Episode(0, 3), "my words".into())
        ]
    );
}

#[test]
fn a_normal_episode_is_asked_with_the_series_title() {
    let mut t = special(&[(Some(2), Some(4.0), None)], Some("Ignored"));
    t.scope = vec![unit(Some(2), Some(4.0))];
    assert_eq!(
        texts(&t, None),
        [(grab::Piece::Episode(2, 4), "Star Gardens".into())]
    );
}

fn show_with_absolutes(units: &[(f64, Option<f64>)]) -> Target {
    let mut t = special(&[], None);
    t.scope = vec![unit(Some(1), Some(1.0))];
    t.search_title = "Show".into();
    t.search_units = units
        .iter()
        .map(|(number, absolute)| UnitRef {
            group: Some(1),
            number: Some(*number),
            end_number: None,
            label: None,
            absolute: *absolute,
        })
        .collect();
    t
}

#[test]
fn an_absolute_number_adds_a_text_ask_for_the_same_episode() {
    use grab::Piece::{Absolute, Episode};
    let t = show_with_absolutes(&[(1.0, Some(49.0))]);
    assert_eq!(
        texts(&t, None),
        [
            (Episode(1, 1), "Show".into()),
            (Absolute(1, 1), "Show 49".into())
        ]
    );
    let t = show_with_absolutes(&[(1.0, Some(5.0)), (2.0, Some(123.0))]);
    assert_eq!(texts(&t, None)[2].1, "Show 05");
    assert_eq!(texts(&t, None)[3].1, "Show 123");
}

#[test]
fn a_unit_without_an_absolute_adds_no_text_ask() {
    let t = show_with_absolutes(&[(1.0, None)]);
    assert_eq!(texts(&t, None).len(), 1);
}

#[test]
fn a_repeated_absolute_is_asked_once() {
    let t = show_with_absolutes(&[(1.0, Some(49.0)), (1.0, Some(49.0))]);
    let asks = texts(&t, None);
    assert_eq!(
        asks.iter()
            .filter(|(p, _)| matches!(p, grab::Piece::Absolute(..)))
            .count(),
        1
    );
}
