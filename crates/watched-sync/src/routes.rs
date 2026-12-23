//! The four routes of an `account-link` page (`plugins.md` rule 83), mounted under `/account`.
use crate::{R, Service, store};
use fliks_plugin_sdk::router::{Request, Response, Router};
use serde_json::{Map, Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

/// `GET /account/status`, `POST /account/start`, `/account/poll`, `/account/options`, `/account/disconnect` of a
/// device mode page.
pub fn device_router<S: Service>() -> Router {
    base::<S>()
        .route("POST", "/account/start", device_start::<S>)
        .route("POST", "/account/poll", device_poll::<S>)
}

/// The same without `poll`; `start` takes `{apiKey}`.
pub fn api_key_router<S: Service>() -> Router {
    base::<S>().route("POST", "/account/start", key_start::<S>)
}

fn base<S: Service>() -> Router {
    Router::new()
        .route("GET", "/account/status", status::<S>)
        .route("POST", "/account/options", options::<S>)
        .route("POST", "/account/disconnect", disconnect::<S>)
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn user(r: &Request) -> R<u32> {
    r.user().ok_or_else(|| "no user".to_owned())
}

fn bad(status: u16, msg: &str) -> Response {
    Response::json(status, &json!({ "error": msg }))
}

fn status<S: Service>(r: &Request) -> R<Response> {
    let body = match store::status(user(r)?)? {
        None => json!({ "linked": false }),
        Some(s) => {
            let options: Map<String, Value> = S::OPTIONS
                .iter()
                .map(|k| ((*k).to_owned(), (s.state["options"][*k] == true).into()))
                .collect();
            json!({ "linked": true, "syncedAt": s.synced_at, "count": s.count, "options": options })
        }
    };
    Ok(Response::json(200, &body))
}

/// `{<option>: bool}`, the switches changed.
fn options<S: Service>(r: &Request) -> R<Response> {
    let user = user(r)?;
    let Ok(Value::Object(set)) = r.json::<Value>() else {
        return Ok(bad(400, "the body is not a JSON object"));
    };
    if !set
        .iter()
        .all(|(k, v)| S::OPTIONS.contains(&k.as_str()) && v.is_boolean())
    {
        return Ok(bad(400, "unknown option"));
    }
    store::set_options(user, &Value::Object(set))?;
    Ok(Response::json(200, &json!({})))
}

fn device_start<S: Service>(r: &Request) -> R<Response> {
    let user = user(r)?;
    let d = match S::device_start() {
        Ok(d) => d,
        Err(e) => return Ok(bad(502, &e)),
    };
    store::set_pending(
        user,
        &d.device_code,
        now_ms() + i64::from(d.expires_in) * 1000,
    )?;
    Ok(Response::json(
        200,
        &json!({
            "userCode": d.user_code, "verificationUrl": d.verification_url,
            "interval": d.interval, "expiresIn": d.expires_in,
        }),
    ))
}

fn device_poll<S: Service>(r: &Request) -> R<Response> {
    let user = user(r)?;
    let Some(code) = store::pending(user, now_ms())? else {
        return Ok(Response::json(200, &json!({ "status": "expired" })));
    };
    let out = match S::device_poll(&code) {
        Ok(crate::Poll::Pending { interval }) => {
            json!({ "status": "pending", "interval": interval })
        }
        Ok(crate::Poll::Linked(auth)) => {
            store::link(user, &auth)?;
            store::clear_pending(user)?;
            json!({ "status": "linked" })
        }
        Ok(crate::Poll::Expired) => {
            store::clear_pending(user)?;
            json!({ "status": "expired" })
        }
        Ok(crate::Poll::Denied) => {
            store::clear_pending(user)?;
            json!({ "status": "denied" })
        }
        Err(e) => return Ok(bad(502, &e)),
    };
    Ok(Response::json(200, &out))
}

fn key_start<S: Service>(r: &Request) -> R<Response> {
    let user = user(r)?;
    let Ok(body) = r.json::<Value>() else {
        return Ok(bad(400, "the body is not valid JSON"));
    };
    let Some(key) = body["apiKey"]
        .as_str()
        .map(str::trim)
        .filter(|k| !k.is_empty())
    else {
        return Ok(bad(400, "apiKey is required"));
    };
    match S::api_key_link(key) {
        Ok(auth) => {
            store::link(user, &auth)?;
            Ok(Response::json(200, &json!({ "linked": true })))
        }
        Err(e) => Ok(bad(400, &e)),
    }
}

fn disconnect<S: Service>(r: &Request) -> R<Response> {
    let user = user(r)?;
    if let Some(link) = store::get(user)?
        && let Err(e) = S::revoke(&link.auth)
    {
        fliks_plugin_sdk::warn!("{} revoke for user {user}: {e}", S::NAME);
    }
    store::unlink(user)?;
    Ok(Response::json(200, &json!({})))
}
