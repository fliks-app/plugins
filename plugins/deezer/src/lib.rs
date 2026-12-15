//! `fliks.deezercatalog`: one-request music search (albums, artists, recordings) from Deezer.

mod api;
#[cfg(test)]
mod tests;

use api::{R, params, reply};
use fliks_plugin_sdk::Plugin;
use fliks_plugin_sdk::bindings::wasi::http::types::Method;
use fliks_plugin_sdk::http::Request;
use fliks_plugin_sdk::rt::Budget;
use fliks_plugin_sdk_provider::{
    Lang, MetadataProvider, ProviderError, SearchQuery, export_provider,
};
use provider_common::http::upstream;
use std::time::Duration;
use url::Url;

const SEARCH_URL: &str = "https://api.deezer.com/search/autocomplete";
const USER_AGENT: &str = concat!(
    "Fliks/",
    env!("CARGO_PKG_VERSION"),
    " (https://fliks.media)"
);

struct Provider;

impl Plugin for Provider {}

impl MetadataProvider for Provider {
    fn search(q: SearchQuery, _lang: Lang) -> R<String> {
        if !q.extra.iter().any(|(k, v)| k == "target" && v == "all") {
            return Err(ProviderError::Unsupported);
        }
        let url = Url::parse_with_params(SEARCH_URL, params(&q.query, q.page))
            .map_err(|_| upstream(None, "not a valid URL"))?;
        let resp = Request::new(Method::Get, url)
            .header("user-agent", USER_AGENT)
            .header("accept", "application/json")
            .timeout(Duration::from_millis(2500))
            .budget(&Budget::host())
            .send()
            .map_err(|e| upstream(None, e.to_string()))?;
        reply(
            resp.status,
            resp.header("retry-after").as_deref(),
            &resp.body,
        )
    }
}

export_provider!(Provider);
