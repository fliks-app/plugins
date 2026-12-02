#![cfg(not(target_arch = "wasm32"))]
//! The provider packages and verifies. Needs the release component
//! (`cargo build -p fk-plugin-bookinfo --release --target wasm32-wasip2`).

use fliks_plugin_sdk::build::{self, Crate};
use std::path::Path;

#[test]
fn the_provider_packages_and_verifies() {
    let c = Crate::at(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
    let (name, archive) = c.package(None).unwrap();
    assert_eq!(
        name,
        format!("fliks.bookinfo-{}.fkplugin", env!("CARGO_PKG_VERSION"))
    );
    let i = build::verify(&archive, vec![], build::MAX_WASM).unwrap();
    let p = &i.manifest["provider"];
    assert_eq!(p["namespaces"][0]["name"], "fliks.bookinfo:work");
    assert_eq!(p["seriesNamespaces"][0], "fliks.bookinfo:series");
}
