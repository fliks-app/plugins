//! `fliks.lrclib`: synced and plain lyrics from LRCLIB.

mod api;
#[cfg(test)]
mod tests;

use api::{R, params, pick, reply, search_params};
use fliks_plugin_sdk::Plugin;
use fliks_plugin_sdk::bindings::wasi::http::types::Method;
use fliks_plugin_sdk::http::{Request, Response};
use fliks_plugin_sdk::rt::Budget;
use fliks_plugin_sdk_provider::{LyricsHit, LyricsQuery, MetadataProvider, export_provider};
use provider_common::http::upstream;
use std::time::Duration;
use url::Url;

const GET_URL: &str = "https://lrclib.net/api/get";
const SEARCH_URL: &str = "https://lrclib.net/api/search";
// Registered client-side application id: public by design, it only raises the rate limits.
const APP_ID: &str = "VSjRGNC7rL5vn87f2rXLW98uy1xR0OJmimFX-RWXVXk";
const USER_AGENT: &str = concat!(
    "Fliks/",
    env!("CARGO_PKG_VERSION"),
    " (https://fliks.media)"
);

struct Provider;

impl Plugin for Provider {}

fn call(base: &str, params: Vec<(&'static str, String)>) -> R<Response> {
    let url =
        Url::parse_with_params(base, params).map_err(|_| upstream(None, "not a valid URL"))?;
    Request::new(Method::Get, url)
        .header("user-agent", USER_AGENT)
        .header("lrclib-app-id", APP_ID)
        .header("accept", "application/json")
        .timeout(Duration::from_secs(15))
        .budget(&Budget::host())
        .send()
        .map_err(|e| upstream(None, e.to_string()))
}

impl MetadataProvider for Provider {
    fn fetch_lyrics(q: LyricsQuery) -> R<Option<LyricsHit>> {
        let resp = call(GET_URL, params(&q))?;
        let retry = resp.header("retry-after");
        if let Some(hit) = reply(resp.status, retry.as_deref(), &resp.body)? {
            return Ok(Some(hit));
        }
        if q.duration_ms.is_none() {
            return Ok(None);
        }
        // A release whose title carries a qualifier, "(version 1993)", is only found by a search.
        let resp = call(SEARCH_URL, search_params(&q))?;
        let retry = resp.header("retry-after");
        pick(resp.status, retry.as_deref(), &resp.body, &q)
    }
}

export_provider!(Provider);
