//! A JSON request with the pacing and the 429 handling every service needs.
use crate::R;
use fliks_plugin_sdk::bindings::wasi::http::types::Method;
use fliks_plugin_sdk::http::Request;
use fliks_plugin_sdk::rt::{self, Budget};
use serde_json::Value;
use std::time::Duration;

pub struct Reply {
    pub status: u16,
    pub body: Value,
}

pub struct Call<'a> {
    pub method: Method,
    pub url: &'a str,
    pub headers: &'a [(&'a str, String)],
    pub body: Option<&'a Value>,
}

const MAX_RETRY_WAIT: u64 = 30;

/// Waits `gap` first (the service's documented spacing), sends, and on a 429 waits its `Retry-After`
/// (at most 30 s) and sends once more. Non-2xx answers are returned, not errors; an empty or non-JSON
/// body is `Value::Null`.
pub fn send(c: &Call, gap: Duration) -> R<Reply> {
    for attempt in 0..2 {
        rt::block_on(rt::sleep(gap));
        let mut req = Request::new(c.method.clone(), c.url)
            .header("accept", "application/json")
            .header("user-agent", concat!("Fliks/", env!("CARGO_PKG_VERSION")))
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
        if resp.status == 429 && attempt == 0 {
            let wait = resp
                .header("retry-after")
                .and_then(|v| v.trim().parse::<u64>().ok())
                .unwrap_or(5)
                .min(MAX_RETRY_WAIT);
            rt::block_on(rt::sleep(Duration::from_secs(wait)));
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
