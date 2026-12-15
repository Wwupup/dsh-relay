//! Integration test over real loopback sockets, with the same headers a TLS edge supplies.
use super::*;
use axum::{body::Body, response::IntoResponse};
use futures_util::{SinkExt, StreamExt};
use http::{header::*, Request, Response};
use http_body_util::BodyExt;
use hyper::body::Incoming;
use hyper_util::rt::TokioIo;
use std::net::SocketAddr;
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{
    client_async,
    tungstenite::{self, client::IntoClientRequest, protocol::Role, Message},
    WebSocketStream,
};

const ADMIN: &str = "192.0.2.111";
const HOME: &str = ADMIN;
const WORK: &str = "192.0.2.111:9443";
async fn listen(router: axum::Router) -> SocketAddr {
    let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = socket.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(socket, router).await.unwrap() });
    addr
}

async fn http(
    addr: SocketAddr,
    host: &str,
    path: &str,
    cookie: &str,
    body: Option<String>,
) -> Response<Incoming> {
    let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(
        TcpStream::connect(addr).await.unwrap(),
    ))
    .await
    .unwrap();
    tokio::spawn(conn);
    let control = matches!(
        path,
        "/key/login" | "/devices" | "/latency" | "/disable" | "/enable" | "/logout"
    );
    let path = if control {
        format!("/_relay/v3{path}")
    } else {
        path.into()
    };
    let mut r = Request::builder()
        .uri(&path)
        .header(HOST, host)
        .header(COOKIE, cookie)
        .header("x-real-ip", "192.0.2.3")
        .header("x-forwarded-proto", "https");
    if control {
        r = r.header(AUTHORIZATION, format!("Bearer {cookie}"));
    }
    if body.is_some() || control {
        let origin = if control || path == "/_relay/open" {
            "tauri.localhost"
        } else {
            host
        };
        r = r
            .method("POST")
            .header(ORIGIN, format!("https://{origin}"))
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded");
    }
    sender
        .send_request(r.body(Body::from(body.unwrap_or_default())).unwrap())
        .await
        .unwrap()
}
async fn ws(
    addr: SocketAddr,
    host: &str,
    path: &str,
    cookie: &str,
    token: &str,
) -> Result<WebSocketStream<TcpStream>, tungstenite::Error> {
    let mut r = format!("ws://{host}{path}").into_client_request().unwrap();
    let h = r.headers_mut();
    h.insert("x-real-ip", "192.0.2.3".parse().unwrap());
    h.insert("x-forwarded-proto", "https".parse().unwrap());
    if path.starts_with(common::tunnel::ENDPOINT) {
        h.insert(AUTHORIZATION, format!("Bearer {token}").parse().unwrap());
    } else {
        h.insert(ORIGIN, format!("https://{host}").parse().unwrap());
        h.insert(COOKIE, cookie.parse().unwrap());
    }
    Ok(client_async(r, TcpStream::connect(addr).await.unwrap())
        .await?
        .0)
}
fn session(r: &Response<Incoming>) -> String {
    let c = r.headers()[SET_COOKIE].to_str().unwrap();
    assert!(c.contains("Secure; HttpOnly; SameSite=Strict"));
    c.split(';').next().unwrap().into()
}
async fn open(addr: SocketAddr, admin: &str, host: &str) -> String {
    let list = http(addr, ADMIN, "/devices", admin, None).await;
    let json: serde_json::Value =
        serde_json::from_slice(&list.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let row = json
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["port"] == if host == HOME { 443 } else { 9443 })
        .unwrap();
    assert_eq!(row["online"], true);
    let ticket = format!("ticket={}", row["ticket"].as_str().unwrap());
    let r = http(addr, host, "/_relay/open", "", Some(ticket.clone())).await;
    assert_eq!(r.status(), 200);
    assert_eq!(
        http(addr, host, "/_relay/open", "", Some(ticket))
            .await
            .status(),
        403
    );
    session(&r)
}
async fn mock(mut req: web::Request) -> web::Response {
    if req.method() == http::Method::HEAD {
        assert_eq!(req.uri(), "/");
        assert!(!req.headers().contains_key(COOKIE));
        assert!(!req.headers().contains_key(AUTHORIZATION));
        assert_eq!(
            req.headers()[ORIGIN],
            format!("http://{}", req.headers()[HOST].to_str().unwrap())
        );
        assert!(req
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .is_empty());
        return (
            http::StatusCode::UNAUTHORIZED,
            [(SET_COOKIE, "test=private"), (LOCATION, "/not-for-browser")],
        )
            .into_response();
    }
    if req.uri().path() == "/" {
        return "DSH fixture".into_response();
    }
    if req.uri().path() == "/socket" {
        let res =
            tungstenite::handshake::server::create_response_with_body(&req, Body::empty).unwrap();
        let up = hyper::upgrade::on(&mut req);
        tokio::spawn(async move {
            let mut ws = WebSocketStream::from_raw_socket(
                TokioIo::new(up.await.unwrap()),
                Role::Server,
                None,
            )
            .await;
            while let Some(Ok(msg)) = ws.next().await {
                if ws.send(msg).await.is_err() {
                    break;
                }
            }
        });
        return res;
    }
    if req.uri().path() == "/sse" {
        let body = futures_util::stream::iter([Ok::<_, std::io::Error>("data: ready\n\n")])
            .chain(futures_util::stream::pending());
        return (
            [(CONTENT_TYPE, "text/event-stream")],
            Body::from_stream(body),
        )
            .into_response();
    }
    let h = req.headers();
    let valid = h[HOST].to_str().unwrap().starts_with("127.0.0.1:")
        && h[ORIGIN] == format!("http://{}", h[HOST].to_str().unwrap())
        && !h.contains_key("x-real-ip")
        && !h.contains_key("x-forwarded-proto")
        && web::header(h, "cookie") == "dsh=keep"
        && req.uri() == "/future/a%2Fb?q=x%20y";
    if !valid {
        return http::StatusCode::BAD_REQUEST.into_response();
    }
    (
        [
            (SET_COOKIE, "__Host-RelayDevice=bad; Secure; Path=/"),
            (SET_COOKIE, "dsh=ok; Path=/"),
        ],
        req.into_body(),
    )
        .into_response()
}

