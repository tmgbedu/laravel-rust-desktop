use std::error::Error;
use std::fs;
use std::io::{self, Write as _};
use std::path::Path;

use laravel::axum::Router;
use laravel::config::Env;
use laravel::config::filesystems::DiskConfig;
use laravel::crypt::{Cipher, Encrypter};
use laravel::foundation::{ApplicationBuilder, LogGuard};
use laravel::http::middleware::PreventRequestForgery;
use laravel::testing::MakesConsoleRequests as _;
use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};

use crate::webview;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// The characters in a path that would change the meaning of a SQLite URL.
const SQLITE_PATH: &AsciiSet = &CONTROLS.add(b'%').add(b'?').add(b'#');

pub struct Backend {
    pub router: Router,
    pub logging: LogGuard,
}

/// Run from the project's root, so the application shares `.env` and its database with `cargo run`.
pub fn development() -> Result<ApplicationBuilder> {
    std::env::set_current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))?;

    Ok(configure().with_env("APP_URL", webview::URL))
}

/// Read assets from the bundle's `resources`, and keep everything the application writes in `data`.
pub fn production(resources: &Path, data: &Path) -> Result<ApplicationBuilder> {
    let storage = data.join("storage");
    fs::create_dir_all(storage.join("logs"))?;

    let database = data.join("database.sqlite");
    let database = utf8_percent_encode(path_str(&database)?, SQLITE_PATH).to_string();

    // The user's shell may hold variables such as `DATABASE_URL` that belong to other software.
    let env = Env::from_iter([
        ("APP_NAME", "Rust Desktop"),
        ("APP_ENV", "production"),
        ("APP_KEY", &application_key(data)?),
        ("APP_URL", webview::URL),
        ("APP_BASE_PATH", path_str(resources)?),
        ("DB_CONNECTION", "sqlite"),
        ("DATABASE_URL", &format!("sqlite://{database}?mode=rwc")),
        ("SESSION_DRIVER", "database"),
        ("CACHE_STORE", "database"),
        // No queue worker runs beside the desktop application.
        ("QUEUE_CONNECTION", "sync"),
        ("LOG_CHANNEL", "daily"),
    ]);

    Ok(configure().replace_env(env).with_config(move |config, _| {
        config.logging.path = storage.join("logs");
        for (name, disk) in &mut config.filesystems.disks {
            if let DiskConfig::Local(disk) = disk {
                disk.root = storage.join("app").join(if name == "local" { "private" } else { name });
            }
        }
    }))
}

/// The application without CSRF protection, which WKWebView's requests can't pass: they don't reliably
/// carry the headers and cookies that it checks. The application keeps it when it runs in a browser.
fn configure() -> ApplicationBuilder {
    app::configure().with_middleware(|middleware, _| {
        middleware.remove::<PreventRequestForgery>();
    })
}

/// Boot the application and bring its database up to date.
pub async fn start(configuration: ApplicationBuilder) -> Result<Backend> {
    let application = configuration.try_create()?;
    let logging = application.init_logging()?;
    application.boot().await.map_err(|error| format!("{error:#}"))?;

    // The framework doesn't export its migrator, and this is its only way to run a command in-process.
    let migration = application.command("migrate --force").await;
    if migration.exit_code() != 0 {
        return Err(format!("the database migration failed: {}", migration.error_output()).into());
    }

    Ok(Backend {
        router: application.into_router(),
        logging,
    })
}

/// The installation's own encryption key, created on the first launch.
fn application_key(data: &Path) -> Result<String> {
    let path = data.join("app.key");
    match fs::read_to_string(&path) {
        Ok(key) => return Ok(key),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }

    let key = Encrypter::generate_key(Cipher::Aes256Cbc);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(key.as_bytes())?;

    Ok(key)
}

fn path_str(path: &Path) -> Result<&str> {
    path.to_str()
        .ok_or_else(|| format!("`{}` isn't valid UTF-8", path.display()).into())
}

#[cfg(test)]
mod tests {
    use laravel::axum::body::{Body, to_bytes};
    use laravel::axum::http::{Request, StatusCode};
    use tower::ServiceExt as _;

    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn a_packaged_application_serves_laravel_and_saves_to_a_new_data_directory() {
        let directory = tempfile::tempdir().unwrap();
        let data = directory.path().join("Application Support 100%");
        let resources = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");

        let backend = start(production(&resources, &data).unwrap()).await.unwrap();
        let router = webview::adapt(backend.router);

        let request = Request::get(format!("{}api/version", webview::URL)).body(Body::empty());
        let response = router.clone().oneshot(request.unwrap()).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert!(String::from_utf8_lossy(&body).contains(laravel::VERSION));
        assert!(data.join("database.sqlite").exists());

        let request = Request::post(format!("{}todos", webview::URL))
            .header("content-type", "application/json")
            .body(Body::from(r#"{"title":"Buy milk"}"#));
        let response = router.oneshot(request.unwrap()).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK, "a form needs no CSRF token");
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert!(String::from_utf8_lossy(&body).contains("Buy milk"));
    }

    #[test]
    fn the_application_key_survives_a_restart() {
        let data = tempfile::tempdir().unwrap();

        assert_eq!(
            application_key(data.path()).unwrap(),
            application_key(data.path()).unwrap()
        );
    }
}
