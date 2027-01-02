//! `ImportCompleted`, `FollowTransfers`, `CleanStalled`, `CleanSeeded` and the queue snapshot they report to the core.

use crate::alerts;
use crate::client::{self, Torrent, TorrentFile};
use crate::config;
use crate::db::{
    DownloadClientRow, HistoryRow, blocklist, clients, core_refs, history, indexer_stats, indexers,
    publishing, release_refs, reports, stalled,
};
use crate::error::{Error, R};
use crate::grab::{
    comic_item, coverage_columns, family_of, family_str, group_item_ids, identify, title_formats,
};
use crate::util::{decode_html_entities, js_number, now_ms, parse_date_ms};
use fliks_plugin_sdk::bindings::fliks::plugin::types::{
    AcquisitionEvent, Failed, Family, GrabMethod, Imported, IngestOrigin, IngestRequest,
    IngestResult, QueueEntry, QueueState, RefusalClass, ResolveQuery, SkipReason, StalledRemoved,
    TransferMode, UnitRef, WantDecision,
};
use fliks_plugin_sdk::host;
use regex::Regex;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// The host's own formats (`domain::media`): the ingest refuses any other path.
const VIDEO_EXTS: [&str; 14] = [
    ".mkv", ".mp4", ".avi", ".mov", ".ts", ".m2ts", ".wmv", ".flv", ".webm", ".m4v", ".mpg",
    ".mpeg", ".ogm", ".mts",
];
pub const AUDIO_EXTS: [&str; 7] = [".m4b", ".m4a", ".mp3", ".flac", ".ogg", ".opus", ".aac"];
/// An album's tracks: the books' audio plus the lossless and uncompressed containers (`domain::media`).
pub const MUSIC_EXTS: [&str; 13] = [
    ".m4b", ".m4a", ".mp3", ".flac", ".ogg", ".opus", ".aac", ".wav", ".aiff", ".aif", ".ape",
    ".wv", ".dsf",
];
pub const COMIC_EXTS: [&str; 4] = [".cbz", ".cbr", ".cb7", ".pdf"];
pub const TEXT_EXTS: [&str; 6] = [".epub", ".pdf", ".azw3", ".mobi", ".fb2", ".cbz"];
/// Media the ingest refuses: a torrent holding them is never taken for a dud.
const REFUSED_MEDIA_EXTS: [&str; 8] = [
    ".oga", ".wma", ".wav", ".azw", ".djvu", ".kfx", ".cbr", ".cb7",
];
const ORPHAN_GRACE_MS: i64 = 5 * 60_000;
const ORPHAN_STATUS_MESSAGE: &str = "Torrent no longer present in download client";
const RESOLVE_BATCH: usize = 50;
/// Ingest takes up to 30 min: no new import starts with less left to state its end.
const IMPORT_MIN_LEFT: Duration = Duration::from_secs(32 * 60);

/// Unknown torrents are looked up this often, and an import that could not run is tried again after as long.
const SLOW_ROUND: Duration = Duration::from_secs(55);
static LAST_MATCH: Mutex<Option<Instant>> = Mutex::new(None);

/// Whether unknown torrents are due for a lookup; true at most once per `SLOW_ROUND`.
fn match_due() -> bool {
    let Ok(mut last) = LAST_MATCH.lock() else {
        return true;
    };
    let due = last.is_none_or(|t| t.elapsed() >= SLOW_ROUND);
    if due {
        *last = Some(Instant::now());
    }
    due
}

/// Log dedupe across ticks of a job instance; a re-created instance logs the line again.
static UNIDENTIFIED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static UNTRACKED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static STALL_SKIP: Mutex<Option<String>> = Mutex::new(None);

fn seen(set: &Mutex<Option<HashSet<String>>>, key: &str) -> bool {
    set.lock()
        .ok()
        .and_then(|s| s.as_ref().map(|s| s.contains(key)))
        .unwrap_or(false)
}

fn remember(set: &Mutex<Option<HashSet<String>>>, keys: HashSet<String>) {
    if let Ok(mut s) = set.lock() {
        *s = Some(keys);
    }
}

fn stall_skip(reason: Option<&str>) {
    let Ok(mut last) = STALL_SKIP.lock() else {
        return;
    };
    if let Some(r) = reason.filter(|r| last.as_deref() != Some(*r)) {
        info!("StalledCleanup: skipped, {r}");
    }
    *last = reason.map(str::to_owned);
}

pub struct Held {
    pub client_id: i64,
    pub t: Torrent,
}

/// Every enabled client's torrents, and the clients that did not answer.
pub fn fetch_all() -> R<(Vec<Held>, Vec<i64>)> {
    let mut out = vec![];
    let mut silent = vec![];
    for c in clients::list_enabled()?
        .into_iter()
        .filter(client::supports)
    {
        let (ok, ts) = client::torrents(&c);
        if !ok {
            silent.push(c.id);
        }
        out.extend(ts.into_iter().map(|t| Held { client_id: c.id, t }));
    }
    Ok((out, silent))
}

// --- matching torrents to history rows -------------------------------------------------------

static NAME_SEP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[._\s]+").unwrap());
static DOT_TORRENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\.torrent$").unwrap());

/// Entities decoded, `.torrent` dropped, separators collapsed, lowercased.
pub fn normalise_name(raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let s = decode_html_entities(raw);
    let s = DOT_TORRENT.replace(&s, "");
    NAME_SEP.replace_all(&s, " ").trim().to_lowercase()
}

fn authority(h: &HistoryRow) -> i32 {
    (if h.media_id.is_some_and(|m| m != 0) {
        2
    } else {
        0
    }) + i32::from(h.is_live())
}

pub fn outranks(candidate: &HistoryRow, current: &HistoryRow) -> bool {
    let d = authority(candidate) - authority(current);
    d > 0 || (d == 0 && candidate.id > current.id)
}

fn best<'a>(rows: impl Iterator<Item = &'a HistoryRow>) -> Option<&'a HistoryRow> {
    rows.fold(None, |b: Option<&HistoryRow>, h| match b {
        Some(b) if !outranks(h, b) => Some(b),
        _ => Some(h),
    })
}

/// Hash, then exact normalised name, then a unique prefix overlap; several prefixes abort.
pub fn find_match<'a>(
    hash: &str,
    name: &str,
    rows: &'a [HistoryRow],
) -> Option<(&'a HistoryRow, bool)> {
    let hash = hash.to_lowercase();
    if !hash.is_empty()
        && let Some(h) = best(rows.iter().filter(|h| {
            h.torrent_hash
                .as_ref()
                .is_some_and(|t| t.to_lowercase() == hash)
        }))
    {
        return Some((h, true));
    }
    let name = normalise_name(name);
    let titles: Vec<String> = rows
        .iter()
        .map(|h| normalise_name(&h.source_title))
        .collect();
    if let Some(h) = best(
        rows.iter()
            .zip(&titles)
            .filter(|(_, t)| **t == name)
            .map(|(h, _)| h),
    ) {
        return Some((h, false));
    }
    let prefix: Vec<&HistoryRow> = rows
        .iter()
        .zip(&titles)
        .filter(|(_, t)| !t.is_empty() && (name.starts_with(t.as_str()) || t.starts_with(&name)))
        .map(|(h, _)| h)
        .collect();
    match prefix.len() {
        1 => Some((prefix[0], false)),
        0 => None,
        n => {
            warn!(
                "TorrentHistoryMatcher: {n} histories with prefix overlap on \"{name}\" — skipped"
            );
            None
        }
    }
}

/// Match, and persist the hash on a row matched by name.
fn match_and_heal(t: &Torrent, rows: &mut [HistoryRow]) -> R<Option<HistoryRow>> {
    let Some((h, by_hash)) = find_match(&t.hash, &t.name, rows) else {
        return Ok(None);
    };
    let id = h.id;
    let row = rows
        .iter_mut()
        .find(|r| r.id == id)
        .expect("the matched row");
    if !by_hash && !t.hash.is_empty() && row.torrent_hash.as_deref().is_none_or(str::is_empty) {
        history::update_hash(id, &t.hash.to_lowercase())?;
        row.torrent_hash = Some(t.hash.to_lowercase());
    }
    Ok(Some(row.clone()))
}