#[tokio::test]
async fn end_to_end() {
    timeout(Duration::from_secs(40), exercise()).await.unwrap();
}
async fn exercise() {
    let (app, addr, store) = fixture().await;
    for path in ["/", "/login", "/guest/start", "/_relay/v2/authority"] {
        assert_eq!(http(addr, ADMIN, path, "", None).await.status(), 401);
    }
    let local = listen(axum::Router::new().fallback(mock)).await;
    let path = "/_relay/v1/tunnel/home";
    let token = &app.config.devices["home"];
    assert!(ws(addr, ADMIN, path, "", "invalid").await.is_err());
    assert_eq!(http(addr, ADMIN, "/devices", "", None).await.status(), 401);
    let tunnel = ws(addr, ADMIN, path, "", token).await.unwrap();
    let agent = tokio::spawn(relay_agent::serve(tunnel, local.port()));
    assert!(ws(addr, ADMIN, path, "", token).await.is_err());
    let admin = common::token();
    app.inner.lock().unwrap().sessions.insert(
        admin.clone(),
        Session {
            owner: "test".into(),
            expires: auth::now() + 100,
            stop: Default::default(),
            tickets: Default::default(),
            grants: Default::default(),
        },
    );
    let probe = "/latency";
    let ping = |id: &str| Some(format!("id={id}"));
    assert_eq!(
        http(addr, ADMIN, probe, "", ping("home")).await.status(),
        401
    );

    assert_eq!(
        http(addr, ADMIN, probe, &admin, ping("work"))
            .await
            .status(),
        503
    );
    let forged = Request::post("/_relay/v3/latency")
        .header(HOST, ADMIN)
        .header(ORIGIN, format!("https://{HOME}"))
        .header(COOKIE, &admin)
        .header("x-real-ip", "192.0.2.3")
        .header("x-forwarded-proto", "https")
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from("id=home"))
        .unwrap();
    assert_eq!(
        web::handle(axum::extract::State(app.clone()), forged)
            .await
            .status(),
        403
    );
    let measured = http(
        addr,
        ADMIN,
        probe,
        &admin,
        Some("id=home&path=/socket".into()),
    )
    .await;
    assert_eq!(measured.status(), 204);
    assert!(measured.headers()["x-relay-upstream-ms"]
        .to_str()
        .unwrap()
        .parse::<u128>()
        .is_ok());
    assert!(!measured.headers().contains_key(SET_COOKIE));
    assert!(!measured.headers().contains_key(LOCATION));
    assert_eq!(measured.headers()[CACHE_CONTROL], "private, no-store");
    assert_eq!(
        http(addr, ADMIN, probe, &admin, ping("home"))
            .await
            .status(),
        429
    );
    let device = open(addr, &admin, HOME).await;
    assert_eq!(http(addr, WORK, "/test", &device, None).await.status(), 401);
    let mut sse = http(addr, HOME, "/sse", &device, None).await;
    assert_eq!(sse.status(), 200);
    let first = sse
        .body_mut()
        .frame()
        .await
        .unwrap()
        .unwrap()
        .into_data()
        .unwrap();
    assert_eq!(first, "data: ready\n\n");
    let mut socket = ws(addr, HOME, "/socket", &device, "").await.unwrap();
    let msg = Message::text("你好");
    socket.send(msg.clone()).await.unwrap();
    assert_eq!(socket.next().await.unwrap().unwrap(), msg);
    let body = "0123456789".repeat(140000);
    let r = http(
        addr,
        HOME,
        "/future/a%2Fb?q=x%20y",
        &format!("{device}; dsh=keep"),
        Some(body.clone()),
    )
    .await;
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers().get_all(SET_COOKIE).iter().count(), 1);
    assert_eq!(r.headers()[SET_COOKIE], "dsh=ok; Path=/; Secure; HttpOnly");
    assert_eq!(r.into_body().collect().await.unwrap().to_bytes(), body);
    let work_tunnel = ws(
        addr,
        ADMIN,
        "/_relay/v1/tunnel/work",
        "",
        &app.config.devices["work"],
    )
    .await
    .unwrap();
    tokio::spawn(relay_agent::serve(work_tunnel, local.port()));
    let work = open(addr, &admin, WORK).await;
    let both = format!("{device}; {work}; dsh=wrong; __Host-RelayJar-9443-dsh=keep");
    let r = http(
        addr,
        WORK,
        "/future/a%2Fb?q=x%20y",
        &both,
        Some("test".into()),
    )
    .await;
    assert_eq!(r.status(), 200);
    assert_eq!(
        r.headers()[SET_COOKIE],
        "__Host-RelayJar-9443-dsh=ok; Path=/; Secure; HttpOnly"
    );
    let both = format!("{device}; {work}; dsh=keep; __Host-RelayJar-9443-dsh=wrong");
    assert_eq!(
        http(
            addr,
            HOME,
            "/future/a%2Fb?q=x%20y",
            &both,
            Some("test".into())
        )
        .await
        .status(),
        200
    );
    assert_eq!(
        http(addr, ADMIN, "/disable", &admin, Some("id=home".into()))
            .await
            .status(),
        204
    );
    assert!(auth::Security::read(&store)
        .unwrap()
        .disabled
        .contains("home"));
    assert_eq!(
        http(addr, ADMIN, probe, &admin, ping("home"))
            .await
            .status(),
        403
    );
    assert!(agent.await.unwrap().is_err());
    assert!(!matches!(socket.next().await, Some(Ok(Message::Text(_)))));
    assert!(ws(addr, ADMIN, path, "", token).await.is_err());
    assert_eq!(
        http(addr, ADMIN, "/enable", &admin, Some("id=home".into()))
            .await
            .status(),
        204
    );
    let tunnel = ws(addr, ADMIN, path, "", token).await.unwrap();
    tokio::spawn(relay_agent::serve(tunnel, local.port()));
    assert_eq!(http(addr, HOME, "/sse", &device, None).await.status(), 401);
    let fresh = open(addr, &admin, HOME).await;
    let mut socket = ws(addr, HOME, "/socket", &fresh, "").await.unwrap();
    assert_eq!(
        http(addr, ADMIN, "/logout", &admin, Some(String::new()))
            .await
            .status(),
        204
    );
    assert_eq!(
        http(addr, ADMIN, probe, &admin, ping("home"))
            .await
            .status(),
        401
    );
    assert!(socket.next().await.is_none_or(|r| r.is_err()));
    assert_eq!(http(addr, HOME, "/sse", &fresh, None).await.status(), 401);
    std::fs::remove_file(store).unwrap();
}

