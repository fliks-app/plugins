//! `fliks.simkl`: mirrors the watch history of the users who linked their Simkl account.

mod api;

use fliks_plugin_sdk::{HttpRequest, HttpResponse, Plugin};

struct Simkl;

impl Plugin for Simkl {
    fn start() -> Result<(), String> {
        watched_sync::migrate()
    }

    fn job(name: String, _job_id: String, _args: Option<String>) -> Result<(), String> {
        if name != "Reconcile" {
            return Err(format!("unknown job {name}"));
        }
        watched_sync::reconcile::<api::Simkl>()
    }

    fn http(req: HttpRequest) -> Result<HttpResponse, String> {
        watched_sync::device_router::<api::Simkl>().handle(req)
    }
}

fliks_plugin_sdk::export!(Simkl);
