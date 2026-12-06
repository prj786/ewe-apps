//! `org.freedesktop.FileManager1` on a PRIVATE session bus (`scripts/test-fm1.sh`
//! runs it under `dbus-run-session`; it refuses to run anywhere else):
//!
//! 1. while another file manager (Nemo) holds the name, Files does not take it;
//! 2. once the name is free, Files claims it, and every app's "Show in folder"
//!    (`ShowItems`), `ShowFolders` and `ShowItemProperties` reach the app as
//!    `fm1 {kind, paths}` — file URIs decoded — which the devices area turns
//!    into windows (`launch_for`).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use ewe_files::services::devices::{file_manager_claimed, serve_file_manager};
use ewe_files::view::devices::launch_for;

const NAME: &str = "org.freedesktop.FileManager1";
const PATH: &str = "/org/freedesktop/FileManager1";

#[test]
#[ignore = "needs a private session bus: scripts/test-fm1.sh"]
fn file_manager1_on_a_private_bus() {
    assert_eq!(
        std::env::var("EWE_FILES_TEST_BUS").as_deref(),
        Ok("private"),
        "run scripts/test-fm1.sh — this must never run on the real session bus"
    );
    let (tx, rx) = mpsc::channel::<(String, serde_json::Value)>();
    let tx = std::sync::Mutex::new(tx);
    let emit: ewe_files_core::Emit = Arc::new(move |name: &str, payload| {
        let _ = tx.lock().unwrap().send((name.to_string(), payload));
    });
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        // 1. Nemo holds the name (no replacement allowed): Files leaves it alone
        let nemo = zbus::Connection::session().await.unwrap();
        nemo.request_name_with_flags(NAME, zbus::fdo::RequestNameFlags::DoNotQueue.into())
            .await
            .unwrap();
        assert!(
            ewe_files_core::dbus::serve(emit.clone()).await.is_err(),
            "Files took FileManager1 from the file manager that held it"
        );
        nemo.release_name(NAME).await.unwrap();

        // 2. free: the app's service claims it and answers
        serve_file_manager(emit.clone());
        for _ in 0..50 {
            if file_manager_claimed() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(file_manager_claimed(), "FileManager1 was not claimed");
        let caller = zbus::Connection::session().await.unwrap();
        for (method, kind) in [
            ("ShowItems", "items"),
            ("ShowFolders", "folders"),
            ("ShowItemProperties", "properties"),
        ] {
            caller
                .call_method(
                    Some(NAME),
                    PATH,
                    Some(NAME),
                    method,
                    &(vec!["file:///home/me/My%20Files/a.png", "trash:///"], ""),
                )
                .await
                .unwrap();
            let (name, payload) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(name, "fm1");
            assert_eq!(payload["kind"], kind);
            assert_eq!(
                payload["paths"],
                serde_json::json!(["/home/me/My Files/a.png"])
            );
        }
    });
    // what the window opens: the item selected in its folder
    let launch = launch_for("items", &[PathBuf::from("/home/me/My Files/a.png")]);
    assert_eq!(launch.opens[0].folder, PathBuf::from("/home/me/My Files"));
    assert_eq!(
        launch.opens[0].select,
        vec![PathBuf::from("/home/me/My Files/a.png")]
    );
}
