//! The reconcile loop: for each user who linked the plugin, pull the service's new plays into the
//! core page by page, then push the core's new plays to the service.
use crate::{DENIED, R, Service, UNAUTHORIZED, store};
use fliks_plugin_sdk::host::HostError;
use fliks_plugin_sdk::{info, warn, watched};
use std::collections::HashSet;

/// Pages of core plays pushed per user and run; the next run continues from the cursor.
const MAX_PUSH_PAGES: u32 = 20;
/// A core play this close to one the service already holds is the same viewing.
const SAME_PLAY_MS: i64 = 12 * 3600 * 1000;

/// A refused host call as this crate's error: `DENIED` when the user withdrew consent.
pub fn host_error(e: HostError) -> String {
    if e.code == "ERR_DENIED" {
        DENIED.to_owned()
    } else {
        format!("{}: {}", e.code, e.message)
    }
}

/// Where a pull delivers each page: it applies the plays to the core and saves the resume point.
pub struct Sink {
    user: u32,
    seen: Vec<watched::WatchPlay>,
}

impl Sink {
    /// Applies `plays`, then keeps `resume` so a failed pull continues from there next run.
    pub fn apply(&mut self, plays: &[watched::WatchPlay], resume: Option<&str>) -> R<()> {
        let mut added = 0;
        for p in plays {
            if watched::set(self.user, p).map_err(host_error)? {
                added += 1;
            }
        }
        self.seen.extend_from_slice(plays);
        store::set_pull_progress(self.user, resume, added)
    }
}

fn same_item(a: &watched::WatchPlay, b: &watched::WatchPlay) -> bool {
    a.season == b.season
        && a.episode == b.episode
        && a.ids.iter().any(|x| {
            b.ids
                .iter()
                .any(|y| x.provider == y.provider && x.value == y.value)
        })
}

/// A link younger than this may not be in the core's linked users yet.
const PURGE_GRACE_MS: i64 = 600_000;

pub fn reconcile<S: Service>() -> R<()> {
    let linked: HashSet<u32> = watched::linked_users()
        .map_err(host_error)?
        .into_iter()
        .collect();
    let now = crate::routes::now_ms();
    let _ = store::purge_pending(now);
    for link in store::all()? {
        if !linked.contains(&link.user) {
            if now - link.linked_at_ms < PURGE_GRACE_MS {
                continue;
            }
            if let Err(e) = S::revoke(&link.auth) {
                warn!("{} revoke for user {}: {e}", S::NAME, link.user);
            }
            store::unlink(link.user)?;
        } else if store::has_auth(&link) {
            let user = link.user;
            if let Err(e) = sync_user::<S>(link) {
                warn!("{} user {user}: {e}", S::NAME);
                let _ = store::set_result(user, Some(&e));
            }
        }
    }
    Ok(())
}

fn sync_user<S: Service>(mut link: store::Link) -> R<()> {
    let user = link.user;
    let r = sync::<S>(&mut link);
    match r {
        Err(e) if e == UNAUTHORIZED => store::clear_auth(user),
        Err(e) if e == DENIED => Ok(()),
        r => r,
    }
}

fn sync<S: Service>(link: &mut store::Link) -> R<()> {
    let user = link.user;
    if S::refresh(&mut link.auth)? {
        store::set_auth(user, &link.auth)?;
    }
    if link.account.is_none()
        && let Some(a) = S::account(&link.auth)?
    {
        store::set_account(user, &a)?;
        *link = store::get(user)?.ok_or("link vanished")?;
    }
    let mut sink = Sink { user, seen: vec![] };
    let mut errors = Vec::new();
    match S::pull(
        &link.auth,
        link.pull_cursor.as_deref(),
        link.pull_resume.as_deref(),
        &mut sink,
    ) {
        Ok(cursor) => store::set_pull_done(user, cursor.as_deref())?,
        Err(e) if e == UNAUTHORIZED || e == DENIED => return Err(e),
        Err(e) => errors.push(format!("pull: {e}")),
    }
    let mut pushed = 0;
    // Pushing after a failed pull could repeat plays the service holds.
    if errors.is_empty() {
        match push::<S>(link, &sink.seen) {
            Ok(n) => pushed = n,
            Err(e) if e == UNAUTHORIZED || e == DENIED => return Err(e),
            Err(e) => errors.push(format!("push: {e}")),
        }
    }
    match S::extra(user, &link.auth, &link.state) {
        Err(e) if e == UNAUTHORIZED || e == DENIED => return Err(e),
        r => errors.extend(r.err()),
    }
    let joined = (!errors.is_empty()).then(|| errors.join("; "));
    store::set_result(user, joined.as_deref())?;
    info!("{} user {user}: {pushed} pushed", S::NAME);
    match joined {
        None => Ok(()),
        Some(e) => Err(e),
    }
}

fn push<S: Service>(link: &store::Link, pulled: &[watched::WatchPlay]) -> R<i64> {
    let (mut after, mut total) = (link.push_cursor, 0);
    let (mut held, mut held_from) = (vec![], i64::MAX);
    let settled = crate::routes::now_ms() - S::SETTLE_MS;
    for _ in 0..MAX_PUSH_PAGES {
        let page = watched::list(link.user, after, S::PUSH_BATCH).map_err(host_error)?;
        let times = || page.plays.iter().map(|p| p.played_at_ms);
        let Some(oldest) = times().min() else { break };
        if times().any(|t| t > settled) {
            break;
        }
        if oldest - SAME_PLAY_MS < held_from {
            held_from = oldest - SAME_PLAY_MS;
            held = S::held(&link.auth, held_from)?.unwrap_or_else(|| pulled.to_vec());
        }
        let fresh: Vec<_> = page
            .plays
            .iter()
            .filter(|p| {
                !held.iter().any(|r| {
                    same_item(p, r) && (p.played_at_ms - r.played_at_ms).abs() < SAME_PLAY_MS
                })
            })
            .cloned()
            .collect();
        if !fresh.is_empty() {
            S::push(&link.auth, &fresh)?;
        }
        after = page.next_after_id;
        let n = i64::try_from(fresh.len()).unwrap_or(0);
        total += n;
        store::set_push_cursor(link, after, n)?;
        if page.plays.len() < S::PUSH_BATCH as usize {
            break;
        }
    }
    Ok(total)
}

/// Creates the tables; call it from `Plugin::start`.
pub fn migrate() -> R<()> {
    store::migrate(&[
        ("0001_links", crate::MIGRATION),
        ("0002_state", crate::MIGRATION_STATE),
    ])
}