async fn fixture() -> (App, SocketAddr, PathBuf) {
    let store = std::env::temp_dir().join(format!("relay-{}.state", common::token()));
    let config = Config {
        gateway: ADMIN.into(),
        listen_port: 17890,
        ports: [("home".into(), 443), ("work".into(), 9443)].into(),
        devices: [
            ("home".into(), common::token()),
            ("work".into(), common::token()),
        ]
        .into(),
    };
    let app = Gateway::load(config, store.clone()).unwrap();
    let addr = listen(router(app.clone())).await;
    (app, addr, store)
}

#[cfg(unix)]
async fn bearer(r: Response<Incoming>) -> String {
    assert_eq!(r.status(), 200);
    assert!(!r.headers().contains_key(SET_COOKIE));
    let body: serde_json::Value =
        serde_json::from_slice(&r.into_body().collect().await.unwrap().to_bytes()).unwrap();
    body["session"].as_str().unwrap().into()
}
#[cfg(unix)]
#[tokio::test]
async fn trusted_signature_replay_persistence_and_revocation() {
    use ring::{
        digest,
        rand::SystemRandom,
        signature::{self, KeyPair},
    };
    use tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
        net::UnixStream,
    };
    let (app, addr, store) = fixture().await;
    admin::listen(&app).unwrap();
    let path = store.with_extension("sock");
    let mut cli = BufReader::new(UnixStream::connect(&path).await.unwrap());
    cli.write_all(b"PAIR3\n").await.unwrap();
    let mut invite = String::new();
    cli.read_line(&mut invite).await.unwrap();
    let (invite, payload) = invite.trim().split_once(' ').unwrap();
    let qr = payload
        .strip_prefix(&format!("DSH3:{ADMIN}:"))
        .unwrap()
        .to_ascii_lowercase();
    assert_eq!(qr.len(), 64);
    let rng = SystemRandom::new();
    let alg = &signature::ECDSA_P256_SHA256_ASN1_SIGNING;
    let pkcs8 = signature::EcdsaKeyPair::generate_pkcs8(alg, &rng).unwrap();
    let key = signature::EcdsaKeyPair::from_pkcs8(alg, pkcs8.as_ref(), &rng).unwrap();
    let public = key.public_key().as_ref();
    let id = hex::encode(digest::digest(&digest::SHA256, public));
    let proof = |code: &str| {
        let nonce = trust::challenge(&app, "192.0.2.3".parse().unwrap()).unwrap();
        let msg = format!("DSH Relay v1\nhttps://{ADMIN}\n{nonce}\n{code}");
        let sig = key.sign(&rng, msg.as_bytes()).unwrap();
        format!(
            "nonce={nonce}&key={}&signature={}&code={code}",
            hex::encode(public),
            hex::encode(sig.as_ref())
        )
    };
    let data = proof(invite.trim());
    let signed = data.clone();
    let attempt =
        tokio::spawn(async move { http(addr, ADMIN, "/key/login", "", Some(signed)).await });
    let mut presented = String::new();
    timeout(Duration::from_secs(3), cli.read_line(&mut presented))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(presented.trim(), format!("PIN {id} 个人设备"));
    assert!(!attempt.is_finished());
    assert_eq!(
        http(addr, ADMIN, "/key/login", "", Some(proof("")))
            .await
            .status(),
        401
    );
    cli.write_all(b"YES\n").await.unwrap();
    let cookie = bearer(attempt.await.unwrap()).await;
    assert_eq!(
        http(addr, ADMIN, "/key/login", "", Some(data))
            .await
            .status(),
        403
    );
    assert_eq!(
        http(addr, ADMIN, "/key/login", "", Some(proof(invite.trim())))
            .await
            .status(),
        401
    );
    assert_eq!(
        http(addr, ADMIN, "/key/login", "", Some(proof(&qr)))
            .await
            .status(),
        401
    );
    let mut invalid = proof("");
    invalid.push('1');
    assert_eq!(
        http(addr, ADMIN, "/key/login", "", Some(invalid))
            .await
            .status(),
        401
    );
    let other = bearer(http(addr, ADMIN, "/key/login", "", Some(proof(""))).await).await;
    assert!(auth::Security::read(&store)
        .unwrap()
        .trusted
        .contains_key(&id));
    let local = listen(axum::Router::new().fallback(mock)).await;
    let tunnel = ws(
        addr,
        ADMIN,
        "/_relay/v1/tunnel/home",
        "",
        &app.config.devices["home"],
    )
    .await
    .unwrap();
    tokio::spawn(relay_agent::serve(tunnel, local.port()));
    assert_eq!(
        http(addr, ADMIN, "/devices", &cookie, None).await.status(),
        401
    );
    let grant = open(addr, &other, HOME).await;
    let mut socket = ws(addr, HOME, "/socket", &grant, "").await.unwrap();
    let mut cli = BufReader::new(UnixStream::connect(&path).await.unwrap());
    cli.write_all(format!("MANAGE\n{id}\n").as_bytes())
        .await
        .unwrap();
    let mut result = String::new();
    cli.read_line(&mut result).await.unwrap();
    assert!(result.contains(&id));
    result.clear();
    cli.read_line(&mut result).await.unwrap();
    assert_eq!(result, "OK\n");
    assert!(timeout(Duration::from_secs(3), socket.next())
        .await
        .unwrap()
        .is_none_or(|r| r.is_err()));
    for admin in [cookie, other] {
        assert_eq!(
            http(addr, ADMIN, "/devices", &admin, None).await.status(),
            401
        );
    }
    assert_eq!(
        http(addr, ADMIN, "/key/login", "", Some(proof("")))
            .await
            .status(),
        401
    );
    assert!(auth::Security::read(&store).unwrap().trusted.is_empty());
    std::fs::remove_file(store).unwrap();
    std::fs::remove_file(path).unwrap();
}

