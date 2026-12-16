//! The MusicBrainz lookups over an injected transport, so recorded bodies can stand in for the network.
use crate::map::{self, Target};
use fliks_plugin_sdk_provider::ProviderError;
use provider_common::http::json_reply;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub type R<T> = Result<T, ProviderError>;

const PAGE: u32 = 100;
/// 1000 releases of a group and 2000 release groups of an artist: a longer list is cut.
const MAX_RELEASE_PAGES: u32 = 10;
const MAX_GROUP_PAGES: u32 = 20;
const HITS: u32 = 25;
/// The candidates a text search ranks: Lucene's own order buries exact titles under repeated words.
const POOL: u32 = 100;
const EDITION_INC: &str = "recordings+release-groups+artist-credits+media+labels+isrcs+recording-level-rels+work-rels+work-level-rels+artist-rels";

pub trait Http {
    /// A GET of the web service (`/ws/2` is the transport's), the answer as JSON.
    fn mb(&self, path: &str, query: &[(&str, String)]) -> R<Value>;
    /// A GET of the Cover Art Archive's JSON index, the answer as JSON.
    fn caa(&self, path: &str) -> R<Value>;
}

/// A MusicBrainz answer as the provider reports it; 503 is its rate limit.
pub fn reply(status: u16, retry_after: Option<&str>, body: &[u8]) -> R<Value> {
    if status == 503 {
        return Err(ProviderError::RateLimited(
            retry_after.and_then(|r| r.trim().parse().ok()),
        ));
    }
    json_reply(status, retry_after, body)
}

fn id_of(id: &str) -> R<String> {
    map::uuid(id).ok_or(ProviderError::NotFound)
}

