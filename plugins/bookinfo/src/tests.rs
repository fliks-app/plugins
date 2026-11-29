use crate::api::{self, Http, Reply};
use crate::parse::{SERIES_NS, WORK_NS};
use fliks_plugin_sdk::ExternalId;
use fliks_plugin_sdk_provider::ProviderError;
use serde_json::{Value, json};
use std::cell::RefCell;

fn fx(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

/// Answers each path from a table and records the paths asked.
struct Fake(Vec<(&'static str, u16, String)>, RefCell<Vec<String>>);

impl Http for Fake {
    fn get(&self, path: &str) -> Result<Reply, String> {
        self.1.borrow_mut().push(path.to_owned());
        let (_, status, body) = self.0.iter().find(|(p, ..)| *p == path).ok_or("no route")?;
        Ok(Reply {
            status: *status,
            retry_after: Some(3),
            body: body.clone(),
        })
    }
}

fn fake(routes: &[(&'static str, u16, &str)]) -> Fake {
    Fake(
        routes
            .iter()
            .map(|(p, s, b)| (*p, *s, (*b).to_owned()))
            .collect(),
        RefCell::default(),
    )
}

fn id(provider: &str, value: &str) -> ExternalId {
    ExternalId {
        provider: provider.into(),
        value: value.into(),
    }
}

fn work(h: &Fake, value: &str) -> Value {
    serde_json::from_str(&api::fetch_work(h, "book", &id(WORK_NS, value)).unwrap()).unwrap()
}

#[test]
fn a_work_is_a_record_with_its_series_entries() {
    let w = work(
        &fake(&[("/work/8134945", 200, &fx("work.json"))]),
        "8134945",
    );
    assert_eq!(w["externalId"], "8134945");
    assert_eq!(w["language"], "en");
    assert_eq!(w["releaseDate"], "2010-08-31");
    assert_eq!(w["isbn13"], json!(["9782999000018"]));
    assert_eq!(w["authors"][0]["name"], "Maelis Quenotte");
    let s = &w["series"];
    assert_eq!(
        s[0],
        json!({"name": "Ombrelune Chronicles", "position": "1", "id": "49075", "namespace": SERIES_NS})
    );
    assert_eq!(s[1]["position"], "6");
}

#[test]
fn a_work_takes_its_edition_fields_from_the_best_book() {
    let w = work(&fake(&[("/work/1", 200, &fx("work-editions.json"))]), "1");
    assert_eq!(w["publisher"], "Brindle House");
    assert_eq!(w["overview"], "Tides run on gears.");
    assert_eq!(w["rating"], Value::Null);
    let isbns = w["isbn13"].as_array().unwrap();
    assert_eq!((isbns.len(), &isbns[0]), (3, &json!("9780552124751")));
    assert_eq!(w["series"], json!([]));
}

#[test]
fn an_isbn_finds_its_work_through_the_search() {
    let h = fake(&[
        ("/search?q=9782999000018", 200, &fx("search.json")),
        ("/search?q=9781999000011", 200, &fx("search-empty.json")),
    ]);
    let found = api::find_by(&h, &id("isbn", "978-2-99900-001-8"))
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            found.0.provider.as_str(),
            found.0.value.as_str(),
            found.1.as_str()
        ),
        (WORK_NS, "8134945", "book")
    );
    assert!(
        api::find_by(&h, &id("isbn", "9781999000011"))
            .unwrap()
            .is_none()
    );
    assert!(
        api::find_by(&h, &id("isbn", "9782999000019"))
            .unwrap()
            .is_none()
    );
    assert!(
        api::find_by(&h, &id("asin", "B000000001"))
            .unwrap()
            .is_none()
    );
}

fn listing(h: &Fake, params: &[(&str, &str)]) -> Result<Value, ProviderError> {
    let p: Vec<_> = params
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    api::list(h, "book", "series", &p).map(|s| serde_json::from_str(&s).unwrap())
}

#[test]
fn a_series_listing_keeps_single_volumes_only() {
    let h = fake(&[("/series/40650", 200, &fx("series.json"))]);
    let got = listing(&h, &[("namespace", SERIES_NS), ("id", "40650")]).unwrap();
    let at: Vec<_> = got
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["position"].as_str().unwrap())
        .collect();
    assert_eq!(at, ["1", "2", "10.5", "33A"]);
    assert_eq!(got[0], json!({"externalId": "194190", "position": "1"}));
    assert_eq!(h.1.borrow().len(), 1, "one call per listing");
}

#[test]
fn a_listing_and_a_work_refuse_what_they_do_not_serve() {
    let h = fake(&[]);
    assert!(matches!(
        listing(&h, &[("namespace", WORK_NS), ("id", "1")]),
        Err(ProviderError::Unsupported)
    ));
    assert!(matches!(
        listing(&h, &[("namespace", SERIES_NS), ("id", "../1")]),
        Err(ProviderError::NotFound)
    ));
    assert!(matches!(
        api::list(&h, "book", "other", &[]),
        Err(ProviderError::Unsupported)
    ));
    assert!(matches!(
        api::fetch_work(&h, "comic", &id(WORK_NS, "1")),
        Err(ProviderError::Unsupported)
    ));
    assert!(matches!(
        api::fetch_work(&h, "book", &id("isbn", "1")),
        Err(ProviderError::Unsupported)
    ));
    assert!(h.1.borrow().is_empty());
}

#[test]
fn statuses_map_to_the_provider_contract() {
    let h = fake(&[
        ("/work/1", 404, ""),
        ("/work/2", 429, ""),
        ("/work/3", 200, "not json"),
    ]);
    let f = |v| api::fetch_work(&h, "book", &id(WORK_NS, v));
    assert!(matches!(f("1"), Err(ProviderError::NotFound)));
    assert!(matches!(f("2"), Err(ProviderError::RateLimited(Some(3)))));
    assert!(matches!(f("3"), Err(ProviderError::Upstream(_))));
}