// --- progress ------------------------------------------------------------------------------

fn queue_state(s: &str) -> QueueState {
    match s {
        "queued" => QueueState::Queued,
        "stalled" => QueueState::Stalled,
        "paused" => QueueState::Paused,
        "importing" => QueueState::Importing,
        _ => QueueState::Active,
    }
}

/// The unit behind each row's ids, batched within `media.resolve`'s bound.
fn row_units(rows: &[&HistoryRow]) -> HashMap<i64, UnitRef> {
    let mut out = HashMap::new();
    let groups: Vec<u32> = dedup(
        rows.iter()
            .filter(|r| r.item_id.is_none())
            .filter_map(|r| r.season_id)
            .map(|i| i as u32),
    );
    let items: Vec<u32> = dedup(rows.iter().filter_map(|r| r.item_id).map(|i| i as u32));
    let mut i = 0;
    while i < groups.len().max(items.len()) {
        let q = ResolveQuery {
            media_ids: vec![],
            group_ids: groups.iter().skip(i).take(RESOLVE_BATCH).copied().collect(),
            item_ids: items.iter().skip(i).take(RESOLVE_BATCH).copied().collect(),
        };
        i += RESOLVE_BATCH;
        let resolved: HashMap<String, _> = match host::media_resolve(&q) {
            Ok(r) => r.into_iter().collect(),
            Err(e) => {
                warn!("Import: scope resolve failed: {}", e.message);
                continue;
            }
        };
        for r in rows {
            let key = match (r.item_id, r.season_id) {
                (Some(i), _) => format!("item:{i}"),
                (None, Some(g)) => format!("group:{g}"),
                _ => continue,
            };
            if let Some(unit) = resolved.get(&key).and_then(|hit| hit.unit.clone()) {
                out.insert(r.id, unit);
            }
        }
    }
    out
}

fn dedup(it: impl Iterator<Item = u32>) -> Vec<u32> {
    let mut seen = HashSet::new();
    it.filter(|x| seen.insert(*x)).collect()
}

/// How long a finished row stays in the snapshot; the core closes it once, however often it is listed.
const FINISHED_WINDOW_MIN: i64 = 10;
/// A row retired on purpose leaves no history entry: the core records it as removed.
const WITHDRAWN: [&str; 2] = [
    "download.queue.removed_by_user",
    "download.queue.retired_unverifiable",
];

fn method_of(s: &str) -> GrabMethod {
    match s {
        "manual" => GrabMethod::Manual,
        "rss" => GrabMethod::Rss,
        _ => GrabMethod::Auto,
    }
}

/// The core's id of a transfer: the row id plus its creation time, so a reinstall that restarts ids
/// never reuses one.
pub fn queue_ref(row: &HistoryRow) -> String {
    let stamp: String = row
        .created_at
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    format!("{}-{stamp}", row.id)
}

/// Matches the client's torrents to the rows now and returns the row as it stands after.
pub fn match_now(row: HistoryRow) -> R<HistoryRow> {
    let (all, _) = fetch_all()?;
    let mut rows = history::by_statuses(&["grabbed"])?;
    for h in &all {
        match_and_heal(&h.t, &mut rows)?;
    }
    Ok(history::find(row.id)?.unwrap_or(row))
}

/// The core refuses a field outside 1-500 characters and then the whole snapshot.
fn clamp(s: &str, fallback: &str) -> String {
    let s: String = s.trim().chars().take(500).collect();
    if s.is_empty() { fallback.into() } else { s }
}

fn queue_entry(
    row: &HistoryRow,
    unit: Option<UnitRef>,
    names: &HashMap<i64, String>,
    state: QueueState,
    t: Option<&Torrent>,
) -> Option<QueueEntry> {
    let finished = matches!(state, QueueState::Imported | QueueState::Failed);
    Some(QueueEntry {
        ref_: queue_ref(row),
        media_id: u32::try_from(row.media_id.filter(|m| *m != 0)?).ok()?,
        unit,
        source_id: row.indexer_id.map_or_else(|| "0".into(), |i| i.to_string()),
        source_name: clamp(
            row.indexer_id
                .and_then(|i| names.get(&i))
                .map_or("", String::as_str),
            "Download",
        ),
        title: clamp(&row.source_title, "Untitled"),
        quality: clamp(&row.quality, "Unknown"),
        method: method_of(&row.grab_source),
        info_url: row.info_url.clone(),
        state,
        progress: if finished || matches!(state, QueueState::ImportFailed | QueueState::Importing) {
            1.0
        } else {
            t.map_or(0.0, |t| t.progress)
        },
        size_bytes: t
            .map(|t| t.size)
            .or(row.size)
            .and_then(|n| u64::try_from(n).ok())
            .filter(|n| *n > 0),
        bytes_per_second: t.map(|t| t.dlspeed),
        eta_seconds: t.and_then(|t| (t.eta > 0.0 && t.eta < 8_640_000.0).then_some(t.eta)),
        error: matches!(state, QueueState::ImportFailed | QueueState::Failed)
            .then(|| row.status_message.as_deref().map(|m| clamp(m, "Failed")))
            .flatten(),
    })
}

/// The plugin's transfers: every open row with what its client reports (stalled when the client does
/// not list it), and the rows that finished lately.
fn build_queue(all: &[Held]) -> R<Vec<QueueEntry>> {
    let mut rows = history::by_statuses(&history::OPEN)?;
    let mut live: HashMap<i64, &Torrent> = HashMap::new();
    for h in all {
        if let Some(row) = match_and_heal(&h.t, &mut rows)? {
            live.insert(row.id, &h.t);
        }
    }
    let finished = history::recent_terminal(FINISHED_WINDOW_MIN)?;
    let listed: Vec<&HistoryRow> = rows
        .iter()
        .chain(finished.iter())
        .filter(|r| r.media_id.is_some_and(|m| m != 0))
        .collect();
    let units = row_units(&listed);
    let names: HashMap<i64, String> = indexers::list_all()?
        .into_iter()
        .map(|ix| (ix.id, ix.name))
        .collect();
    let mut out = vec![];
    for row in &rows {
        let t = live.get(&row.id).copied();
        let state = match row.status.as_str() {
            "importing" => QueueState::Importing,
            "import_failed" => QueueState::ImportFailed,
            // Downloaded: its import is next. One put off (its message says why) can still be replaced.
            _ if t.is_some_and(at_rest) && row.status_message.is_none() => QueueState::Importing,
            _ if t.is_some() => queue_state(client::progress_state(&t.expect("live").state)),
            // Never reached a client: that is what queued means.
            _ if row.torrent_hash.as_deref().is_none_or(str::is_empty) => QueueState::Queued,
            // Its client does not list it (down, or gone): shown until the reconcile retires the row.
            _ => QueueState::Stalled,
        };
        out.extend(queue_entry(
            row,
            units.get(&row.id).cloned(),
            &names,
            state,
            t,
        ));
    }
    for row in &finished {
        let state = if row.status == "completed" {
            QueueState::Imported
        } else if row
            .status_message
            .as_deref()
            .is_some_and(|m| WITHDRAWN.contains(&m))
        {
            continue;
        } else {
            QueueState::Failed
        };
        out.extend(queue_entry(
            row,
            units.get(&row.id).cloned(),
            &names,
            state,
            None,
        ));
    }
    Ok(out)
}

/// States the whole queue to the core; the rows of a client that did not answer stay listed as stalled.
/// One snapshot at a time: an older one landing last would reopen a row that just ended.
fn publish_queue(all: &[Held]) -> R<()> {
    let _turn = publishing::take()?;
    if let Err(e) = host::queue_set(&build_queue(all)?) {
        warn!("Import: queue publish failed: {}", e.message);
    }
    Ok(())
}

