//! `fliks.listenbrainz`: popular tracks, track popularity and trending charts from ListenBrainz.

mod api;
mod map;
#[cfg(test)]
mod tests;

use api::{Http, R};
use fliks_plugin_sdk::bindings::wasi::http::types::Method;
use fliks_plugin_sdk::http::Request;
use fliks_plugin_sdk::rt::Budget;
use fliks_plugin_sdk::{Plugin, host};
use fliks_plugin_sdk_provider::{
    ArtistRef, Lang, MetadataProvider, ProviderError, TrackRef, export_provider,
};
use provider_common::http::{json_reply, upstream};
use serde_json::Value;
use std::time::Duration;

const BASE: &str = "https://api.listenbrainz.org";
const USER_AGENT: &str = concat!(
    "Fliks/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/fliks-app/fliks)"
);

struct Live;

/// The required token; without it nothing is sent.
fn token() -> R<String> {
    let keys = ["listenbrainzToken".to_owned()];
    host::config_get(Some(&keys))
        .map_err(|e| upstream(None, format!("{}: {}", e.code, e.message)))?
        .into_iter()
        .map(|(_, v)| v.trim().to_owned())
        .find(|v| !v.is_empty())
        .ok_or(ProviderError::Unsupported)
}

fn send(req: Request) -> R<Value> {
    let resp = req
        .header("user-agent", USER_AGENT)
        .header("accept", "application/json")
        .header("authorization", &format!("Token {}", token()?))
        .timeout(Duration::from_secs(15))
        .budget(&Budget::host())
        .send()
        .map_err(|e| upstream(None, e.to_string()))?;
    json_reply(
        resp.status,
        resp.header("retry-after").as_deref(),
        &resp.body,
    )
}

impl Http for Live {
    fn get(&self, path: &str) -> R<Value> {
        token()?;
        send(Request::new(Method::Get, format!("{BASE}{path}")))
    }

    fn post(&self, path: &str, body: &Value) -> R<Value> {
        token()?;
        send(
            Request::new(Method::Post, format!("{BASE}{path}"))
                .header("content-type", "application/json")
                .body(body.to_string()),
        )
    }
}

struct Provider;

impl Plugin for Provider {}

impl MetadataProvider for Provider {
    fn top_tracks(artist: ArtistRef, limit: u32) -> R<String> {
        Ok(api::top_tracks(&Live, artist.mbid.as_deref(), limit)?.to_string())
    }

    fn track_popularity(tracks: Vec<TrackRef>) -> R<Vec<Option<f32>>> {
        let ids: Vec<Option<String>> = tracks.into_iter().map(|t| t.recording_id).collect();
        api::track_popularity(&Live, &ids)
    }

    fn trending(target: String, _lang: Lang) -> R<String> {
        Ok(api::trending(&Live, &target)?.to_string())
    }
}

export_provider!(Provider);
