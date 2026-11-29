//! The bookinfo lookups over an injected transport, so recorded bodies can stand in for the network.
use crate::parse::{self, SERIES_NS, WORK_NS};
use fliks_plugin_sdk::ExternalId;
use fliks_plugin_sdk_provider::ProviderError;
use provider_common::book::util::isbn13;
use provider_common::book::{ParseError, to_record};
use provider_common::http::{status_error, upstream};

type R<T> = Result<T, ProviderError>;

const KIND: &str = "book";

pub struct Reply {
    pub status: u16,
    pub retry_after: Option<u32>,
    pub body: String,
}

pub trait Http {
    /// `path` is the request path and query; a transport failure is its message, which must carry no URL.
    fn get(&self, path: &str) -> Result<Reply, String>;
}

fn parse_err(e: ParseError) -> ProviderError {
    match e {
        ParseError::NotFound | ParseError::Moved(_) => ProviderError::NotFound,
        ParseError::RateLimited => ProviderError::RateLimited(None),
        ParseError::Malformed(m) | ParseError::Api(m) => upstream(None, m),
    }
}

fn get(h: &impl Http, path: &str) -> R<String> {
    let r = h.get(path).map_err(|m| upstream(None, m))?;
    match r.status {
        200..=299 => Ok(r.body),
        s => Err(status_error(
            s,
            r.retry_after,
            format!("bookinfo answered {s}"),
        )),
    }
}

/// A numeric id the registry accepts; anything else never reaches a path.
fn numeric(v: &str) -> R<&str> {
    let ok = !v.starts_with('0')
        && !v.is_empty()
        && v.len() <= 12
        && v.bytes().all(|b| b.is_ascii_digit());
    ok.then_some(v).ok_or(ProviderError::NotFound)
}

fn of(id: &ExternalId, ns: &str) -> R<()> {
    (id.provider == ns)
        .then_some(())
        .ok_or(ProviderError::Unsupported)
}

fn book(kind: &str) -> R<()> {
    (kind == KIND)
        .then_some(())
        .ok_or(ProviderError::Unsupported)
}

pub fn fetch_work(h: &impl Http, kind: &str, id: &ExternalId) -> R<String> {
    book(kind)?;
    of(id, WORK_NS)?;
    let body = get(h, &format!("/work/{}", numeric(&id.value)?))?;
    let r = parse::work(&body).map_err(parse_err)?;
    Ok(to_record(&r).to_string())
}

pub fn find_by(h: &impl Http, source: &ExternalId) -> R<Option<(ExternalId, String)>> {
    let isbn = (source.provider == "isbn")
        .then(|| isbn13(&source.value))
        .flatten();
    let Some(isbn) = isbn else { return Ok(None) };
    let found = parse::search_work(&get(h, &format!("/search?q={isbn}"))?).map_err(parse_err)?;
    Ok(found.map(|value| {
        (
            ExternalId {
                provider: WORK_NS.into(),
                value,
            },
            KIND.into(),
        )
    }))
}

pub fn list(h: &impl Http, kind: &str, name: &str, params: &[(String, String)]) -> R<String> {
    book(kind)?;
    let param = |k: &str| params.iter().find(|(p, _)| p == k).map(|(_, v)| v.as_str());
    if name != "series" || param("namespace") != Some(SERIES_NS) {
        return Err(ProviderError::Unsupported);
    }
    let id = numeric(param("id").unwrap_or_default())?;
    let body = get(h, &format!("/series/{id}"))?;
    Ok(parse::listing(&body).map_err(parse_err)?.to_string())
}