#[test]
fn device_label_is_terminal_safe() {
    assert_eq!(
        trust::display_name("王的 Honor V20\n\r\u{202e}\x1b"),
        "王的 Honor V20"
    );
    assert_eq!(trust::display_name("\r\t "), "个人设备");
    assert_eq!(trust::display_name(&"你".repeat(40)).chars().count(), 32);
}

// Optional public login HTML and script, replayed offline. No real pairing endpoint.
#[cfg(unix)]
async fn browser_fixture(req: web::Request) -> web::Response {
    // Isolated SessionFace fixture. Only the known synthetic session is valid.
    if req.uri().path() == "/api/session/cancel" {
        assert_eq!(req.method(), http::Method::POST);
        assert_eq!(
            req.headers()[ORIGIN],
            format!("http://{}", req.headers()[HOST].to_str().unwrap())
        );
        let request: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(req.into_body(), 2048).await.unwrap())
                .unwrap();
        assert_eq!(request["method"], "session/cancel");
        assert_eq!(
            request["payload"]["args"]["request"]["sessionId"],
            "touch-test"
        );
        return axum::Json(serde_json::json!({
            "type":"server-response", "rpcId":request["rpcId"],
            "result":{"ok":true,"value":{"accepted":true}}
        }))
        .into_response();
    }
    if let Some(dir) = std::env::var_os("DSH_LOGIN_FIXTURE") {
        let dir = Path::new(&dir);
        match req.uri().path() {
            "/" if !web::header(req.headers(), "cookie").contains("fixture=ok") => {
                let page = std::fs::read_to_string(dir.join("index.html")).unwrap();
                return (http::StatusCode::UNAUTHORIZED, [(CONTENT_SECURITY_POLICY, "default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; form-action 'self'; base-uri 'self'; frame-ancestors 'none'")], axum::response::Html(page)).into_response();
            }
            "/pairing/client.js" => {
                return (
                    [(CONTENT_TYPE, "text/javascript")],
                    std::fs::read(dir.join("client.js")).unwrap(),
                )
                    .into_response()
            }
            "/pairing/request" => {
                let mut data: serde_json::Value = serde_json::from_slice(
                    &axum::body::to_bytes(req.into_body(), 4096).await.unwrap(),
                )
                .unwrap();
                data["code"] = "ABCD2345".into();
                data["authority"] = "fixture".into();
                data["sourceIp"] = serde_json::Value::Null;
                data["expiresInMs"] = 60000.into();
                data["pollIntervalMs"] = 1200.into();
                return axum::Json(data).into_response();
            }
            "/pairing/status" => {
                return (
                    [(
                        SET_COOKIE,
                        "fixture=ok; Path=/; HttpOnly; Secure; SameSite=Strict",
                    )],
                    axum::Json(serde_json::json!({"status":"completed"})),
                )
                    .into_response()
            }
            _ => {}
        }
    }
    mock(req).await
}

