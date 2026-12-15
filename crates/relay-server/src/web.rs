use crate::{auth::now, link, trust, App};
pub use axum::{extract::Request, response::Response};
use axum::{
    extract::{FromRequest, State},
    response::IntoResponse,
    Form, Json,
};
use common::{proxy, tunnel};
use http::{header::*, HeaderMap, HeaderValue, Method, StatusCode};
use serde::{Deserialize, Serialize};
use std::{net::IpAddr, time::Duration};
use tokio_util::compat::FuturesAsyncReadCompatExt;

pub type WebResult = Result<Response, StatusCode>;
const DASHBOARD: &str = "https://tauri.localhost";
const API: &str = "/_relay/v3";
const DEVICE: &str = "__Host-RelayDevice";
const DENY: StatusCode = StatusCode::FORBIDDEN;
const AUTH: StatusCode = StatusCode::UNAUTHORIZED;

pub fn header<'a>(h: &'a HeaderMap, name: &str) -> &'a str {
    h.get(name)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
}
fn cookies(h: &HeaderMap) -> impl Iterator<Item = &str> {
    h.get_all(COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|s| s.split(';'))
        .map(str::trim)
}
fn cookie(h: &HeaderMap, name: &str) -> String {
    cookies(h)
        .filter_map(|pair| pair.split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_string())
        .unwrap_or_default()
}
fn set_cookie(mut response: Response, name: &str, value: &str, age: u64) -> Response {
    response.headers_mut().append(
        SET_COOKIE,
        format!("{name}={value}; Path=/; Max-Age={age}; Secure; HttpOnly; SameSite=Strict")
            .parse()
            .unwrap(),
    );
    response
}
// Ports isolate Web storage but not cookies. Each DSH port has its own
// namespace. Preserve the original home jar only at 443 during upgrades.
fn device_cookie(port: u16) -> String {
    if port == 443 {
        DEVICE.into()
    } else {
        format!("{DEVICE}-{port}")
    }
}
fn reserved(pair: &str) -> bool {
    pair.trim_start()
        .to_ascii_lowercase()
        .starts_with("__host-relay")
}
fn strip_private(h: &mut HeaderMap, port: u16) {
    let prefix = format!("__Host-RelayJar-{port}-");
    let other = cookies(h)
        .filter_map(|c| {
            if port == 443 {
                (!reserved(c)).then_some(c)
            } else {
                c.strip_prefix(&prefix)
            }
        })
        .filter(|s| s.contains('=') && !reserved(s))
        .collect::<Vec<_>>()
        .join("; ");
    h.remove(COOKIE);
    if !other.is_empty() {
        if let Ok(v) = HeaderValue::from_str(&other) {
            h.insert(COOKIE, v);
        }
    }
}
fn clean_response(h: &mut HeaderMap, port: u16) {
    let values = h
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|v| {
            let s = v.to_str().ok()?;
            if reserved(s)
                || s.split(';').skip(1).any(|a| {
                    a.split('=')
                        .next()
                        .unwrap_or_default()
                        .trim()
                        .eq_ignore_ascii_case("domain")
                })
            {
                return None;
            }
            let mut value = if port == 443 {
                s.to_string()
            } else {
                format!("__Host-RelayJar-{port}-{s}")
            };
            // All DSH session cookies must be inaccessible to sibling JS.
            for attr in ["Secure", "HttpOnly"] {
                if !s
                    .split(';')
                    .skip(1)
                    .any(|a| a.trim().eq_ignore_ascii_case(attr))
                {
                    value.push_str("; ");
                    value.push_str(attr);
                }
            }
            if port != 443
                && !s
                    .split(';')
                    .skip(1)
                    .any(|a| a.trim().eq_ignore_ascii_case("path=/"))
            {
                value.push_str("; Path=/");
            }
            HeaderValue::from_str(&value).ok()
        })
        .collect::<Vec<_>>();
    h.remove(SET_COOKIE);
    for v in values {
        h.append(SET_COOKIE, v);
    }
    h.remove("clear-site-data");
    h.remove("alt-svc");
    h.remove("access-control-allow-origin");
    h.remove("access-control-allow-credentials");
    h.insert("x-frame-options", HeaderValue::from_static("DENY"));
}

