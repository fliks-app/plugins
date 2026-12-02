//! `fliks.podcasts`: podcast feeds as a metadata provider and as an acquisition source whose
//! releases are episode enclosures.

mod acquire;
mod directory;
mod feed;
mod fetch;
mod opml;
mod routes;
mod xml;

use acquire::Grab;
use direct_source::host::{self, Ingest};
use direct_source::net::Live;
use direct_source::{Fail, flow};
use feed::NS;
use fliks_plugin_sdk::bindings::fliks::plugin::types::{
    AcquisitionEvent, Failed, Family, Imported, QueueState, Source,
};
use fliks_plugin_sdk::{ExternalId, HttpRequest, HttpResponse, Plugin};
use fliks_plugin_sdk_provider::{
    Lang, MetadataProvider, ProviderError, SearchQuery, export_provider,
};
use provider_common::http::upstream;

const KIND: &str = "podcast";
const SOURCE: &str = "grab";
const USER_AGENT: &str = concat!(
    "Fliks-Podcasts/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/fliks-app/plugins)"
);

/// The directory API: no pause of its own, the host paces a provider call.
fn api_client() -> Live {
    Live {
        user_agent: USER_AGENT,
        accept: "application/json",
        gap: std::time::Duration::ZERO,
        cap: 2 << 20,
    }
}

/// Enclosures: one episode is at most 192 MiB.
fn file_client() -> Live {
    Live {
        user_agent: USER_AGENT,
        accept: "audio/*",
        gap: std::time::Duration::ZERO,
        cap: 192 << 20,
    }
}

fn feed_client() -> fetch::Live {
    fetch::Live {
        user_agent: USER_AGENT,
    }
}

fn read_feed(url: &str) -> Result<feed::Feed, ProviderError> {
    fetch::feed(&feed_client(), host::data_root(), url)
}

pub fn publish(ev: AcquisitionEvent) {
    if let Err(e) = fliks_plugin_sdk::host::events_publish(&[ev]) {
        fliks_plugin_sdk::warn!("event not published: {}", e.message);
    }
}

/// States every transfer under way to the core, `ended` closing as it says.
pub fn report(ended: Option<(&Grab, QueueState)>) {
    let entries = acquire::snapshot(host::data_root(), ended);
    if let Err(e) = fliks_plugin_sdk::host::queue_set(&entries) {
        fliks_plugin_sdk::warn!("queue not published: {}", e.message);
    }
}

fn run(g: &Grab) -> Result<(), Fail> {
    let root = host::data_root();
    let dir = acquire::dir(g.media_id, g.item_id);
    let ext = feed::extension(&g.url);
    let file = acquire::file_name(&g.title, ext);
    let name = acquire::fetch(&file_client(), root, &dir, &file, &g.url)?;
    let req = Ingest {
        media: g.media_id,
        family: Family::Audio,
        language: None,
        label: "Podcasts",
    };
    flow::conclude(&Episode(g.item_id), root, &dir, &req, &[name])?;
    publish(AcquisitionEvent::Imported(Imported {
        media_id: g.media_id,
        family: Family::Audio,
        unit: g.unit(),
        quality: ext.to_uppercase(),
        source_title: g.title.clone(),
    }));
    Ok(())
}

/// Ingests into the episode the grab was for; a grab with no item goes to the show.
struct Episode(u32);

impl flow::Library for Episode {
    fn ingest(&self, req: &Ingest, paths: Vec<String>) -> Result<(), Fail> {
        match self.0 {
            0 => host::ingest(req, paths),
            item => host::ingest_episode(req, item, paths),
        }
    }
}

struct Podcasts;

impl Plugin for Podcasts {
    fn start() -> Result<(), String> {
        acquire::sweep(host::data_root());
        let sources = [Source {
            id: acquire::SOURCE_ID.into(),
            name: acquire::SOURCE_NAME.into(),
            kinds: vec![KIND.into()],
        }];
        if let Err(e) = fliks_plugin_sdk::host::acquisition_sources_set(&sources) {
            fliks_plugin_sdk::warn!("acquisition sources not published: {}", e.message);
        }
        Ok(())
    }