// Optional browser regression test. Uses only synthetic accounts and loopback sockets.
#[cfg(unix)]
#[tokio::test]
#[ignore = "requires Node and Playwright Chromium"]
async fn mobile_browser() {
    let (fixture, _, store) = fixture().await;
    let mut cfg = fixture.config.clone();
    cfg.devices.remove("work");
    cfg.ports.remove("work");
    let app = Gateway::load(cfg, store.clone()).unwrap();
    let addr = listen(router(app.clone())).await;
    let local = listen(axum::Router::new().fallback(browser_fixture)).await;
    let tunnel = ws(
        addr,
        ADMIN,
        "/_relay/v1/tunnel/home",
        "",
        &app.config.devices["home"],
    )
    .await
    .unwrap();
    tokio::spawn(relay_agent::serve(tunnel, local.port()));
    admin::listen(&app).unwrap();
    let socket = store.with_extension("sock");
    let status = tokio::task::spawn_blocking(move || {
        std::process::Command::new("node")
            .arg("../../mobile/tests/browser.cjs")
            .env("TEST_PORT", addr.port().to_string())
            .env("TEST_SOCKET", socket)
            .status()
    })
    .await
    .unwrap()
    .unwrap();
    let _ = std::fs::remove_file(store.with_extension("sock"));
    let _ = std::fs::remove_file(store);
    assert!(status.success());
}

