//! `fliks.bookinfo`: book works and series listings from a bookinfo server (api.bookinfo.pro).

mod api;
mod parse;
#[cfg(test)]
mod tests;

use api::{Http, Reply};
use fliks_plugin_sdk::bindings::wasi::http::types::Method;
use fliks_plugin_sdk::http::Request;
use fliks_plugin_sdk::rt::Budget;
use fliks_plugin_sdk::{ExternalId, Plugin, host};
use fliks_plugin_sdk_provider::{Lang, MetadataProvider, ProviderError, export_provider};
use std::time::Duration;

const DEFAULT_URL: &str = "https://api.bookinfo.pro";
const USER_AGENT: &str = concat!(
    "Fliks/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/fliks-app/fliks)"
);

struct Live;

/// The `baseUrl` setting; empty means the public server.
fn base_url() -> Result<String, String> {
    let keys = ["baseUrl".to_owned()];
    let set = host::config_get(Some(&keys)).map_err(|e| format!("{}: {}", e.code, e.message))?;
    let url = set
        .into_iter()
        .find(|(k, _)| k == "baseUrl")
        .map(|(_, v)| v);
    Ok(url
        .as_deref()
        .map(|u| u.trim().trim_end_matches('/'))
        .filter(|u| !u.is_empty())
        .unwrap_or(DEFAULT_URL)
        .to_owned())
}

impl Http for Live {
    fn get(&self, path: &str) -> Result<Reply, String> {
        let r = Request::new(Method::Get, format!("{}{path}", base_url()?))
            .header("user-agent", USER_AGENT)
            .header("accept", "application/json")
            .timeout(Duration::from_secs(15))
            .body_cap(4 << 20)
            .budget(&Budget::host())
            .send()
            .map_err(|e| e.to_string())?;
        Ok(Reply {
            status: r.status,
            retry_after: r.header("retry-after").and_then(|v| v.trim().parse().ok()),
            body: String::from_utf8_lossy(&r.body).into_owned(),
        })
    }
}

struct BookInfo;

impl Plugin for BookInfo {}

impl MetadataProvider for BookInfo {
    fn fetch_work(kind: String, id: ExternalId, _lang: Lang) -> Result<String, ProviderError> {
        api::fetch_work(&Live, &kind, &id)
    }
    fn find_by(
        source: ExternalId,
        _lang: Lang,
    ) -> Result<Option<(ExternalId, String)>, ProviderError> {
        api::find_by(&Live, &source)
    }
    fn list(
        kind: String,
        name: String,
        params: Vec<(String, String)>,
        _lang: Lang,
    ) -> Result<String, ProviderError> {
        api::list(&Live, &kind, &name, &params)
    }
}

export_provider!(BookInfo);
