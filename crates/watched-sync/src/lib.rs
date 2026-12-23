//! Mirrors the watch history of a service for the users who linked the plugin (`plugins.md` rules 81-83):
//! the `account-link` routes, one row of tokens and cursors per user, and the reconcile loop.

pub mod http;
mod routes;
mod store;
mod sync;

pub use fliks_plugin_sdk::watched::WatchPlay;
pub use routes::{api_key_router, device_router};
pub use store::{link_auth, patch_state};
pub use sync::{Sink, host_error, migrate, reconcile};

use serde_json::Value;

/// The tables `links` and `pending`; a plugin's manifest lists the secret keys of `links.auth` and
/// `pending.deviceCode` under `database.secrets`.
const MIGRATION: &str = include_str!("migration.sql");
/// `links.state`: the user's `options`, the `cursors` a new link forgets, and what else the service keeps.
const MIGRATION_STATE: &str = include_str!("migration_state.sql");

pub type R<T> = Result<T, String>;

pub struct Device {
    pub device_code: String,
    pub user_code: String,
    pub verification_url: String,
    pub interval: u32,
    pub expires_in: u32,
}

pub enum Poll {
    Pending {
        interval: Option<u32>,
    },
    /// The credentials to keep for the user (`links.auth`).
    Linked(Value),
    Expired,
    Denied,
}

/// Returned by a service call the service answered with 401 or an invalid grant: the user must link again.
pub const UNAUTHORIZED: &str = "unauthorized";
/// Returned by `Sink::apply` when the core says the user withdrew consent: the run stops quietly.
pub const DENIED: &str = "consent withdrawn";

/// One service. Static functions: the route handlers are plain `fn` pointers.
pub trait Service {
    /// Log prefix.
    const NAME: &'static str;
    /// Most plays sent in one `push` call.
    const PUSH_BATCH: u32 = 100;
    /// The switches of the account card (`options` of the manifest page), off by default.
    const OPTIONS: &'static [&'static str] = &[];
    /// How long a play waits before it is pushed: the time a live call takes to log it first.
    const SETTLE_MS: i64 = 0;

    /// Renews the credentials when they are about to expire; `true` when `auth` changed.
    fn refresh(_auth: &mut Value) -> R<bool> {
        Ok(false)
    }
    fn device_start() -> R<Device> {
        Err("device linking is not supported".into())
    }
    fn device_poll(_device_code: &str) -> R<Poll> {
        Err("device linking is not supported".into())
    }
    /// Validates a key the user typed and answers the credentials to store.
    fn api_key_link(_key: &str) -> R<Value> {
        Err("API key linking is not supported".into())
    }
    /// Revokes the credentials at the service; failures are only logged.
    fn revoke(_auth: &Value) -> R<()> {
        Ok(())
    }
    /// The service account the credentials belong to, to keep the push cursor across a relink.
    fn account(_auth: &Value) -> R<Option<String>> {
        Ok(None)
    }
    /// Delivers the plays completed at the service after `since` (`None`: the whole history) to `sink`,
    /// page by page, with the point to resume from when `pull` fails (`resume`, given back next run).
    /// Answers the cursor to keep once everything was delivered (`None` keeps the current one).
    fn pull(
        auth: &Value,
        since: Option<&str>,
        resume: Option<&str>,
        sink: &mut Sink,
    ) -> R<Option<String>>;
    /// The plays the service holds since `from_ms`, read right before a push; `None` compares with the plays
    /// this run pulled.
    fn held(_auth: &Value, _from_ms: i64) -> R<Option<Vec<WatchPlay>>> {
        Ok(None)
    }
    /// What the service syncs beyond the history, after it; `state` is `links.state`.
    fn extra(_user: u32, _auth: &Value, _state: &Value) -> R<()> {
        Ok(())
    }
    /// Adds plays to the service's history; the caller advances its cursor once this returns.
    fn push(auth: &Value, plays: &[WatchPlay]) -> R<()>;
}