#[derive(Serialize)]
struct Row {
    id: String,
    online: bool,
    disabled: bool,
    ticket: String,
    port: u16,
}
fn dashboard(app: &App, key: &str) -> Result<Vec<Row>, StatusCode> {
    let mut rt = app.inner.lock().unwrap();
    rt.expire();
    let crate::Runtime {
        sessions,
        security,
        links,
        ..
    } = &mut *rt;
    let session = sessions.get_mut(key).ok_or(AUTH)?;
    let mut rows = Vec::new();
    for id in app.config.devices.keys() {
        let online = links.contains_key(id);
        let disabled = security.disabled.contains(id);
        let ticket = if online && !disabled {
            let entry = session.tickets.entry(id.clone()).or_default();
            if entry.1 <= now() + 15 {
                *entry = (common::token(), now() + 180);
            }
            entry.0.clone()
        } else {
            String::new()
        };
        rows.push(Row {
            id: id.clone(),
            online,
            disabled,
            port: app.config.ports[id],
            ticket,
        });
    }
    Ok(rows)
}

#[derive(Deserialize)]
struct Change {
    id: String,
}
async fn latency(app: &App, key: &str, id: &str) -> WebResult {
    let (link, stop) = {
        let mut rt = app.inner.lock().unwrap();
        rt.expire();
        let stop = rt.sessions.get(key).ok_or(AUTH)?.stop.child_token();
        (rt.reserve_probe(id)?, stop)
    };
    let ms = link.probe(stop).await?;
    Ok((
        StatusCode::NO_CONTENT,
        [("x-relay-upstream-ms", ms.to_string())],
    )
        .into_response())
}

