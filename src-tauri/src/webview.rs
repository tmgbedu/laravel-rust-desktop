//! Makes a router behave in a webview as it does behind a web server.
//!
//! Webviews treat a custom scheme's responses as plain resources. WKWebView, for one, drops
//! `Set-Cookie`, doesn't follow redirects, and sends no `Sec-Fetch-Site`, so sessions, CSRF
//! protection, and redirects after a form would all fail without an error.

use std::sync::{Arc, Mutex, PoisonError};

use cookie::time::{Duration, OffsetDateTime};
use cookie::{Cookie, CookieJar};
use laravel::axum::Router;
use laravel::axum::body::Body;
use laravel::axum::extract::{Request, State};
use laravel::axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use laravel::axum::response::{Html, IntoResponse as _, Response};
use tower::ServiceExt as _;
use url::Url;

/// Where the plugin serves the application.
#[cfg(not(any(windows, target_os = "android")))]
pub const URL: &str = "axum://localhost/";
#[cfg(any(windows, target_os = "android"))]
pub const URL: &str = "http://axum.localhost/";

const SEC_FETCH_SITE: &str = "sec-fetch-site";

/// The limit browsers use.
const MAX_REDIRECTS: usize = 20;

#[derive(Clone)]
struct Adapter {
    router: Router,
    cookies: Arc<Mutex<CookieJar>>,
}

/// Add the browser behavior that a webview leaves out for custom schemes.
pub fn adapt(router: Router) -> Router {
    Router::new().fallback(handle).with_state(Adapter {
        router,
        cookies: Arc::default(),
    })
}

async fn handle(State(adapter): State<Adapter>, mut request: Request) -> Response {
    if !request.headers().contains_key(SEC_FETCH_SITE) && is_same_origin(request.headers(), request.uri()) {
        request
            .headers_mut()
            .insert(SEC_FETCH_SITE, HeaderValue::from_static("same-origin"));
    }

    let mut method = request.method().clone();
    let mut uri = request.uri().clone();
    let mut headers = request.headers().clone();
    let navigation = is_navigation(&headers);
    let mut response = adapter.send(request).await;

    for _ in 0..MAX_REDIRECTS {
        let Some(target) = redirect_target(&response, &uri) else {
            break;
        };
        if navigation {
            return navigate_to(&target);
        }

        if response.status() == StatusCode::SEE_OTHER || method == Method::POST && response.status().as_u16() < 303 {
            method = Method::GET;
            headers.remove(header::CONTENT_TYPE);
            headers.remove(header::CONTENT_LENGTH);
        }
        let Some(next) = same_origin_uri(&target, &uri).filter(|_| method.is_safe()) else {
            break;
        };

        uri = next;
        let mut request = Request::new(Body::empty());
        *request.method_mut() = method.clone();
        *request.uri_mut() = uri.clone();
        *request.headers_mut() = headers.clone();
        response = adapter.send(request).await;
    }

    response
}

impl Adapter {
    async fn send(&self, mut request: Request) -> Response {
        if let Some(cookies) = self.cookie_header() {
            request.headers_mut().insert(header::COOKIE, cookies);
        }

        let response = match self.router.clone().oneshot(request).await {
            Ok(response) => response,
            Err(error) => match error {},
        };
        self.store_cookies(response.headers());

        response
    }

    fn cookie_header(&self) -> Option<HeaderValue> {
        let cookies = self.cookies.lock().unwrap_or_else(PoisonError::into_inner);
        let pairs: Vec<_> = cookies.iter().map(|cookie| cookie.stripped().to_string()).collect();

        (!pairs.is_empty())
            .then(|| HeaderValue::from_str(&pairs.join("; ")).ok())
            .flatten()
    }

    fn store_cookies(&self, headers: &HeaderMap) {
        let mut jar = self.cookies.lock().unwrap_or_else(PoisonError::into_inner);
        for value in headers.get_all(header::SET_COOKIE) {
            let Some(cookie) = value.to_str().ok().and_then(|value| Cookie::parse(value).ok()) else {
                continue;
            };
            if is_expired(&cookie) {
                jar.force_remove(cookie.name());
            } else {
                jar.add(cookie.into_owned());
            }
        }
    }
}

fn is_expired(cookie: &Cookie<'_>) -> bool {
    match cookie.max_age() {
        Some(age) => age <= Duration::ZERO,
        None => cookie
            .expires_datetime()
            .is_some_and(|expires| expires <= OffsetDateTime::now_utc()),
    }
}

/// Whether the page that sent the request belongs to the application. A page can't forge its `Referer`.
fn is_same_origin(headers: &HeaderMap, uri: &Uri) -> bool {
    headers
        .get(header::REFERER)
        .and_then(|referer| referer.to_str().ok()?.parse::<Uri>().ok())
        .is_some_and(|referer| referer.scheme() == uri.scheme() && referer.authority() == uri.authority())
}

/// Whether the webview is loading a page, rather than a script making a request.
fn is_navigation(headers: &HeaderMap) -> bool {
    let accepts_html = headers
        .get(header::ACCEPT)
        .and_then(|accept| accept.to_str().ok())
        .is_some_and(|accept| accept.contains("text/html"));

    accepts_html && !headers.contains_key("x-inertia") && !headers.contains_key("x-requested-with")
}