    fn scheduled(_key: String, payload: String, attempt: u32) -> Result<(), String> {
        let Ok(g) = serde_json::from_str::<Grab>(&payload) else {
            fliks_plugin_sdk::warn!("scheduled call dropped: unreadable payload");
            return Ok(());
        };
        acquire::track(host::data_root(), &g);
        let r = run(&g);
        let last = match &r {
            Err(Fail::Drop(_)) => true,
            Err(Fail::Retry(_)) => attempt >= flow::LAST_ATTEMPT,
            Ok(()) => false,
        };
        if last || r.is_ok() {
            acquire::untrack(host::data_root(), &g);
            let state = if r.is_ok() {
                QueueState::Imported
            } else {
                QueueState::Failed
            };
            report(Some((&g, state)));
        }
        if let (true, Err(e)) = (last, &r) {
            publish(AcquisitionEvent::Failed(Failed {
                media_id: g.media_id,
                title: g.title.clone(),
                reason: e.to_string(),
            }));
        }
        flow::settle(
            host::data_root(),
            &acquire::dir(g.media_id, g.item_id),
            attempt,
            r,
        )
    }

    fn http(req: HttpRequest) -> Result<HttpResponse, String> {
        routes::ROUTER.handle(req)
    }
}

/// The URL a search text is, when it is one.
fn feed_url(text: &str) -> Option<&str> {
    let u = url::Url::parse(text).ok()?;
    matches!(u.scheme(), "http" | "https").then_some(text)
}

fn country(lang: &Lang) -> String {
    lang.region
        .as_deref()
        .filter(|r| r.len() == 2 && r.bytes().all(|b| b.is_ascii_alphabetic()))
        .map_or_else(|| "US".into(), str::to_ascii_uppercase)
}

fn search(q: &SearchQuery, lang: &Lang) -> Result<String, ProviderError> {
    if q.kind != KIND {
        return Err(ProviderError::Unsupported);
    }
    let text = q.title.as_deref().unwrap_or(&q.query).trim();
    let shows = if text.is_empty() || q.page > 1 {
        vec![]
    } else if let Some(url) = feed_url(text) {
        vec![read_feed(url)?.show]
    } else {
        directory::search(&api_client(), text, &country(lang))?
    };
    Ok(serde_json::Value::Array(shows.iter().map(feed::Show::record).collect()).to_string())
}

fn own(kind: &str, id: &ExternalId) -> Result<(), ProviderError> {
    if kind == KIND && id.provider == NS {
        Ok(())
    } else {
        Err(ProviderError::Unsupported)
    }
}

impl MetadataProvider for Podcasts {
    fn search(q: SearchQuery, lang: Lang) -> Result<String, ProviderError> {
        search(&q, &lang)
    }
    fn fetch_work(kind: String, id: ExternalId, _lang: Lang) -> Result<String, ProviderError> {
        own(&kind, &id)?;
        Ok(read_feed(&id.value)?.show.record().to_string())
    }
    fn fetch_children(
        kind: String,
        id: ExternalId,
        _season: Option<u32>,
        _lang: Lang,
    ) -> Result<String, ProviderError> {
        own(&kind, &id)?;
        let items: Vec<_> = read_feed(&id.value)?
            .episodes
            .iter()
            .filter_map(feed::Episode::record)
            .collect();
        serde_json::to_string(&items).map_err(|e| upstream(None, e.to_string()))
    }
}

export_provider!(Podcasts);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_text_is_a_feed_only_when_it_is_an_http_url() {
        assert_eq!(feed_url("https://a.test/f"), Some("https://a.test/f"));
        assert_eq!(feed_url("a show"), None);
        assert_eq!(feed_url("ftp://a.test/f"), None);
    }

    #[test]
    fn the_store_country_defaults_to_us() {
        let l = |r: Option<&str>| Lang {
            language: "fr".into(),
            region: r.map(Into::into),
            locale: "fr".into(),
        };
        assert_eq!(country(&l(Some("fr"))), "FR");
        assert_eq!(country(&l(None)), "US");
        assert_eq!(country(&l(Some("419"))), "US");
    }
}