fn array(v: &Value, k: &str) -> Vec<Value> {
    v.get(k)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn q(pairs: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    pairs.iter().map(|(k, v)| (*k, (*v).to_owned())).collect()
}

fn group(h: &impl Http, id: &str) -> R<Value> {
    h.mb(
        &format!("/release-group/{}", id_of(id)?),
        &q(&[("inc", "artist-credits+releases+genres")]),
    )
}

/// The MusicBrainz offset of the pool holding `page`, and where the page starts in it.
pub(crate) fn pool_of(page: u32) -> (u32, usize) {
    let i = (page.max(1) - 1) * HITS;
    (i / POOL * POOL, (i % POOL) as usize)
}

fn page_of(ranked: Vec<Value>, skip: usize) -> Vec<Value> {
    ranked.into_iter().skip(skip).take(HITS as usize).collect()
}

/// The page of `groups` after `skip`, ranked on the response alone so pages of one pool agree.
pub(crate) fn hits(groups: &[Value], text: &str, skip: usize) -> Vec<Value> {
    let mut ranked: Vec<(f64, String, &Value)> = groups
        .iter()
        .filter(|g| map::album(g).is_some())
        .filter_map(|g| Some((map::score(g, text), map::uuid(g["id"].as_str()?)?, g)))
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let page: Vec<_> = ranked.into_iter().skip(skip).take(HITS as usize).collect();
    page.into_iter()
        .filter_map(|(_, _, g)| map::album(g))
        .collect()
}

fn artist_groups(h: &impl Http, id: &str, page: u32) -> R<Vec<Value>> {
    let body = h.mb(
        "/release-group",
        &[
            ("artist", id_of(id)?),
            ("inc", "artist-credits".to_owned()),
            ("limit", HITS.to_string()),
            ("offset", ((page.max(1) - 1) * HITS).to_string()),
        ],
    )?;
    Ok(hits(&array(&body, "release-groups"), "", 0))
}

/// The group a release belongs to, as an album.
fn release_album(h: &impl Http, id: &str) -> R<Value> {
    let r = h.mb(
        &format!("/release/{}", id_of(id)?),
        &q(&[("inc", "release-groups+artist-credits")]),
    )?;
    let mut g = r["release-group"].clone();
    if g["artist-credit"].is_null() {
        g["artist-credit"] = r["artist-credit"].clone();
    }
    map::album(&g).ok_or(ProviderError::NotFound)
}

pub fn search(
    h: &impl Http,
    text: &str,
    title: Option<&str>,
    artist: Option<&str>,
    artist_id: Option<&str>,
    year: Option<i32>,
    page: u32,
) -> R<Vec<Value>> {
    let album_of_group =
        |id: &str| -> R<Vec<Value>> { Ok(map::album(&group(h, id)?).into_iter().collect()) };
    match map::target(text) {
        Target::Group(id) => return album_of_group(&id),
        Target::Release(id) => return release_album(h, &id).map(|a| vec![a]),
        Target::Artist(id) => return artist_groups(h, &id, page),
        Target::Id(id) => {
            return match album_of_group(&id) {
                Err(ProviderError::NotFound) => match release_album(h, &id) {
                    Err(ProviderError::NotFound) => artist_groups(h, &id, page),
                    r => r.map(|a| vec![a]),
                },
                r => r,
            };
        }
        Target::Text => {}
    }
    let name = title.unwrap_or(text).trim();
    let by_id = artist_id.and_then(map::uuid);
    let fields: &[&str] = if by_id.is_some() {
        &["releasegroup"]
    } else {
        &["releasegroup", "artist"]
    };
    let mut query = map::token_query(name, fields);
    if let Some(id) = by_id {
        query += &format!(" AND arid:{id}");
    } else if let Some(a) = artist.map(str::trim).filter(|a| !a.is_empty()) {
        query += &format!(" AND artist:\"{}\"", map::escape(a));
    }
    if let Some(y) = year.filter(|y| (1..=9999).contains(y)) {
        query += &format!(" AND firstreleasedate:{y}");
    }
    query += " AND (primarytype:album^5 OR primarytype:ep OR primarytype:single OR primarytype:broadcast OR primarytype:other)";
    let (offset, skip) = pool_of(page);
    let body = h.mb(
        "/release-group",
        &[
            ("query", query),
            ("limit", POOL.to_string()),
            ("offset", offset.to_string()),
        ],
    )?;
    Ok(hits(&array(&body, "release-groups"), name, skip))
}

/// The artists matching `text`, in the search's own order.
pub fn search_artists(h: &impl Http, text: &str, page: u32) -> R<Vec<Value>> {
    let body = h.mb(
        "/artist",
        &[
            ("query", map::escape(text.trim())),
            ("limit", HITS.to_string()),
            ("offset", ((page.max(1) - 1) * HITS).to_string()),
        ],
    )?;
    Ok(array(&body, "artists")
        .iter()
        .filter_map(map::artist_hit)
        .collect())
}

/// The recordings matching `text` with the album each is listed under; one entry per title and artist.
pub fn search_recordings(h: &impl Http, text: &str, page: u32) -> R<Vec<Value>> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(vec![]);
    }
    let (offset, skip) = pool_of(page);
    let body = h.mb(
        "/recording",
        &[
            (
                "query",
                format!(
                    "{} AND (tag:[a TO z]^10 OR primarytype:album^3 OR status:official)",
                    map::token_query(text, &["recording", "artist", "release"])
                ),
            ),
            ("limit", POOL.to_string()),
            ("offset", offset.to_string()),
        ],
    )?;
    let recs = array(&body, "recordings");
    let key = |r: &Value| {
        let by: Vec<&str> = r["artists"]
            .as_array()
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .filter_map(|a| a["name"].as_str())
            .collect();
        let title = r["title"].as_str().unwrap_or_default().to_lowercase();
        format!(
            "{}\u{1f}{}",
            title.replace('\u{2010}', "-"),
            by.join("\u{1f}")
        )
    };
    let hits: Vec<(f64, Value)> = recs
        .iter()
        .filter_map(|r| Some((map::recording_score(r, text), map::recording_hit(r)?)))
        .collect();
    // A known song is many recordings of one title and artist: their releases and tags add up.
    let mut weight: HashMap<String, f64> = HashMap::new();
    for (r, (_, hit)) in recs
        .iter()
        .filter(|r| map::recording_hit(r).is_some())
        .zip(&hits)
    {
        *weight.entry(key(hit)).or_default() += map::recording_weight(r);
    }
    let mut ranked: Vec<(f64, Value)> = hits
        .into_iter()
        .map(|(s, r)| (s + (1.0 + weight[&key(&r)]).ln() * 20.0, r))
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut seen = std::collections::HashSet::new();
    let unique = ranked
        .into_iter()
        .map(|(_, r)| r)
        .filter(|r| seen.insert(key(r)));
    Ok(page_of(unique.collect(), skip))
}

