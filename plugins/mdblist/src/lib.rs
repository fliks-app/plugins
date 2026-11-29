//! `fliks.mdblist`: mirrors each linked user's watch history with MDBList.

mod api;

use fliks_plugin_sdk::{HttpRequest, HttpResponse, Plugin};

struct Mdblist;

impl Plugin for Mdblist {
    fn start() -> Result<(), String> {
        watched_sync::migrate()
    }

    fn job(name: String, _job_id: String, _args: Option<String>) -> Result<(), String> {
        if name != "Reconcile" {
            return Err(format!("unknown job {name}"));
        }
        watched_sync::reconcile::<api::Mdblist>()
    }

    fn http(req: HttpRequest) -> Result<HttpResponse, String> {
        watched_sync::api_key_router::<api::Mdblist>().handle(req)
    }
}

fliks_plugin_sdk::export!(Mdblist);
