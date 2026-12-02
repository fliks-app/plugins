//! `fliks.trakt`: mirrors the watch history of the users who linked a Trakt account, both ways.

mod api;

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

    fn http(req: HttpRequest) -> Result<HttpResponse, String> {
        watched_sync::device_router::<api::Trakt>().handle(req)
    }
}

fliks_plugin_sdk::export!(Trakt);
