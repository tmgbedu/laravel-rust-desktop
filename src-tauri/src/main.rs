#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backend;
mod webview;

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let configuration = if tauri::is_dev() {
                backend::development()?
            } else {
                backend::production(&app.path().resource_dir()?, &app.path().app_data_dir()?)?
            };
            let backend = tauri::async_runtime::block_on(backend::start(configuration))?;

            app.manage(backend.logging);
            // The window opens on this scheme, so the plugin has to be registered first.
            app.handle()
                .plugin(tauri_plugin_axum::init(webview::adapt(backend.router)))?;

            WebviewWindowBuilder::new(app, "main", WebviewUrl::CustomProtocol(webview::URL.parse()?))
                .title(&app.package_info().name)
                .inner_size(1200.0, 800.0)
                .build()?;

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("the desktop application failed to start");
}
