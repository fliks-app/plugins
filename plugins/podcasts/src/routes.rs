//! The release picker routes (search and grab of an episode) and the OPML import and export.
use crate::acquire::Grab;
use crate::acquire::{self, SOURCE_ID, Wanted};
use crate::feed::NS;
use crate::{SOURCE, opml, publish, read_feed, report};
use direct_source::host;
use fliks_plugin_sdk::bindings::fliks::plugin::types::{
    AcquisitionEvent, CandidatesQuery, Family, Grabbed, Target,
};
use fliks_plugin_sdk::router::{Request, Response, Router};
use fliks_plugin_sdk::{ExternalId, host as core};
use fliks_plugin_sdk_provider::ProviderError;
use serde_json::{Value, json};
use std::sync::LazyLock;

/// An OPML import is capped, so one call stays well inside its deadline.
const MAX_IMPORT: usize = 500;

pub static ROUTER: LazyLock<Router> = LazyLock::new(|| {
    Router::new()
        .route("GET", "/:id/releases", releases)
        .route("POST", "/:id/grab", grab)
        .route("GET", "/:id/items/:itemId/releases", releases)
        .route("POST", "/:id/items/:itemId/grab", grab)
        .route("GET", "/opml", export)
        .route("POST", "/opml", import)
});

fn error(status: u16, message: impl Into<String>) -> Response {
    Response::json(status, &json!({ "error": message.into() }))
}

fn fail(e: ProviderError) -> Response {
    match e {
        ProviderError::NotFound => error(404, "the feed is gone"),
        ProviderError::RateLimited(_) => error(429, "the feed host is rate limiting"),
        ProviderError::Upstream(u) => error(502, u.message),
        ProviderError::Unauthorized | ProviderError::Unsupported => error(502, "unavailable"),
    }
}

fn number(r: &Request, name: &str) -> Option<u32> {
    r.param(name)?.parse().ok()
}

fn target(r: &Request) -> Result<(u32, Option<u32>, Target), Response> {
    let media = number(r, "id").ok_or_else(|| error(404, "unknown media"))?;
    let item = number(r, "itemId");
    match core::media_acquisition_context(media, Some(Family::Audio), None, None, item) {
        Ok(Some(t)) => Ok((media, item, t)),
        Ok(None) => Err(error(404, "unknown media")),
        Err(e) => Err(error(503, e.message)),
    }
}

fn feed_of(t: &Target) -> Option<&str> {
    t.external_ids
        .iter()
        .find(|e| e.provider == NS)
        .map(|e| e.value.as_str())
}

fn releases(r: &Request) -> Result<Response, String> {
    let (_, item, t) = match target(r) {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let Some(url) = feed_of(&t) else {
        return Ok(Response::json(200, &Vec::<Value>::new()));
    };
    let feed = match read_feed(url) {
        Ok(f) => f,
        Err(e) => return Ok(fail(e)),
    };
    let list = match (item, t.scope.first()) {
        (Some(_), Some(u)) => acquire::pick(
            &feed,
            &Wanted {
                title: u.title.as_deref(),
                air_date: u.air_date.as_deref(),
                number: u.ref_.number,
            },
        )
        .map(acquire::release)
        .into_iter()
        .collect(),
        (Some(_), None) => vec![],
        (None, _) => acquire::latest(&feed),
    };
    Ok(Response::json(200, &list))
}

fn grab(r: &Request) -> Result<Response, String> {
    let (media, item, t) = match target(r) {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let body: Value = r.json().map_err(|e| e.to_string())?;
    let Some(url) = body["downloadUrl"]
        .as_str()
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
    else {
        return Ok(error(400, "downloadUrl is not an http(s) URL"));
    };
    let title = body["sourceTitle"].as_str().unwrap_or(&t.title).to_owned();
    let unit = t.scope.first().map(|u| u.ref_.clone());
    let g = Grab {
        media_id: media,
        item_id: t
            .scope
            .first()
            .and_then(|u| u.item_id)
            .or(item)
            .unwrap_or(0),
        url: url.to_owned(),
        title: title.clone(),
        group: unit.as_ref().and_then(|u| u.group),
        number: unit.as_ref().and_then(|u| u.number),
        auto: body["method"].as_str() == Some("auto"),
    };
    let payload = serde_json::to_value(&g).map_err(|e| e.to_string())?;
    if let Err(e) = host::schedule(&format!("{SOURCE}:{media}:{}", g.item_id), &payload) {
        return Ok(error(503, e.to_string()));
    }
    publish(AcquisitionEvent::Grabbed(Grabbed {
        media_id: media,
        family: Family::Audio,
        unit: g.unit(),
    }));
    acquire::track(host::data_root(), &g);
    report(None);
    Ok(Response::json(
        200,
        &json!({ "mediaId": media, "sourceTitle": title }),
    ))
}

/// The followed shows: the want-less targets of the acquisition candidates (`plugins.md` rule 82).
fn export(_: &Request) -> Result<Response, String> {
    let mut shows = vec![];
    let mut cursor = None;
    loop {
        let page = core::acquisition_candidates(&CandidatesQuery {
            kind: Some("podcast".into()),
            family: Some(Family::Audio),
            media_ids: None,
            available_on: SOURCE_ID.into(),
            limit: 100,
            cursor: cursor.take(),
        })
        .map_err(|e| e.message)?;
        for t in &page.items {
            if let (true, Some(url)) = (t.scope.is_empty(), feed_of(t)) {
                shows.push((t.title.clone(), url.to_owned()));
            }
        }
        match page.cursor {
            Some(c) if !page.items.is_empty() => cursor = Some(c),
            _ => break,
        }
    }
    Ok(Response::empty(200)
        .with_header("content-type", "text/x-opml; charset=utf-8")
        .with_header(
            "content-disposition",
            "attachment; filename=\"podcasts.opml\"",
        )
        .with_body(opml::build(&shows)))
}

fn import(r: &Request) -> Result<Response, String> {
    let body = String::from_utf8_lossy(&r.body);
    let feeds = match opml::feeds(&body) {
        Ok(f) => f,
        Err(m) => return Ok(error(400, m)),
    };
    if feeds.len() > MAX_IMPORT {
        return Ok(error(413, format!("more than {MAX_IMPORT} feeds")));
    }
    let library = match host::library_id() {
        Ok(l) => l,
        Err(e) => return Ok(error(503, e.to_string())),
    };
    let (mut imported, mut failed) = (0, vec![]);
    for url in feeds {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            failed.push(json!({ "url": url, "error": "not an http(s) URL" }));
            continue;
        }
        let id = [ExternalId {
            provider: NS.into(),
            value: url.clone(),
        }];
        match core::media_resolve_or_create("podcast", &id, library, None) {
            Ok(_) => imported += 1,
            Err(e) => failed.push(json!({ "url": url, "error": e.message })),
        }
    }
    Ok(Response::json(
        200,
        &json!({ "imported": imported, "failed": failed }),
    ))
}
