//! A JSON request with the pacing and the 429 handling every service needs.
use crate::R;
use fliks_plugin_sdk::bindings::wasi::http::types::Method;
use fliks_plugin_sdk::http::Request;
use fliks_plugin_sdk::rt::{self, Budget};
use serde_json::Value;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub struct Reply {
    pub status: u16,
    pub body: Value,
}

pub struct Call<'a> {
    pub method: Method,
    pub url: &'a str,
    pub headers: &'a [(&'a str, String)],
    pub body: Option<&'a Value>,
    /// `Fliks-<Service>/<plugin version>`.
    pub user_agent: &'a str,
}

const RETRIES: u32 = 3;
/// What stays of the job deadline after a wait, so the caller can still finish and save.
const MARGIN: Duration = Duration::from_secs(20);

/// Whether a wait still leaves the margin to finish before the job deadline.
pub fn fits_deadline(wait: Duration) -> bool {
    wait + MARGIN <= Budget::host().remaining()
}

fn jitter_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::from(d.subsec_nanos()) % 1000)
}

/// Waits `gap` first (the service's documented spacing), sends, and on a 429 waits the whole
/// `Retry-After` (an exponential backoff with jitter when absent) and sends again, up to 3 retries,
/// as long as the wait fits in the job deadline. Non-2xx answers are returned, not errors; an empty
/// or non-JSON body is `Value::Null`.
pub fn send(c: &Call, gap: Duration) -> R<Reply> {
    for attempt in 0..=RETRIES {
        rt::block_on(rt::sleep(gap));
        let mut req = Request::new(c.method.clone(), c.url)
            .header("accept", "application/json")
            .header("user-agent", c.user_agent)
            .timeout(Duration::from_secs(20))
            .body_cap(8 << 20)
            .budget(&Budget::host());
        for (n, v) in c.headers {
            req = req.header(n, v);
        }
        if let Some(b) = c.body {
            req = req
                .header("content-type", "application/json")
                .body(b.to_string());
        }
        let resp = req.send().map_err(|e| e.to_string())?;
        if resp.status == 429 && attempt < RETRIES {
            let wait = resp
                .header("retry-after")
                .and_then(|v| v.trim().parse::<u64>().ok())
                .map_or_else(
                    || Duration::from_millis((2u64 << attempt) * 1000 + jitter_ms()),
                    Duration::from_secs,
                );
            if !fits_deadline(wait) {
                return Err("rate limited".into());
            }
            rt::block_on(rt::sleep(wait));
            continue;
        }
        let body = serde_json::from_slice(&resp.body).unwrap_or(Value::Null);
        return Ok(Reply {
            status: resp.status,
            body,
        });
    }
    Err("rate limited".into())
}