pub fn work(h: &impl Http, id: &str) -> R<Value> {
    let g = group(h, id)?;
    map::album(&g).ok_or(ProviderError::NotFound)
}

pub fn children(h: &impl Http, id: &str) -> R<Vec<Value>> {
    let id = id_of(id)?;
    let mut out = vec![];
    for p in 0..MAX_RELEASE_PAGES {
        let body = h.mb(
            "/release",
            &[
                ("release-group", id.clone()),
                ("inc", "labels+media".to_owned()),
                ("limit", PAGE.to_string()),
                ("offset", (p * PAGE).to_string()),
            ],
        )?;
        let page = array(&body, "releases");
        out.extend(page.iter().filter_map(map::release).map(Value::Object));
        let total = body["release-count"].as_u64().unwrap_or(0);
        if page.is_empty() || u64::from((p + 1) * PAGE) >= total {
            break;
        }
    }
    Ok(out)
}

pub fn edition(h: &impl Http, id: &str) -> R<Value> {
    let r = h.mb(
        &format!("/release/{}", id_of(id)?),
        &q(&[("inc", EDITION_INC)]),
    )?;
    map::edition(&r).ok_or(ProviderError::NotFound)
}

pub fn person(h: &impl Http, id: &str) -> R<Value> {
    let a = h.mb(
        &format!("/artist/{}", id_of(id)?),
        &q(&[("inc", "annotation+url-rels")]),
    )?;
    Ok(map::person(&a))
}

/// The discography of an artist: `{albums}` (rule 23).
pub fn credits(h: &impl Http, id: &str) -> R<Value> {
    let id = id_of(id)?;
    let mut albums = vec![];
    for p in 0..MAX_GROUP_PAGES {
        let body = h.mb(
            "/release-group",
            &[
                ("artist", id.clone()),
                ("inc", "artist-credits".to_owned()),
                ("limit", PAGE.to_string()),
                ("offset", (p * PAGE).to_string()),
            ],
        )?;
        let page = array(&body, "release-groups");
        albums.extend(page.iter().filter_map(map::album));
        let total = body["release-group-count"].as_u64().unwrap_or(0);
        if page.is_empty() || u64::from((p + 1) * PAGE) >= total {
            break;
        }
    }
    Ok(json!({ "albums": albums }))
}

/// The release group of a release id.
fn group_of_release(h: &impl Http, id: &str) -> R<Option<String>> {
    let r = h.mb(
        &format!("/release/{}", id_of(id)?),
        &q(&[("inc", "release-groups")]),
    )?;
    Ok(r["release-group"]["id"].as_str().and_then(map::uuid))
}

/// The album a Spotify or Deezer album URL is attached to, through the release group or its release.
fn by_url(h: &impl Http, resource: &str) -> R<Option<String>> {
    let body = match h.mb(
        "/url",
        &[
            ("resource", resource.to_owned()),
            ("inc", "release-group-rels+release-rels".to_owned()),
        ],
    ) {
        Err(ProviderError::NotFound) => return Ok(None),
        r => r?,
    };
    let rels = array(&body, "relations");
    let target = |kind: &str| {
        rels.iter()
            .find_map(|r| map::uuid(r.get(kind)?.get("id")?.as_str()?))
    };
    match (target("release_group"), target("release")) {
        (Some(g), _) => Ok(Some(g)),
        (None, Some(r)) => group_of_release(h, &r),
        _ => Ok(None),
    }
}

fn official(r: &Value) -> bool {
    r["status"]
        .as_str()
        .is_some_and(|s| s.eq_ignore_ascii_case("official"))
}

