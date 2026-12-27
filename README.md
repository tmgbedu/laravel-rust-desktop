# Rust Desktop

A desktop application built with [Laravel Rust](https://github.com/laravel/rust) and [Tauri](https://tauri.app).

[`tauri-plugin-axum`](https://docs.rs/tauri-plugin-axum) serves the Laravel application's router inside the
window at `axum://localhost/` (`http://axum.localhost/` on Windows). No web server runs and no port opens.

## Development

You need Rust 1.99+, Node.js, and [Tauri's system dependencies](https://tauri.app/start/prerequisites/).

```sh
npm install
cp .env.example .env
cargo run -- key:generate
npm run desktop
```

`npm run dev` still runs the same application in a browser, with the same `.env` and database.

## Structure

- `src/`, `database/`, `resources/`: the Laravel application.
- `src-tauri/src/backend.rs`: configures, boots, and migrates the application.
- `src-tauri/src/webview.rs`: adds the cookies and redirects that webviews leave out for custom schemes.

## Packaging

`npm run desktop:build` builds the installers. A packaged application ignores `.env`. It keeps its SQLite
database, encryption key, logs, and uploads in the operating system's application data directory.

Cookies last until the application closes, and responses reach the page whole, so server-sent events don't stream.