#[test]
fn ban_survives_restart_until_24_hours() {
    let path = std::env::temp_dir().join(format!("relay-{}.state", common::token()));
    let mut state = auth::Security::default();
    let addr = "192.0.2.57".parse().unwrap();
    for _ in 0..4 {
        assert_eq!(state.fail(addr, 123), 401);
    }
    assert!(!state.banned(addr, 123));
    assert_eq!(state.fail(addr, 123), 429);
    state.save(&path).unwrap();
    let mut restored = auth::Security::read(&path).unwrap();
    assert!(restored.banned(addr, 123 + 86399));
    assert!(!restored.banned(addr, 123 + 86400));
    std::fs::remove_file(path).unwrap();
}
#[tokio::test]
async fn device_ports_are_explicit_and_unique() {
    let (app, addr, _) = fixture().await;
    let mut cfg = app.config.clone();
    assert!(cfg.caddy().contains("https://192.0.2.111:9443"));
    for port in [443, 80, 8443, 9475] {
        cfg.ports.insert("work".into(), port);
        assert!(cfg.validate().is_err());
    }
    assert_eq!(
        http(addr, "192.0.2.111:9474", "/", "", None).await.status(),
        403
    );
}

// Only the disposable web profile started by scripts/test-linux.py is used.
#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "run with python3 scripts/test-linux.py and an installed DSH Web"]
async fn linux_dsh_web() {
    let port: u16 = std::env::var("DSH_TEST_PORT").unwrap().parse().unwrap();
    let (app, addr, _) = fixture().await;
    let tunnel = ws(
        addr,
        ADMIN,
        "/_relay/v1/tunnel/home",
        "",
        &app.config.devices["home"],
    )
    .await
    .unwrap();
    let agent = tokio::spawn(relay_agent::serve(tunnel, port));
    let admin = common::token();
    app.inner.lock().unwrap().sessions.insert(
        admin.clone(),
        Session {
            owner: "linux-smoke".into(),
            expires: auth::now() + 60,
            stop: Default::default(),
            tickets: Default::default(),
            grants: Default::default(),
        },
    );
    let device = open(addr, &admin, HOME).await;
    let direct = http(
        ([127, 0, 0, 1], port).into(),
        &format!("127.0.0.1:{port}"),
        "/",
        "",
        None,
    )
    .await;
    let relayed = http(addr, HOME, "/", &device, None).await;
    assert_eq!(direct.status(), relayed.status());
    assert!(matches!(relayed.status().as_u16(), 200 | 401));
    assert_eq!(
        direct.headers()[CONTENT_TYPE],
        relayed.headers()[CONTENT_TYPE]
    );
    let local = direct.into_body().collect().await.unwrap().to_bytes();
    let body = relayed.into_body().collect().await.unwrap().to_bytes();
    assert!(!body.is_empty());
    assert!(body == local, "DSH root changed while forwarding");
    if body.starts_with(b"dsh web authentication required") {
        eprintln!(
            "Legacy Web: auth URL required; transport passed, not compatible with in-app login"
        );
    } else {
        assert!(String::from_utf8_lossy(&body)
            .to_lowercase()
            .contains("<html"));
        eprintln!("DSH HTML via WS/Yamux: {} bytes", body.len());
    }
    agent.abort();
}