/// The group of the best release: official plain album first, then official, then the earliest.
fn best_group(releases: &[Value]) -> Option<String> {
    let plain_album = |g: &Value| {
        g["primary-type"].as_str() == Some("Album")
            && g["secondary-types"].as_array().is_none_or(Vec::is_empty)
    };
    releases
        .iter()
        .filter_map(|r| {
            let g = r.get("release-group")?;
            let id = map::uuid(g["id"].as_str()?)?;
            let date = g["first-release-date"].as_str().filter(|d| !d.is_empty());
            let rank = (
                !(official(r) && plain_album(g)),
                !official(r),
                date.is_none(),
                date.unwrap_or_default().to_owned(),
            );
            Some((rank, id))
        })
        .min_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, id)| id)
}

/// The album of a barcode: the best release of the search, trying the UPC/EAN form with or without a
/// leading 0 when the first finds nothing.
fn by_barcode(h: &impl Http, value: &str) -> R<Option<String>> {
    let digits: String = value.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return Ok(None);
    }
    let forms = match digits.len() {
        12 => vec![digits.clone(), format!("0{digits}")],
        13 if digits.starts_with('0') => vec![digits.clone(), digits[1..].to_owned()],
        _ => vec![digits],
    };
    for code in forms {
        let body = h.mb(
            "/release",
            &[
                ("query", format!("barcode:{code}")),
                ("limit", PAGE.to_string()),
            ],
        )?;
        if let Some(id) = best_group(&array(&body, "releases")) {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

/// The album of a recording code: the group of its earliest official plain album, else of an official
/// release; a group in no release is read from the first official release.
fn by_isrc(h: &impl Http, isrc: &str) -> R<Option<String>> {
    let body = match h.mb(
        &format!("/isrc/{isrc}"),
        &q(&[("inc", "releases+release-groups")]),
    ) {
        Err(ProviderError::NotFound) => return Ok(None),
        r => r?,
    };
    let releases: Vec<Value> = array(&body, "recordings")
        .iter()
        .flat_map(|r| array(r, "releases"))
        .collect();
    if let Some(id) = best_group(&releases) {
        return Ok(Some(id));
    }
    let first = releases.iter().find(|r| official(r)).or(releases.first());
    match first.and_then(|r| r["id"].as_str()) {
        Some(id) => group_of_release(h, id),
        None => Ok(None),
    }
}

/// The releases holding a recording, named by a `musicbrainz` recording id or an ISRC; none is `NotFound`.
pub fn recording_releases(h: &impl Http, provider: &str, value: &str) -> R<Vec<String>> {
    let recordings = match provider {
        "musicbrainz" => vec![id_of(value)?],
        "isrc" => {
            let isrc = value.replace('-', "").to_uppercase();
            let body = h.mb(&format!("/isrc/{isrc}"), &[])?;
            array(&body, "recordings")
                .iter()
                .filter_map(|r| map::uuid(r["id"].as_str()?))
                .collect()
        }
        _ => return Err(ProviderError::NotFound),
    };
    let mut out: Vec<String> = vec![];
    for rec in recordings {
        for p in 0..MAX_RELEASE_PAGES {
            let body = h.mb(
                "/release",
                &[
                    ("recording", rec.clone()),
                    ("inc", "release-groups".to_owned()),
                    ("limit", PAGE.to_string()),
                    ("offset", (p * PAGE).to_string()),
                ],
            )?;
            let page = array(&body, "releases");
            out.extend(page.iter().filter_map(|r| map::uuid(r["id"].as_str()?)));
            let total = body["release-count"].as_u64().unwrap_or(0);
            if page.is_empty() || u64::from((p + 1) * PAGE) >= total {
                break;
            }
        }
    }
    let mut seen = HashSet::new();
    out.retain(|id| seen.insert(id.clone()));
    if out.is_empty() {
        return Err(ProviderError::NotFound);
    }
    Ok(out)
}

pub fn find_by(h: &impl Http, provider: &str, value: &str) -> R<Option<String>> {
    match provider {
        "spotify" => by_url(h, &format!("https://open.spotify.com/album/{value}")),
        "deezer" => by_url(h, &format!("https://www.deezer.com/album/{value}")),
        "isrc" => by_isrc(h, &value.replace('-', "").to_uppercase()),
        "barcode" => by_barcode(h, value),
        _ => Ok(None),
    }
}
