//! `fliks.trakt`: mirrors the history and the ratings of the users who linked a Trakt account, both ways, sends what
//! they play as it happens and takes their watchlist.

mod api;
mod extra;
mod live;

use fliks_plugin_sdk::{HttpRequest, HttpResponse, Plugin};

struct Trakt;

impl Plugin for Trakt {
    fn start() -> Result<(), String> {
        watched_sync::migrate()
    }

    fn job(name: String, _job_id: String, _args: Option<String>) -> Result<(), String> {
        if name != "Reconcile" {
            return Err(format!("unknown job {name}"));
        }
        watched_sync::reconcile::<api::Trakt>()
    }

    fn scheduled(_key: String, payload: String, _attempt: u32) -> Result<(), String> {
        live::call(&payload);
        Ok(())
    }

    fn event(name: String, payload: String) {
        live::event(&name, &payload);
    }

    fn http(req: HttpRequest) -> Result<HttpResponse, String> {
        watched_sync::device_router::<api::Trakt>().handle(req)
    }
}

fliks_plugin_sdk::export!(Trakt);
