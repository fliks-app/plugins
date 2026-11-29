//! The reconcile loop: for each user who linked the plugin, pull the service's new plays into the
//! core, then push the core's new plays to the service.
use crate::{R, Service, store};
use fliks_plugin_sdk::{info, warn, watched};

/// Pages of core plays pushed per user and run; the next run continues from the cursor.
const MAX_PUSH_PAGES: u32 = 20;

pub fn reconcile<S: Service>() -> R<()> {
    for user in watched::linked_users().map_err(|e| format!("{}: {}", e.code, e.message))? {
        match sync_user::<S>(user) {
            Ok(()) => {}
            Err(e) => {
                warn!("{} user {user}: {e}", S::NAME);
                let _ = store::set_result(user, Some(&e));
            }
        }
    }
    Ok(())
}

fn sync_user<S: Service>(user: u32) -> R<()> {
    let Some(mut link) = store::get(user)? else {
        return Ok(());
    };
    if S::refresh(&mut link.auth)? {
        store::set_auth(user, &link.auth)?;
    }
    let (mut pulled, mut pushed) = (0, 0);
    let got = S::pull(&link.auth, link.pull_cursor.as_deref())?;
    for play in &got.plays {
        match watched::set(user, play) {
            Ok(true) => pulled += 1,
            Ok(false) => {}
            // The consent was withdrawn since `linked-users`: nothing more to do for this user.
            Err(e) if e.code == "ERR_DENIED" => return Ok(()),
            Err(e) => return Err(format!("{}: {}", e.code, e.message)),
        }
    }
    store::set_pull_cursor(user, got.cursor.as_deref(), pulled)?;
    let mut after = link.push_cursor;
    for _ in 0..MAX_PUSH_PAGES {
        let page = watched::list(user, after, S::PUSH_BATCH)
            .map_err(|e| format!("{}: {}", e.code, e.message))?;
        if page.plays.is_empty() {
            break;
        }
        S::push(&link.auth, &page.plays)?;
        after = page.next_after_id;
        let n = i64::try_from(page.plays.len()).unwrap_or(0);
        pushed += n;
        store::set_push_cursor(user, after, n)?;
        if page.plays.len() < S::PUSH_BATCH as usize {
            break;
        }
    }
    store::set_result(user, None)?;
    info!("{} user {user}: {pulled} pulled, {pushed} pushed", S::NAME);
    Ok(())
}

/// Creates `links` and `pending`; call it from `Plugin::start`.
pub fn migrate() -> R<()> {
    store::migrate(&[("0001_links", crate::MIGRATION)])
}