async fn change(app: App, key: String, id: String, disable: bool) -> WebResult {
    tokio::task::spawn_blocking(move || {
        let mut rt = app.inner.lock().unwrap();
        rt.expire();
        if !rt.sessions.contains_key(&key) {
            return Err(AUTH);
        }
        if !app.config.devices.contains_key(&id) {
            return Err(StatusCode::NOT_FOUND);
        }
        if disable {
            rt.security.disabled.insert(id.clone());
            if let Some(link) = rt.links.remove(&id) {
                link.stop.cancel();
            }
            for session in rt.sessions.values_mut() {
                session.tickets.remove(&id);
                if let Some(grant) = session.grants.remove(&id) {
                    grant.stop.cancel();
                }
            }
        } else {
            rt.security.disabled.remove(&id);
        }
        if let Err(e) = rt.security.save(&app.path) {
            eprintln!("保存停用状态失败: {e}");
            rt.security.disabled.insert(id);
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
        Ok(StatusCode::NO_CONTENT.into_response())
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
}

pub(crate) async fn form<T: serde::de::DeserializeOwned + Send + 'static>(
    req: Request,
) -> Result<T, StatusCode> {
    let Form(data) =
        tokio::time::timeout(Duration::from_secs(8), Form::<T>::from_request(req, &()))
            .await
            .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
            .map_err(|_| StatusCode::BAD_REQUEST)?;
    Ok(data)
}
// No public landing page, browser login, or ambient admin cookie. Origin
// restricts WebViews; authorization is the signed challenge / bearer, not CORS.
async fn control(app: App, req: Request, ip: IpAddr) -> WebResult {
    if header(req.headers(), "origin") != DASHBOARD {
        return Err(DENY);
    }
    if req.method() == Method::OPTIONS {
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    if req.method() != Method::POST {
        return Err(DENY);
    }
    let path = req.uri().path().strip_prefix(API).ok_or(DENY)?.to_string();
    let key = header(req.headers(), "authorization")
        .strip_prefix("Bearer ")
        .unwrap_or_default()
        .to_owned();
    match path.as_str() {
        "/key/challenge" => Ok(trust::challenge(&app, ip)?.into_response()),
        "/key/login" => {
            let session = trust::login(app.clone(), ip, form(req).await?).await?;
            let rows = dashboard(&app, &session)?;
            Ok(Json(serde_json::json!({"session":session,"rows":rows})).into_response())
        }
        "/devices" => Ok(Json(dashboard(&app, &key)?).into_response()),
        "/latency" => latency(&app, &key, &form::<Change>(req).await?.id).await,
        "/disable" | "/enable" => {
            change(app, key, form::<Change>(req).await?.id, path == "/disable").await
        }
        "/logout" => {
            app.inner
                .lock()
                .unwrap()
                .sessions
                .remove(&key)
                .ok_or(AUTH)?;
            Ok(StatusCode::NO_CONTENT.into_response())
        }
        _ => Err(StatusCode::NOT_FOUND),
    }
}

#[derive(Deserialize)]
struct Ticket {
    ticket: String,
}
fn redeem(app: &App, id: String, ticket: String) -> WebResult {
    let mut rt = app.inner.lock().unwrap();
    rt.expire();
    if !rt.links.contains_key(&id) || rt.security.disabled.contains(&id) {
        return Err(DENY);
    }
    let t = now();
    let session = rt
        .sessions
        .values_mut()
        .find(|s| {
            s.tickets
                .get(&id)
                .is_some_and(|(v, exp)| *exp > t && *v == ticket)
        })
        .ok_or(DENY)?;
    session.tickets.remove(&id);
    let name = device_cookie(app.config.ports[&id]);
    let grant = session.grants.entry(id).or_insert_with(|| crate::Grant {
        key: common::token(),
        stop: session.stop.child_token(),
        assist_until: 0,
    });
    grant.assist_until = t + 30;
    let response = {
        // Strict cookies do not follow a cross-site POST -> 303 chain. Finish the
        // navigation at the device origin before starting the clean GET.
        let nonce = common::token();
        let html = format!(
            r#"<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><meta name="color-scheme" content="light dark"><script nonce="{nonce}">location.replace('/')</script>"#
        );
        let mut res = axum::response::Html(html).into_response();
        res.headers_mut().insert(CONTENT_SECURITY_POLICY,format!("default-src 'none'; script-src 'nonce-{nonce}'; frame-ancestors 'none'; base-uri 'none'").parse().unwrap());
        res.headers_mut()
            .insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
        res
    };
    Ok(set_cookie(
        response,
        &name,
        &grant.key,
        session.expires.saturating_sub(t),
    ))
}

// Adapt only the known, uncompressed HTML login screen. All successful
// responses (including SSE/WS) and other hosts' API errors stay streaming.
async fn assist_pairing(response: Response) -> WebResult {
    const LIMIT: usize = 256 * 1024;
    let headers = response.headers();
    if response.status() != AUTH
        || !header(headers, "content-type").starts_with("text/html")
        || headers.contains_key(CONTENT_ENCODING)
        || header(headers, "content-length")
            .parse::<usize>()
            .is_ok_and(|n| n > LIMIT)
    {
        return Ok(response);
    }
    let (mut parts, body) = response.into_parts();
    let bytes = tokio::time::timeout(Duration::from_secs(10), axum::body::to_bytes(body, LIMIT))
        .await
        .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    if let Ok(html) = std::str::from_utf8(&bytes) {
        if html.contains("<dsh-device-pairing>")
            && html.contains("id=\"auth-card\"")
            && html.contains("</head>")
        {
            let page = html.replacen(
                "</head>",
                concat!(include_str!("harness.html"), "</head>"),
                1,
            );
            parts.headers.remove(CONTENT_LENGTH);
            parts.headers.remove(ETAG);
            parts
                .headers
                .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
            return Ok(Response::from_parts(parts, page.into()));
        }
    }
    Ok(Response::from_parts(parts, bytes.into()))
}

pub(crate) async fn device(app: App, mut req: Request, id: String, host: &str) -> WebResult {
    let h = req.headers();
    let origin = header(h, "origin");
    if req.method() == Method::POST && req.uri().path() == "/_relay/open" && origin == DASHBOARD {
        return redeem(&app, id, form::<Ticket>(req).await?.ticket);
    }
    // Reject cross-site writes and WS before the agent rewrites Origin.
    if (h.contains_key(ORIGIN)
        || proxy::is_ws(&req)
        || !matches!(*req.method(), Method::GET | Method::HEAD))
        && origin != format!("https://{host}")
    {
        return Err(DENY);
    }
    if matches!(header(h, "sec-fetch-site"), "cross-site" | "same-site")
        && header(h, "sec-fetch-mode") != "navigate"
    {
        return Err(DENY);
    }
    let port = app.config.ports[&id];
    let key = cookie(h, &device_cookie(port));
    // Some Android WebViews omit Fetch Metadata. Never consume the one-shot
    // intent on a background API request or unsupported (e.g. iframe) destination.
    let navigation = match (header(h, "sec-fetch-dest"), header(h, "sec-fetch-mode")) {
        ("document", "navigate") => true,
        ("", "") => header(h, "accept").contains("text/html"),
        _ => false,
    };
    let document = req.method() == Method::GET
        && req.uri() == "/"
        && navigation
        && header(h, "sec-fetch-site") != "cross-site";
    let (link, stop, assist) = {
        let mut rt = app.inner.lock().unwrap();
        rt.expire();
        let Some(grant) = rt
            .sessions
            .values_mut()
            .filter_map(|s| s.grants.get_mut(&id))
            .find(|g| g.key == key)
        else {
            return Err(AUTH);
        };
        let stop = grant.stop.clone();
        let assist = document && std::mem::take(&mut grant.assist_until) > now();
        let Some(link) = rt.links.get(&id) else {
            return Ok((
                StatusCode::SERVICE_UNAVAILABLE,
                "设备离线，请返回看板查看连接状态。",
            )
                .into_response());
        };
        (link.clone(), stop, assist)
    };
    if assist {
        req.headers_mut()
            .insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    }
    strip_private(req.headers_mut(), port);
    let stream = link.open().await?;
    let mut response = tokio::time::timeout(
        Duration::from_secs(120),
        proxy::forward(req, stream.compat(), stop),
    )
    .await
    .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
    .map_err(|_| StatusCode::BAD_GATEWAY)?;
    clean_response(response.headers_mut(), port);
    if assist {
        return assist_pairing(response).await;
    }
    Ok(response)
}

async fn dispatch(app: App, req: Request, host: &str) -> WebResult {
    let ip: IpAddr = header(req.headers(), "x-real-ip")
        .parse()
        .map_err(|_| DENY)?;
    if header(req.headers(), "x-forwarded-proto") != "https"
        || req.headers().get_all(ORIGIN).iter().count() > 1
    {
        return Err(DENY);
    }
    if host == app.config.gateway {
        if let Some(id) = req
            .uri()
            .path()
            .strip_prefix(tunnel::ENDPOINT)
            .map(str::to_string)
        {
            return link::connect(app, req, id);
        }
        if req.uri().path().starts_with("/_relay/v3/") {
            return control(app, req, ip.to_canonical()).await;
        }
    }
    let id = app
        .config
        .devices
        .keys()
        .find(|id| app.config.host(id) == host)
        .cloned()
        .ok_or(DENY)?;
    device(app, req, id, host).await
}
pub async fn handle(State(app): State<App>, req: Request) -> Response {
    let host = header(req.headers(), "host").to_ascii_lowercase();
    let control = host == app.config.gateway
        && req.uri().path().starts_with("/_relay/v3/")
        && header(req.headers(), "origin") == DASHBOARD;
    let mut response = dispatch(app, req, &host)
        .await
        .unwrap_or_else(IntoResponse::into_response);
    let h = response.headers_mut();
    if control {
        h.insert(
            ACCESS_CONTROL_ALLOW_ORIGIN,
            HeaderValue::from_static(DASHBOARD),
        );
        h.insert(
            ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static("POST"),
        );
        h.insert(
            ACCESS_CONTROL_ALLOW_HEADERS,
            HeaderValue::from_static("authorization,content-type"),
        );
        h.insert(
            ACCESS_CONTROL_EXPOSE_HEADERS,
            HeaderValue::from_static("x-relay-upstream-ms"),
        );
        h.insert(ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("600"));
        h.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
        h.insert(
            CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'none'; frame-ancestors 'none'"),
        );
    }
    h.insert(
        "permissions-policy",
        HeaderValue::from_static("camera=(), microphone=(), geolocation=()"),
    );
    h.entry(CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("private, no-store"));
    response
}