fn redirect_target(response: &Response, uri: &Uri) -> Option<Url> {
    if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
        return None;
    }

    let location = response.headers().get(header::LOCATION)?.to_str().ok()?;
    let target = Url::parse(&uri.to_string()).ok()?.join(location).ok()?;

    // `navigate_to` would run a `javascript:` URL, which a real redirect never does.
    let allowed = matches!(target.scheme(), "http" | "https") || Some(target.scheme()) == uri.scheme_str();
    allowed.then_some(target)
}

fn same_origin_uri(target: &Url, uri: &Uri) -> Option<Uri> {
    let mut target = target.clone();
    target.set_fragment(None);

    target
        .as_str()
        .parse::<Uri>()
        .ok()
        .filter(|target| target.scheme() == uri.scheme() && target.authority() == uri.authority())
}

/// Have the page load the target itself, so the webview's address and history stay right.
fn navigate_to(target: &Url) -> Response {
    let target = target
        .as_str()
        .replace('\\', "%5C")
        .replace('"', "%22")
        .replace('<', "%3C");

    (
        [(header::CACHE_CONTROL, "no-store")],
        Html(format!(
            "<!doctype html><script>location.replace(\"{target}\")</script>"
        )),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use laravel::axum::body::to_bytes;
    use laravel::axum::response::Redirect;
    use laravel::axum::routing::{get, post};

    use super::*;

    fn router() -> Router {
        adapt(
            Router::new()
                .route("/", get(echo).post(echo))
                .route(
                    "/login",
                    get(async || [(header::SET_COOKIE, "session=abc; Path=/; HttpOnly")]),
                )
                .route(
                    "/logout",
                    get(async || [(header::SET_COOKIE, "session=; Max-Age=0; Path=/")]),
                )
                .route(
                    "/save",
                    post(async || ([(header::SET_COOKIE, "flash=saved")], Redirect::to("/"))),
                )
                .route("/away", get(async || Redirect::to("https://example.com/")))
                .route("/script", get(async || Redirect::to("javascript:alert(1)")))
                .route("/loop", get(async || Redirect::to("/loop"))),
        )
    }

    async fn echo(method: Method, headers: HeaderMap) -> String {
        let value = |name| {
            headers
                .get(name)
                .map_or("none", |value: &HeaderValue| value.to_str().unwrap())
        };
        format!("{method} cookie={} site={}", value("cookie"), value(SEC_FETCH_SITE))
    }

    async fn send(router: &Router, method: Method, path: &str, headers: &[(&str, &str)]) -> (StatusCode, String) {
        let mut request = Request::builder()
            .method(method)
            .uri(Url::parse(URL).unwrap().join(path).unwrap().as_str());
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = router
            .clone()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();

        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn cookies_are_kept_until_they_expire() {
        let router = router();

        send(&router, Method::GET, "/login", &[]).await;
        assert_eq!(
            send(&router, Method::GET, "/", &[]).await.1,
            "GET cookie=session=abc site=none"
        );

        send(&router, Method::GET, "/logout", &[]).await;
        assert_eq!(
            send(&router, Method::GET, "/", &[]).await.1,
            "GET cookie=none site=none"
        );
    }

    #[tokio::test]
    async fn only_the_applications_own_pages_count_as_same_origin() {
        let router = router();

        for (referer, site) in [(URL, "same-origin"), ("https://example.com/", "none")] {
            let (_, body) = send(&router, Method::POST, "/", &[("referer", referer)]).await;
            assert_eq!(body, format!("POST cookie=none site={site}"));
        }
    }

    #[tokio::test]
    async fn script_requests_follow_redirects_with_new_cookies() {
        let headers = [("accept", "text/html, application/xhtml+xml"), ("x-inertia", "true")];
        let (status, body) = send(&router(), Method::POST, "/save", &headers).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "GET cookie=flash=saved site=none");
    }

    #[tokio::test]
    async fn page_loads_navigate_to_the_redirect_target() {
        let headers = [("accept", "text/html,*/*;q=0.8")];

        let (_, body) = send(&router(), Method::POST, "/save", &headers).await;
        assert!(body.contains(&format!("location.replace(\"{URL}\")")), "{body}");

        let (_, body) = send(&router(), Method::GET, "/away", &headers).await;
        assert!(body.contains("location.replace(\"https://example.com/\")"), "{body}");
    }

    #[tokio::test]
    async fn unsafe_foreign_and_endless_redirects_are_not_followed() {
        let page = [("accept", "text/html")];

        assert_eq!(
            send(&router(), Method::GET, "/script", &page).await.0,
            StatusCode::SEE_OTHER
        );
        assert_eq!(
            send(&router(), Method::GET, "/away", &[]).await.0,
            StatusCode::SEE_OTHER
        );
        assert_eq!(
            send(&router(), Method::GET, "/loop", &[]).await.0,
            StatusCode::SEE_OTHER
        );
    }
}