/// States the queue as the clients and the rows are now.
pub fn refresh(context: &str) {
    if let Err(e) = fetch_all().and_then(|(all, _)| publish_queue(&all)) {
        warn!("{context}: queue publish failed: {e}");
    }
}

/// Keeps the other transfers moving while `ImportCompleted` is busy with an import.
pub fn follow() -> R<()> {
    if !history::by_statuses(&["importing"])?.is_empty() {
        refresh("Transfers");
    }
    Ok(())
}

pub type Outcome = &'static str;

fn reached(all: &[Held], hash: &str, expect: Outcome) -> bool {
    let Some(h) = all.iter().find(|h| h.t.hash.eq_ignore_ascii_case(hash)) else {
        return true;
    };
    if expect == "absent" {
        return false;
    }
    let paused = client::progress_state(&h.t.state) == "paused";
    if expect == "paused" { paused } else { !paused }
}

/// Waits (up to 4 s) for the client to reflect a control, then states the queue.
pub fn settle_and_publish(row: &HistoryRow, expect: Outcome) -> R<()> {
    let Some(hash) = row.torrent_hash.as_deref() else {
        return fetch_all().and_then(|(all, _)| publish_queue(&all));
    };
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let (all, _) = fetch_all()?;
        if reached(&all, hash, expect) || Instant::now() >= deadline {
            return publish_queue(&all);
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

// --- ImportCompleted ---------------------------------------------------------------------------

fn publish(ev: AcquisitionEvent, what: &str, title: &str) {
    if let Err(e) = host::events_publish(&[ev]) {
        warn!("Import[{title}]: failed to publish {what}: {}", e.message);
    }
}

/// Prunes rows of deleted core ids; true when `h` went with them, which frees its hash for a re-grab.
fn media_gone(h: &HistoryRow) -> bool {
    core_refs::prune()
        .and_then(|()| history::find(h.id))
        .is_ok_and(|r| r.is_none())
}

fn publish_failed(h: &HistoryRow, reason: &str) {
    if let Some(m) = h.media_id {
        let ev = AcquisitionEvent::Failed(Failed {
            media_id: m as u32,
            title: h.source_title.clone(),
            reason: reason.into(),
        });
        publish(ev, "acquisition.failed", &h.source_title);
    }
}

fn publish_queue_changed(context: &str) {
    if let Err(e) = host::events_publish(&[AcquisitionEvent::QueueChanged]) {
        warn!("{context}: queue-changed publish failed: {}", e.message);
    }
}

/// Done downloading and settled in its final path: ready to import.
fn at_rest(t: &Torrent) -> bool {
    (t.progress >= 1.0 && !client::UNSETTLED.contains(&t.state.as_str()))
        || ["seeding", "stalledUP", "stoppedUP"].contains(&t.state.as_str())
}

/// An import that could not run (its message says why) is not tried again on every tick.
fn waits(row: &HistoryRow) -> bool {
    row.status_message.is_some()
        && parse_date_ms(&row.updated_at)
            .is_some_and(|at| now_ms() - at < SLOW_ROUND.as_millis() as i64)
}

pub fn poll() -> R<()> {
    let swept = history::sweep_import_leases()?;
    if swept > 0 {
        warn!("Import: {swept} importing entries outlived their lease — re-armed as grabbed");
    }
    let match_due = match_due();
    if !match_due && history::by_statuses(&["grabbed", "importing"])?.is_empty() {
        return Ok(());
    }
    let enabled: Vec<DownloadClientRow> = clients::list_enabled()?
        .into_iter()
        .filter(client::supports)
        .collect();
    if enabled.is_empty() {
        if match_due {
            warn!("Import: no enabled download client found");
        }
        alerts::report(&[], &[]);
        return publish_queue(&[]);
    }
    let (all, silent) = fetch_all()?;
    alerts::report(&enabled, &silent);
    if match_due {
        auto_match(&all)?;
    }
    let mut grabbed = history::by_statuses(&["grabbed", "failed", "import_failed", "warning"])?;
    let importing = history::by_statuses(&["importing"])?;
    if silent.is_empty() {
        reconcile(&all, &grabbed, &importing)?;
    }
    if let Err(e) = publish_queue(&all) {
        warn!("Import: queue publish failed: {e}");
    }

    let completed: Vec<&Held> = all.iter().filter(|h| at_rest(&h.t)).collect();
    if completed.is_empty() {
        return Ok(());
    }
    let mut imported = 0;
    for held in &completed {
        let Some(row) = match_and_heal(&held.t, &mut grabbed)? else {
            continue;
        };
        // A failed row is re-armed only by the orphan sweep or a manual retry.
        if row.status != "grabbed" && row.status != "warning" {
            continue;
        }
        if waits(&row) {
            continue;
        }
        if crate::net::budget().remaining() < IMPORT_MIN_LEFT {
            info!(
                "Import: too little of the job left to start another ingest, the next tick continues"
            );
            break;
        }
        info!(
            "Import: torrent \"{}\" -> history #{} (mediaId={:?}, status={})",
            held.t.name, row.id, row.media_id, row.status
        );
        let Some(client) = enabled.iter().find(|c| c.id == held.client_id) else {
            let message = "download client for this torrent is no longer enabled";
            warn!("Import: \"{}\" — {message}; will retry", row.source_title);
            history::set_status(&[row.id], "grabbed", Some(message))?;
            continue;
        };
        if !history::mark_importing(row.id)? {
            continue;
        }
        // A retry is stated once it ran: most are put off again at once.
        if row.status_message.is_none() {
            refresh("Import");
        }
        match process_one(&row, &held.t, client) {
            Ok(()) => imported += 1,
            Err(e) if e.is_unknown_outcome() => {
                warn!(
                    "Import: \"{}\" — core did not confirm ({e}); will retry",
                    row.source_title
                );
                history::finish_import(row.id, "grabbed", Some(&e.to_string()))?;
            }
            Err(e) if e.is_not_found() && media_gone(&row) => {
                info!(
                    "Import: \"{}\" — its media was deleted; dropped",
                    row.source_title
                );
            }
            Err(e) => {
                error!("Import: FAILED for \"{}\": {e}", row.source_title);
                history::finish_import(row.id, "import_failed", Some(&e.to_string()))?;
                publish_failed(&row, &e.to_string());
            }
        }
        refresh("Import");
    }
    if imported > 0 {
        info!(
            "Import: processed {imported}/{} completed torrent(s)",
            completed.len()
        );
    }
    Ok(())
}

/// Binds torrents no row claims to the media `releases.match` names.
fn auto_match(all: &[Held]) -> R<()> {
    if all.is_empty() {
        return Ok(());
    }
    let hashes: Vec<String> = all
        .iter()
        .map(|h| h.t.hash.clone())
        .filter(|h| !h.is_empty())
        .collect();
    let mut by_hash: HashMap<String, HistoryRow> = HashMap::new();
    for h in history::find_by_hashes(&hashes)? {
        let Some(key) = h.torrent_hash.as_ref().map(|t| t.to_lowercase()) else {
            continue;
        };
        if by_hash.get(&key).is_none_or(|kept| outranks(&h, kept)) {
            by_hash.insert(key, h);
        }
    }
    let candidates: Vec<&Held> = all
        .iter()
        .filter(|h| !h.t.hash.is_empty())
        .filter(|h| {
            by_hash
                .get(&h.t.hash.to_lowercase())
                .is_none_or(|r| r.media_id.is_none_or(|m| m == 0))
        })
        .collect();
    if candidates.is_empty() {
        remember(&UNIDENTIFIED, HashSet::new());
        return Ok(());
    }
    let linked: HashSet<String> = history::linked_source_titles()?
        .iter()
        .map(|t| normalise_name(t))
        .collect();
    let to_identify: Vec<&Held> = candidates
        .into_iter()
        .filter(|h| !linked.contains(&normalise_name(&h.t.name)))
        .collect();
    if to_identify.is_empty() {
        return Ok(());
    }
    let matches = identify(
        &to_identify
            .iter()
            .map(|h| h.t.name.clone())
            .collect::<Vec<_>>(),
    )?;
    let (mut bound, mut rebound) = (0, 0);
    let mut still = HashSet::new();
    for held in to_identify {
        let hash = held.t.hash.to_lowercase();
        let Some(Some(m)) = matches.get(&held.t.name).map(|m| {
            m.as_ref().filter(|m| {
                !matches!(
                    m.skip,
                    Some(SkipReason::NotAvailable | SkipReason::SceneUnresolved)
                )
            })
        }) else {
            if !seen(&UNIDENTIFIED, &hash) {
                info!(
                    "Auto-match: \"{}\" — releases.match found no media for it",
                    held.t.name
                );
            }
            still.insert(hash);
            continue;
        };
        let comic_item = match (&m.unit, m.season_number) {
            (Some(u), None) if u.number.is_some() => comic_item(m.media_id, u)?,
            _ => None,
        };
        let (group_id, item_id) = match comic_item {
            Some(item) => (None, Some(item)),
            None => group_item_ids(m.media_id, m.season_number, m.episode_number)?,
        };
        let cov = coverage_columns(m.coverage.as_ref());
        match by_hash.get(&hash) {
            Some(row) => {
                history::heal_match(
                    row.id,
                    m.media_id.into(),
                    item_id,
                    group_id,
                    &row.quality,
                    &cov,
                )?;
                rebound += 1;
            }
            None => {
                history::insert_grab(&history::Grab {
                    source_title: decode_html_entities(&held.t.name),
                    quality: "unknown".into(),
                    family: comic_item.map(|_| "image"),
                    language: None,
                    torrent_hash: Some(held.t.hash.clone()).filter(|h| !h.is_empty()),
                    size: Some(held.t.size).filter(|s| *s != 0),
                    info_url: None,
                    grab_source: "manual",
                    media_id: m.media_id.into(),
                    item_id,
                    season_id: group_id,
                    indexer_id: None,
                    download_client_id: Some(held.client_id),
                    coverage: cov,
                })?;
                bound += 1;
            }
        }
    }
    remember(&UNIDENTIFIED, still);
    if bound + rebound > 0 {
        info!("Auto-match: done — {bound} created, {rebound} healed");
    }
    Ok(())
}

fn reconcile(all: &[Held], grabbed: &[HistoryRow], importing: &[HistoryRow]) -> R<()> {
    if grabbed.is_empty() && importing.is_empty() {
        return Ok(());
    }
    let candidates: Vec<HistoryRow> = grabbed.iter().chain(importing).cloned().collect();
    let mut torrent_of: HashMap<i64, &Torrent> = HashMap::new();
    for h in all {
        if let Some((row, _)) = find_match(&h.t.hash, &h.t.name, &candidates) {
            torrent_of.insert(row.id, &h.t);
        }
    }
    let mut changed = false;
    let restarted: Vec<i64> = importing
        .iter()
        .filter(|h| torrent_of.get(&h.id).is_some_and(|t| t.progress < 1.0))
        .map(|h| h.id)
        .collect();
    if !restarted.is_empty() {
        history::set_status(&restarted, "grabbed", None)?;
        changed = true;
        warn!(
            "Import: {} importing entries whose torrent is no longer complete — re-armed as grabbed",
            restarted.len()
        );
    }
    let revived: Vec<i64> = grabbed
        .iter()
        .filter(|h| {
            h.status == "failed"
                && h.status_message.as_deref() == Some(ORPHAN_STATUS_MESSAGE)
                && torrent_of.contains_key(&h.id)
        })
        .map(|h| h.id)
        .collect();
    if !revived.is_empty() {
        history::set_status(&revived, "grabbed", None)?;
        changed = true;
        info!(
            "Import: {} entries reappeared in the download client — cleared the orphan stamp",
            revived.len()
        );
    }
    let cutoff = now_ms() - ORPHAN_GRACE_MS;
    let expired: Vec<i64> = candidates
        .iter()
        .filter(|h| history::OPEN.contains(&h.status.as_str()))
        .filter(|h| {
            !torrent_of.contains_key(&h.id)
                && parse_date_ms(&h.updated_at).is_some_and(|u| u < cutoff)
        })
        .map(|h| h.id)
        .collect();
    if !expired.is_empty() {
        history::set_status(&expired, "failed", Some(ORPHAN_STATUS_MESSAGE))?;
        changed = true;
        warn!(
            "Import: {} grabbed/importing entries lost their torrent for > 5min — marked failed",
            expired.len()
        );
    }
    if changed {
        publish_queue_changed("Import");
    }
    Ok(())
}

/// `path.join` with the separator of `save_path` (a drive letter or `\` means Windows).
pub fn join_path(save_path: &str, name: &str) -> String {
    let windows = save_path.contains('\\') || save_path.as_bytes().get(1) == Some(&b':');
    let sep = if windows { '\\' } else { '/' };
    let name = if windows {
        name.replace('/', "\\")
    } else {
        name.to_owned()
    };
    if save_path.is_empty() {
        return name;
    }
    format!(
        "{}{sep}{}",
        save_path.trim_end_matches(sep),
        name.trim_start_matches(sep)
    )
}

fn ext_of(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    match base.rfind('.') {
        Some(i) if i > 0 => base[i..].to_lowercase(),
        _ => String::new(),
    }
}

pub fn auto_blocklist(h: &HistoryRow, note: &str) {
    let name = h
        .indexer_id
        .and_then(|id| indexers::find(id).ok().flatten())
        .map(|ix| ix.name);
    let _ = blocklist::insert(&blocklist::Entry {
        source_title: &h.source_title,
        quality: Some(&h.quality),
        media_id: h.media_id,
        indexer_id: h.indexer_id,
        indexer_name: name.as_deref(),
        note: Some(note),
    });
}

#[derive(Debug, PartialEq)]
enum Ingested {
    Imported,
    AlreadyPresent,
    NothingPlaced,
    /// Something landed, some files were refused (`file: reason` list): a partial pack.
    Partial(String),
    /// Nothing landed and the release itself is at fault.
    Refused(String),
    /// Nothing landed and core's own state is at fault (a full disk, no free name).
    Library(String),
    /// Nothing landed, only for now (a series' scene mapping is not known yet).
    Retry(String),
}

fn classify(r: &IngestResult) -> Ingested {
    let placed = !r.imported.is_empty() || !r.already_present.is_empty();
    let refused = |c| r.refused.iter().any(|f| f.class == c);
    let names = || {
        let all: Vec<String> = r
            .refused
            .iter()
            .map(|f| format!("{}: {}", f.file, f.reason))
            .collect();
        all.join("; ")
    };
    match (placed, r.refused.is_empty()) {
        (true, true) if r.imported.is_empty() => Ingested::AlreadyPresent,
        (true, true) => Ingested::Imported,
        (true, false) => Ingested::Partial(names()),
        (false, true) => Ingested::NothingPlaced,
        (false, false) if refused(RefusalClass::Release) => Ingested::Refused(names()),
        (false, false) if refused(RefusalClass::Library) => Ingested::Library(names()),
        (false, false) => Ingested::Retry(names()),
    }
}

/// A refused import is retried for `RETRY_LATER_CAP_HOURS`, then failed.
fn retry_later(h: &HistoryRow, why: &str) -> R<()> {
    if history::retry_later_expired(h.id)? {
        let msg = format!(
            "Import failed: still refused after {} hours: {why}",
            history::RETRY_LATER_CAP_HOURS
        );
        error!("Import: FAILED for \"{}\": {msg}", h.source_title);
        history::finish_import(h.id, "import_failed", Some(&msg))?;
        publish_failed(h, &msg);
    } else {
        warn!("Import: \"{}\": {why}; will retry", h.source_title);
        history::finish_import(h.id, "grabbed", Some(why))?;
    }
    Ok(())
}

fn exts_of(f: Family) -> &'static [&'static str] {
    match f {
        Family::Audio => &AUDIO_EXTS,
        Family::Text => &TEXT_EXTS,
        Family::Image => &COMIC_EXTS,
        Family::Video => &VIDEO_EXTS,
    }
}

/// The finished files of `family` the ingest accepts.
fn paths_of(files: &[TorrentFile], save: &str, family: Family) -> Vec<String> {
    files
        .iter()
        .filter(|f| f.progress >= 1.0 && exts_of(family).contains(&ext_of(&f.name).as_str()))
        .map(|f| join_path(save, &f.name))
        .collect()
}

/// Any media file of any family, finished or not, accepted by the ingest or not.
fn holds_media(files: &[TorrentFile]) -> bool {
    files.iter().any(|f| {
        let e = ext_of(&f.name);
        [Family::Video, Family::Audio, Family::Text, Family::Image]
            .into_iter()
            .any(|fam| exts_of(fam).contains(&e.as_str()))
            || MUSIC_EXTS.contains(&e.as_str())
            || REFUSED_MEDIA_EXTS.contains(&e.as_str())
    })
}

/// The language a row was grabbed for, when `family` is the family it was grabbed for.
fn row_language(h: &HistoryRow, family: Family) -> Option<&str> {
    (h.family.as_deref().and_then(family_of) == Some(family))
        .then_some(h.language.as_deref())
        .flatten()
}

/// A family of a torrent to ingest, with the language its want has now.
struct Intake {
    family: Family,
    language: Option<String>,
    paths: Vec<String>,
}

/// Whether a row is an album: its family says audio, then the host says album or book. A row with
/// video ids is never one.
fn is_album(h: &HistoryRow, media: u32) -> R<bool> {
    let family = h.family.as_deref().and_then(family_of);
    if family.is_some_and(|f| f != Family::Audio)
        || (family.is_none() && (h.season_id.is_some() || h.item_id.is_some()))
    {
        return Ok(false);
    }
    Ok(
        host::media_acquisition_context(media, family, None, None, None)?
            .is_some_and(|t| t.kind == "album"),
    )
}

/// Series rows carry their ids; a movie or a book row without a family asks the host once.
fn is_book(h: &HistoryRow, media: u32) -> R<bool> {
    match h.family.as_deref().and_then(family_of) {
        Some(f) => Ok(matches!(f, Family::Text | Family::Audio)),
        None if h.season_id.is_some() || h.item_id.is_some() => Ok(false),
        None => Ok(
            host::media_acquisition_context(media, None, None, None, None)?
                .ok_or_else(|| Error::Other("the host no longer knows this media".into()))?
                .kind
                == "book",
        ),
    }
}

/// The families to ingest from a torrent: a row's own, then every other wished book family the
/// files carry; a row without one takes the first family found. Empty when nothing is ingestable.
fn intake(h: &HistoryRow, media: u32, files: &[TorrentFile], save: &str) -> R<Vec<Intake>> {
    let own = h.family.as_deref().and_then(family_of);
    if own == Some(Family::Image) {
        let paths = paths_of(files, save, Family::Image);
        return Ok(Some(Intake {
            family: Family::Image,
            language: None,
            paths,
        })
        .filter(|i| !i.paths.is_empty())
        .into_iter()
        .collect());
    }
    if is_album(h, media)? {
        if own.is_none() {
            history::set_family(h.id, family_str(Family::Audio))?;
        }
        let paths: Vec<String> = files
            .iter()
            .filter(|f| f.progress >= 1.0 && MUSIC_EXTS.contains(&ext_of(&f.name).as_str()))
            .map(|f| join_path(save, &f.name))
            .collect();
        return Ok(Some(Intake {
            family: Family::Audio,
            language: None,
            paths,
        })
        .filter(|i| !i.paths.is_empty())
        .into_iter()
        .collect());
    }
    let video = !is_book(h, media)?;
    if video {
        let paths = paths_of(files, save, Family::Video);
        let found = Intake {
            family: Family::Video,
            language: None,
            paths,
        };
        return Ok(Some(found)
            .filter(|i| !i.paths.is_empty())
            .into_iter()
            .collect());
    }
    let mut out: Vec<Intake> = vec![];
    for family in own.into_iter().chain([Family::Text, Family::Audio]) {
        let paths = paths_of(files, save, family);
        if paths.is_empty() || out.iter().any(|i| i.family == family) {
            continue;
        }
        let Some(target) = host::media_acquisition_context(
            media,
            Some(family),
            row_language(h, family),
            None,
            None,
        )?
        else {
            continue;
        };
        let missing = target
            .want
            .as_ref()
            .is_none_or(|w| w.decision != WantDecision::Skip);
        let named = title_formats(&h.source_title)
            .iter()
            .any(|(f, _)| *f == family);
        if own == Some(family) || (missing && named) || (own.is_none() && out.is_empty()) {
            out.push(Intake {
                family,
                language: target.language,
                paths,
            });
        }
    }
    if own.is_none()
        && let Some(first) = out.first()
    {
        history::set_family(h.id, family_str(first.family))?;
    }
    Ok(out)
}

const REPORT_LOG_LINES: usize = 50;
const ARCHIVE_EXTS: [&str; 7] = [".rar", ".zip", ".7z", ".tar", ".gz", ".iso", ".par2"];

static SAMPLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(^|[^a-z])sample([^a-z]|$)").unwrap());

/// Why the plugin never offers a torrent file to the ingest: (code, reason).
fn skip_reason(f: &TorrentFile) -> (&'static str, &'static str) {
    let ext = ext_of(&f.name);
    let archive = ARCHIVE_EXTS.contains(&ext.as_str())
        || ext.len() == 4 && ext.starts_with(".r") && ext[2..].bytes().all(|b| b.is_ascii_digit());
    if archive {
        ("archive_not_extracted", "archive not extracted")
    } else if SAMPLE.is_match(&f.name) {
        ("sample", "sample")
    } else if f.progress < 1.0 {
        ("not_downloaded", "not downloaded yet")
    } else if holds_media(std::slice::from_ref(f)) {
        ("not_wished", "not a file this media wishes")
    } else {
        ("not_media", "not a media file")
    }
}

/// Every torrent file as skipped, with its reason; the ingest then upgrades the ones it was given.
fn scan(files: &[TorrentFile], save: &str) -> Report {
    Report {
        files: files
            .iter()
            .map(|f| {
                let (code, reason) = skip_reason(f);
                ReportFile {
                    path: join_path(save, &f.name),
                    size: f.size,
                    verdict: "skipped".into(),
                    code: code.into(),
                    reason: reason.into(),
                }
            })
            .collect(),
        log: vec![],
    }
}

impl Report {
    fn note(&mut self, line: String) {
        self.log.push(line);
    }

    fn mark(&mut self, path: &str, verdict: &str, code: &str, reason: &str) {
        if let Some(f) = self.files.iter_mut().find(|f| f.path == path) {
            f.verdict = verdict.into();
            f.code = code.into();
            f.reason = reason.into();
        }
    }

    /// Records a whole-call refusal of the `sent` paths.
    fn refuse_all(&mut self, sent: &[String], reason: &str) {
        for p in sent {
            self.mark(p, "refused", "host_refused", reason);
        }
    }

    /// Records what the host decided on the `sent` paths of one ingest.
    fn ingested(&mut self, sent: &[String], r: &IngestResult) {
        let placed = !r.imported.is_empty() || !r.already_present.is_empty();
        for p in sent {
            let refusal = r.refused.iter().find(|f| &f.file == p);
            match refusal {
                Some(f) => self.mark(p, "refused", "host_refused", &f.reason),
                None if r.already_present.contains(p) => {
                    self.mark(p, "imported", "imported", "already in the library")
                }
                None if placed => self.mark(p, "imported", "imported", "placed in the library"),
                None => self.mark(
                    p,
                    "skipped",
                    "host_placed_nothing",
                    "the host placed nothing",
                ),
            }
        }
    }
}

use reports::{File as ReportFile, Report};

/// Runs one import and keeps its report for `importReport`, whatever way it ends.
fn process_one(h: &HistoryRow, t: &Torrent, client: &DownloadClientRow) -> R<()> {
    let only = reports::take_only(h.id)?;
    let mut rep = Report::default();
    let out = import(h, t, client, only.as_deref(), &mut rep);
    match (&out, history::find(h.id)) {
        (Err(e), _) => rep.note(format!("Import error: {e}")),
        (_, Ok(Some(row))) => rep.note(match row.status_message {
            Some(m) => format!("Outcome: {}, {m}", row.status),
            None => format!("Outcome: {}", row.status),
        }),
        _ => {}
    }
    let skip = rep.log.len().saturating_sub(REPORT_LOG_LINES);
    rep.log.drain(..skip);
    if let Err(e) = reports::save(h.id, &rep) {
        warn!("Import[{}]: report not saved: {e}", h.source_title);
    }
    out
}

fn import(
    h: &HistoryRow,
    t: &Torrent,
    client: &DownloadClientRow,
    only: Option<&[String]>,
    rep: &mut Report,
) -> R<()> {
    let Some(files) = client::files(client, &t.hash) else {
        let message = format!("could not list files for \"{}\"", t.name);
        warn!("Import[{}]: {message}; will retry", h.source_title);
        return history::finish_import(h.id, "grabbed", Some(&message));
    };
    let Some(media) = h.media_id else {
        return history::finish_import(
            h.id,
            "import_failed",
            Some("Import failed: no media linked to this download"),
        );
    };
    let save = t.save_path.clone().unwrap_or_default();
    *rep = scan(&files, &save);
    let mut plan = intake(h, media as u32, &files, &save)?;
    if let Some(only) = only {
        for it in &mut plan {
            it.paths.retain(|p| only.contains(p));
        }
        plan.retain(|it| !it.paths.is_empty());
        rep.note(format!("Manual import of {} chosen file(s)", only.len()));
        if plan.is_empty() {
            let msg = "Import failed: none of the chosen files can be imported";
            history::finish_import(h.id, "import_failed", Some(msg))?;
            publish_failed(h, msg);
            return Ok(());
        }
    }
    rep.note(format!(
        "Scanned {} file(s), {} offered to the ingest",
        files.len(),
        plan.iter().map(|i| i.paths.len()).sum::<usize>()
    ));
    let what = h.family.as_deref().unwrap_or("media");
    if plan.is_empty() {
        if holds_media(&files) {
            let msg = format!(
                "Import failed: no {what} file this media wishes in the download \"{}\", which holds other media files",
                t.name
            );
            warn!("Import[{}]: {msg}", h.source_title);
            history::finish_import(h.id, "import_failed", Some(&msg))?;
            publish_failed(h, &msg);
            return Ok(());
        }
        let msg = format!(
            "Import failed: no media file in the download \"{}\"",
            t.name
        );
        warn!("Import[{}]: {msg}", h.source_title);
        history::finish_import(h.id, "failed", Some(&msg))?;
        auto_blocklist(h, "Auto-blocklist: no media file in the download");
        if let Err(e) = client::delete(client, &t.hash, h.id) {
            warn!(
                "Import[{}]: failed to remove dud torrent: {e}",
                h.source_title
            );
        }
        publish_failed(h, &msg);
        return Ok(());
    }
    let base = h
        .family
        .as_deref()
        .and_then(family_of)
        .unwrap_or(plan[0].family);
    let (mut files_placed, mut own_placed, mut partial) = (0, false, None);
    for it in plan {
        let family = it.family;
        let sent = it.paths.clone();
        let result = match host::library_ingest_from(
            &IngestRequest {
                media_id: media as u32,
                family,
                language: it.language,
                paths: it.paths,
                transfer: TransferMode::Link,
                fallback_quality: None,
                source_label: h.source_title.clone(),
            },
            &IngestOrigin {
                ref_: Some(h.id.to_string()),
                client: Some(client.implementation.clone()),
                client_item_id: Some(t.hash.clone()),
                extra: Vec::new(),
            },
        ) {
            Ok(r) => r,
            Err(e) if Error::from(e.clone()).is_unknown_outcome() => return Err(e.into()),
            Err(e) if family != base && !Error::from(e.clone()).is_unknown_outcome() => {
                warn!(
                    "Import[{}]: the {} ingest failed: {e}",
                    h.source_title,
                    family_str(family)
                );
                rep.refuse_all(&sent, &Error::from(e.clone()).to_string());
                continue;
            }
            Err(e) => {
                rep.refuse_all(&sent, &Error::from(e.clone()).to_string());
                return Err(e.into());
            }
        };
        rep.ingested(&sent, &result);
        rep.note(format!(
            "{} ingest: {} imported, {} already present, {} refused",
            family_str(family),
            result.imported.len(),
            result.already_present.len(),
            result.refused.len()
        ));
        let ingested = classify(&result);
        let own = family == base;
        match &ingested {
            Ingested::Refused(m) if own && only.is_some() => {
                let msg = format!("Import refused: {m}");
                history::finish_import(h.id, "import_failed", Some(&msg))?;
                publish_failed(h, &msg);
                return Ok(());
            }
            Ingested::Refused(m) if own => {
                let msg = format!("Import refused: {m}");
                error!("Import[{}]: {msg}", h.source_title);
                auto_blocklist(h, &format!("Auto-blocklist: {msg}"));
                history::finish_import(h.id, "failed", Some(&msg))?;
                publish_failed(h, &msg);
                return Ok(());
            }
            Ingested::Library(m) if own => {
                let msg = format!("Import failed: {m}");
                error!("Import[{}]: {msg}", h.source_title);
                history::finish_import(h.id, "import_failed", Some(&msg))?;
                publish_failed(h, &msg);
                return Ok(());
            }
            Ingested::Retry(m) if own => return retry_later(h, m),
            Ingested::Partial(m) if own => partial = Some(m.clone()),
            Ingested::Refused(m) | Ingested::Library(m) | Ingested::Retry(m) => {
                warn!(
                    "Import[{}]: the {} ingest was refused: {m}",
                    h.source_title,
                    family_str(family)
                );
                continue;
            }
            Ingested::Partial(m) => warn!(
                "Import[{}]: the {} ingest refused some files: {m}",
                h.source_title,
                family_str(family)
            ),
            _ => {}
        }
        if family == Family::Image
            && let Some(item) = h.item_id
            && !result
                .imported
                .iter()
                .any(|f| f.item_ids.contains(&(item as u32)))
            && !result.imported.is_empty()
        {
            let msg = format!(
                "Import failed: \"{}\" did not land in the issue it was grabbed for",
                h.source_title
            );
            warn!("Import[{}]: {msg}", h.source_title);
            history::finish_import(h.id, "failed", Some(&msg))?;
            auto_blocklist(
                h,
                "Auto-blocklist: the file names another issue than the one wanted",
            );
            publish_failed(h, &msg);
            return Ok(());
        }
        if ingested == Ingested::NothingPlaced {
            warn!(
                "Import[{}]: no {} file could be placed under the library root",
                h.source_title,
                family_str(family)
            );
            continue;
        }
        if own {
            own_placed = true;
        }
        files_placed += result.imported.len();
        let quality = match (own, result.imported.first()) {
            (false, Some(f)) => f.quality.clone(),
            _ => h.quality.clone(),
        };
        publish(
            AcquisitionEvent::Imported(Imported {
                media_id: media as u32,
                family,
                unit: result.unit,
                quality,
                source_title: h.source_title.clone(),
            }),
            "acquisition.imported",
            &h.source_title,
        );
    }
    if !own_placed {
        let msg = format!(
            "Import failed: no file could be placed under the library root for \"{}\"",
            t.name
        );
        error!("Import[{}]: {msg}", h.source_title);
        history::finish_import(h.id, "import_failed", Some(&msg))?;
        publish_failed(h, &msg);
        return Ok(());
    }
    if let Some(m) = partial {
        let msg = format!("Import failed: some files were refused: {m}");
        error!("Import[{}]: {msg}", h.source_title);
        history::finish_import(h.id, "import_failed", Some(&msg))?;
        publish_failed(h, &msg);
        return Ok(());
    }
    history::finish_import(h.id, "completed", None)?;
    info!(
        "Import[{}]: completed successfully ({files_placed} file(s))",
        h.source_title
    );
    Ok(())
}

// --- CleanStalled ------------------------------------------------------------------------------

/// Drops rows whose core ids are gone, then removes stalled downloads and publishes `stalled-removed` for each.
pub fn clean_stalled() -> R<()> {
    let mut removed = vec![];
    let done = remove_stalled(&mut removed);
    if removed.is_empty() {
        return done;
    }
    // The queue first: the event starts a new search, which an open row would block as in flight.
    refresh("StalledCleanup");
    if let Err(e) = host::events_publish(&removed) {
        warn!(
            "StalledCleanup: failed to publish acquisition.stalled.removed: {}",
            e.message
        );
    }
    done
}

fn remove_stalled(removed: &mut Vec<AcquisitionEvent>) -> R<()> {
    if let Err(e) = core_refs::prune() {
        warn!("CleanStalled: pruning rows of deleted core ids failed: {e}");
    }
    let Some(cfg) = config::stall().map_err(crate::error::Error::Other)? else {
        stall_skip(Some("off, the number of checks before cleanup is not set"));
        return Ok(());
    };
    let window = (cfg.samples + 1) as f64 * cfg.interval_minutes as f64 * 60.0;
    stalled::prune_older_than_secs(window.max(86_400.0))?;
    let enabled: Vec<DownloadClientRow> = clients::list_enabled()?
        .into_iter()
        .filter(client::supports)
        .collect();
    if enabled.is_empty() {
        stall_skip(Some("no enabled download client supports it"));
        return Ok(());
    }
    stall_skip(None);
    let mut untracked = HashSet::new();
    let mut rows = history::by_statuses(&["grabbed", "failed", "warning", "importing"])?;
    let now = now_ms();
    for client in &enabled {
        let (ok, torrents) = client::torrents(client);
        if !ok {
            continue;
        }
        for t in torrents.iter().filter(|t| {
            t.progress < 1.0
                && !t.hash.is_empty()
                && client::STALL_ELIGIBLE.contains(&t.state.as_str())
        }) {
            let Some(row) = match_and_heal(t, &mut rows)? else {
                if !seen(&UNTRACKED, &t.hash) {
                    info!(
                        "StalledCleanup: \"{}\" is not a download this plugin grabbed, ignored",
                        t.name
                    );
                }
                untracked.insert(t.hash.clone());
                continue;
            };
            if !is_stalled(t, &cfg, now)? {
                continue;
            }
            warn!(
                "StalledCleanup: \"{}\" stalled (under {} KiB/s for {} checks, interval={}m)",
                t.name,
                cfg.min_bytes_per_second / 1024.0,
                cfg.samples,
                cfg.interval_minutes
            );
            // A torrent that stays keeps its samples: its next row is judged on the next check.
            match client::delete(client, &t.hash, row.id) {
                Ok(true) => stalled::delete_by_hash(&t.hash)?,
                Ok(false) => {}
                Err(e) => {
                    error!("StalledCleanup: failed to delete \"{}\": {e}", t.name);
                    continue;
                }
            }
            auto_blocklist(&row, "Auto-blocklist: stalled torrent");
            history::mark_failed(row.id, "Stalled — removed by stalled-download cleanup")?;
            removed.push(AcquisitionEvent::StalledRemoved(StalledRemoved {
                media_id: row.media_id.map(|m| m as u32),
                title: row.source_title.clone(),
            }));
        }
    }
    remember(&UNTRACKED, untracked);
    Ok(())
}

fn is_stalled(t: &Torrent, cfg: &config::Stall, now: i64) -> R<bool> {
    let latest = stalled::recent(&t.hash, 1)?;
    let due = latest
        .first()
        .and_then(|l| parse_date_ms(&l.checked_at))
        .is_none_or(|at| now - at >= cfg.interval_minutes * 60_000);
    if due {
        stalled::insert(&t.hash, t.downloaded)?;
    }
    let recent = stalled::recent(&t.hash, cfg.samples)?;
    if (recent.len() as i64) < cfg.samples {
        return Ok(false);
    }
    let samples: Vec<(i64, i64)> = recent
        .iter()
        .map(|r| {
            (
                r.downloaded_bytes,
                parse_date_ms(&r.checked_at).unwrap_or(0),
            )
        })
        .collect();
    Ok(client::stalled_strikes(&samples, cfg.min_bytes_per_second) >= cfg.samples)
}

// --- CleanSeeded -------------------------------------------------------------------------------

/// Empty keeps seeding; an unknown completion time is judged on ratio alone.
pub fn seed_reason(t: &Torrent, settings: &crate::util::Settings, now_s: f64) -> String {
    let retention = settings
        .get("maxRetentionDays")
        .filter(|v| !v.is_null())
        .map(|v| js_number(Some(v)));
    let done = t.completion_on.unwrap_or(0.0);
    if let Some(days) = retention.filter(|d| *d > 0.0)
        && done > 0.0
    {
        let age = (now_s - done) / 86_400.0;
        if age >= days {
            return format!("retention {}d >= {}d", age.round(), fmt_js(days));
        }
    }
    let target = settings
        .get("seedRatio")
        .filter(|v| !v.is_null())
        .map_or(1.0, |v| js_number(Some(v)));
    if t.ratio >= target {
        return format!("ratio {:.2} >= {}", t.ratio, fmt_js(target));
    }
    String::new()
}

fn fmt_js(f: f64) -> String {
    match crate::util::num(f) {
        Value::Number(n) => n.to_string(),
        _ => f.to_string(),
    }
}

/// Whether a torrent of a book still holds finished files of another wished, missing family;
/// when that cannot be told, it does.
fn holds_unimported(row: &HistoryRow, client: &DownloadClientRow, t: &Torrent) -> bool {
    let Some(media) = row.media_id else {
        return false;
    };
    if !is_book(row, media as u32).unwrap_or(true) {
        return false;
    }
    let Some(files) = client::files(client, &t.hash) else {
        return true;
    };
    let save = t.save_path.clone().unwrap_or_default();
    [Family::Text, Family::Audio]
        .into_iter()
        .filter(|f| !paths_of(&files, &save, *f).is_empty())
        .any(|f| {
            match host::media_acquisition_context(
                media as u32,
                Some(f),
                row_language(row, f),
                None,
                None,
            ) {
                Ok(target) => target
                    .and_then(|t| t.want)
                    .is_some_and(|w| w.decision != WantDecision::Skip),
                Err(_) => true,
            }
        })
}

pub fn clean_seeded() -> R<()> {
    indexer_stats::prune()?;
    release_refs::prune()?;
    let enabled: Vec<DownloadClientRow> = clients::list_enabled()?
        .into_iter()
        .filter(client::supports)
        .collect();
    if enabled.is_empty() {
        return Ok(());
    }
    let mut held: Vec<(&DownloadClientRow, Torrent)> = vec![];
    for c in &enabled {
        let (ok, ts) = client::torrents(c);
        if ok {
            held.extend(ts.into_iter().map(|t| (c, t)));
        }
    }
    if held.is_empty() {
        return Ok(());
    }
    let hashes: Vec<String> = held.iter().map(|(_, t)| t.hash.to_lowercase()).collect();
    let completed = history::completed_by_hashes(&hashes)?;
    if completed.is_empty() {
        return Ok(());
    }
    let all = indexers::list_all()?;
    let now_s = now_ms() as f64 / 1000.0;
    let mut deleted = false;
    for row in &completed {
        let Some(hash) = row.torrent_hash.as_ref().map(|h| h.to_lowercase()) else {
            continue;
        };
        let Some((client, t)) = held
            .iter()
            .rev()
            .find(|(_, t)| t.hash.to_lowercase() == hash)
        else {
            continue;
        };
        let settings = row
            .indexer_id
            .filter(|i| *i != 0)
            .and_then(|id| all.iter().find(|ix| ix.id == id))
            .map(|ix| ix.settings.clone())
            .unwrap_or_default();
        let reason = seed_reason(t, &settings, now_s);
        if reason.is_empty() {
            continue;
        }
        // Retention bounds the keep; only a ratio is overridden.
        if !reason.starts_with("retention") && holds_unimported(row, client, t) {
            info!(
                "SeedCleanup: keeping \"{}\" ({reason}), it holds files of a wished family not yet imported",
                t.name
            );
            continue;
        }
        info!("SeedCleanup: removing \"{}\" ({reason})", t.name);
        match client::delete(client, &t.hash, row.id) {
            Ok(gone) => deleted |= gone,
            Err(e) => error!("SeedCleanup: failed to delete \"{}\": {e}", t.name),
        }
    }
    if deleted {
        host::events_publish(&[AcquisitionEvent::QueueChanged])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;
    use fliks_plugin_sdk::bindings::fliks::plugin::types::{ImportedFile, Refusal};
    use serde_json::json;

    #[test]
    fn a_torrent_still_moving_or_in_error_is_not_imported() {
        let at = |progress, state: &str| {
            at_rest(&Torrent {
                progress,
                state: state.into(),
                ..Torrent::default()
            })
        };
        for state in ["moving", "missingFiles", "error", "metaDL"] {
            assert!(!at(1.0, state), "{state}");
        }
        assert!(at(1.0, "uploading") && at(1.0, "checkingUP"));
        assert!(at(0.5, "seeding") && !at(0.5, "downloading"));
    }

    #[test]
    fn a_report_says_why_each_file_was_or_was_not_imported() {
        let f = |name: &str, progress: f64| TorrentFile {
            name: name.into(),
            progress,
            size: 10,
        };
        let files = [
            f("a/Movie.mkv", 1.0),
            f("a/Sample/movie-sample.mkv", 1.0),
            f("a/movie.r01", 1.0),
            f("a/movie.nfo", 1.0),
            f("a/Late.mkv", 0.5),
            f("a/Song.flac", 1.0),
        ];
        let mut rep = scan(&files, "/dl");
        let codes: Vec<&str> = rep.files.iter().map(|f| f.code.as_str()).collect();
        assert_eq!(
            codes,
            [
                "not_wished",
                "sample",
                "archive_not_extracted",
                "not_media",
                "not_downloaded",
                "not_wished"
            ]
        );
        let sent = vec!["/dl/a/Movie.mkv".to_owned(), "/dl/a/Late.mkv".to_owned()];
        let result = IngestResult {
            imported: vec![],
            already_present: vec![],
            refused: vec![Refusal {
                file: "/dl/a/Movie.mkv".into(),
                class: RefusalClass::Release,
                reason: "below the minimum size".into(),
            }],
            unit: None,
        };
        rep.ingested(&sent, &result);
        let of = |p: &str| rep.files.iter().find(|f| f.path == p).unwrap();
        assert_eq!(
            (
                of("/dl/a/Movie.mkv").verdict.as_str(),
                of("/dl/a/Movie.mkv").reason.as_str()
            ),
            ("refused", "below the minimum size")
        );
        assert_eq!(of("/dl/a/Late.mkv").verdict, "skipped");
        assert_eq!(of("/dl/a/movie.r01").verdict, "skipped");
    }

    #[test]
    fn an_ingest_is_classified_by_what_it_placed() {
        let file = ImportedFile {
            media_file_id: 1,
            relative_path: "a.mkv".into(),
            quality: "HD".into(),
            edition_id: 1,
            item_ids: vec![],
        };
        let result =
            |imported: Vec<ImportedFile>, present: Vec<&str>, refused: Vec<Refusal>| IngestResult {
                imported,
                already_present: present.into_iter().map(str::to_owned).collect(),
                refused,
                unit: None,
            };
        let refusal = |class| Refusal {
            file: "b.mkv".into(),
            class,
            reason: "why".into(),
        };
        let class = |class| classify(&result(vec![], vec![], vec![refusal(class)]));
        assert_eq!(
            classify(&result(vec![file.clone()], vec![], vec![])),
            Ingested::Imported
        );
        assert_eq!(
            classify(&result(vec![file.clone()], vec!["b.mkv"], vec![])),
            Ingested::Imported
        );
        assert_eq!(
            classify(&result(vec![], vec!["b.mkv"], vec![])),
            Ingested::AlreadyPresent
        );
        assert_eq!(
            classify(&result(vec![], vec![], vec![])),
            Ingested::NothingPlaced
        );
        // A partial pack is never a completed or a blocklisted one, whatever the class.
        for c in [
            RefusalClass::Release,
            RefusalClass::Library,
            RefusalClass::Retry,
        ] {
            let partial = Ingested::Partial("b.mkv: why".into());
            assert_eq!(
                classify(&result(vec![file.clone()], vec![], vec![refusal(c)])),
                partial
            );
            assert_eq!(
                classify(&result(vec![], vec!["a.mkv"], vec![refusal(c)])),
                partial
            );
        }
        assert_eq!(
            class(RefusalClass::Release),
            Ingested::Refused("b.mkv: why".into())
        );
        assert_eq!(
            class(RefusalClass::Library),
            Ingested::Library("b.mkv: why".into())
        );
        assert_eq!(
            class(RefusalClass::Retry),
            Ingested::Retry("b.mkv: why".into())
        );
        let mixed = result(
            vec![],
            vec![],
            vec![refusal(RefusalClass::Retry), refusal(RefusalClass::Library)],
        );
        assert_eq!(
            classify(&mixed),
            Ingested::Library("b.mkv: why; b.mkv: why".into())
        );
        let mixed = result(
            vec![],
            vec![],
            vec![
                refusal(RefusalClass::Library),
                refusal(RefusalClass::Release),
            ],
        );
        assert!(matches!(classify(&mixed), Ingested::Refused(_)));
    }

    #[test]
    fn only_a_host_timeout_leaves_the_outcome_unknown() {
        let host = |code: &str| {
            Error::from(fliks_plugin_sdk::host::HostError {
                code: code.into(),
                message: "m".into(),
            })
        };
        assert!(host("ERR_TIMEOUT").is_unknown_outcome());
        assert!(!host("ERR").is_unknown_outcome());
        assert!(!host("ERR_DENIED").is_unknown_outcome());
        assert!(!Error::Other("ERR_TIMEOUT".into()).is_unknown_outcome());
    }

    #[test]
    fn joins_paths_with_the_save_path_flavour() {
        assert_eq!(join_path("/downloads/", "a/b.mkv"), "/downloads/a/b.mkv");
        assert_eq!(join_path("D:\\dl", "a/b.mkv"), "D:\\dl\\a\\b.mkv");
        assert_eq!(join_path("", "b.mkv"), "b.mkv");
        assert_eq!(ext_of("dir/Show.S01E01.MKV"), ".mkv");
        assert_eq!(ext_of(".hidden"), "");
    }

    #[test]
    fn seeding_rules() {
        let t = Torrent {
            ratio: 1.5,
            completion_on: Some(1_000.0),
            ..Default::default()
        };
        let s = |v: Value| v.as_object().unwrap().clone();
        assert_eq!(seed_reason(&t, &s(json!({})), 2_000.0), "ratio 1.50 >= 1");
        assert_eq!(seed_reason(&t, &s(json!({ "seedRatio": 2 })), 2_000.0), "");
        assert_eq!(
            seed_reason(
                &t,
                &s(json!({ "seedRatio": 2, "maxRetentionDays": 1 })),
                1_000.0 + 86_400.0 * 2.0
            ),
            "retention 2d >= 1d"
        );
        let unknown = Torrent {
            completion_on: None,
            ratio: 0.1,
            ..Default::default()
        };
        assert_eq!(
            seed_reason(&unknown, &s(json!({ "maxRetentionDays": 1 })), 1e12),
            ""
        );
    }
}
