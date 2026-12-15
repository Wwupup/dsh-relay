use anyhow::{ensure, Result};
pub use axum_core::body::Body;
use http::{header::*, HeaderMap, HeaderValue, Method, Request, Response, StatusCode, Version};
use hyper::{client::conn::http1, upgrade};
use hyper_util::rt::TokioIo;
use tokio::io::{copy_bidirectional, AsyncRead, AsyncWrite};
use tokio_util::sync::CancellationToken;

pub fn is_ws<B>(req: &Request<B>) -> bool {
    req.method() == Method::GET
        && req
            .headers()
            .get(UPGRADE)
            .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"websocket"))
        && req
            .headers()
            .get_all(CONNECTION)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .any(|v| v.trim().eq_ignore_ascii_case("upgrade"))
}

fn hop_headers(h: &mut HeaderMap, ws: bool) {
    let names: Vec<HeaderName> = h
        .get_all(CONNECTION)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .filter_map(|v| v.trim().parse().ok())
        .collect();
    for name in names {
        h.remove(name);
    }
    for name in [
        "connection",
        "upgrade",
        "keep-alive",
        "proxy-connection",
        "proxy-authenticate",
        "proxy-authorization",
        "te",
        "trailer",
        "transfer-encoding",
    ] {
        h.remove(name);
    }
    if ws {
        h.insert(CONNECTION, HeaderValue::from_static("Upgrade"));
        h.insert(UPGRADE, HeaderValue::from_static("websocket"));
    }
}

pub fn local_headers(h: &mut HeaderMap, port: u16) {
    let names: Vec<_> = h
        .keys()
        .filter(|n| n.as_str().starts_with("x-forwarded-"))
        .cloned()
        .collect();
    for name in names {
        h.remove(name);
    }
    for name in ["forwarded", "x-real-ip", "referer"] {
        h.remove(name);
    }
    h.insert(HOST, format!("127.0.0.1:{port}").parse().unwrap());
    h.insert(ORIGIN, format!("http://127.0.0.1:{port}").parse().unwrap());
}

// One request per logical stream. Hyper forwards bodies on demand, including
// unbounded SSE; on 101 both buffered upgrade tails are preserved by TokioIo.
pub async fn forward<T>(
    mut req: Request<Body>,
    io: T,
    stop: CancellationToken,
) -> Result<Response<Body>>
where
    T: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    ensure!(
        req.method() != Method::CONNECT
            && req.uri().scheme().is_none()
            && req.uri().authority().is_none()
            && req.uri().path().starts_with('/'),
        "invalid target"
    );
    let ws = is_ws(&req);
    ensure!(
        ws || !req.headers().contains_key(UPGRADE),
        "unsupported upgrade"
    );
    let browser = ws.then(|| upgrade::on(&mut req));
    hop_headers(req.headers_mut(), ws);
    *req.version_mut() = Version::HTTP_11;
    let (mut sender, conn) = http1::handshake(TokioIo::new(io)).await?;
    let cancel = stop.clone();
    tokio::spawn(async move {
        tokio::select! { _=cancel.cancelled()=>{}, _=conn.with_upgrades()=>{} }
    });
    let mut res = sender.send_request(req).await?;
    let switched = res.status() == StatusCode::SWITCHING_PROTOCOLS;
    hop_headers(res.headers_mut(), switched);
    if switched {
        let Some(browser) = browser else {
            anyhow::bail!("unexpected 101")
        };
        let upstream = upgrade::on(&mut res);
        tokio::spawn(async move {
            tokio::select! { _=stop.cancelled()=>{}, _=async {
                if let Ok((a,b))=tokio::try_join!(browser,upstream) {
                    let _=copy_bidirectional(&mut TokioIo::new(a), &mut TokioIo::new(b)).await;
                }
            }=>{} }
        });
    }
    Ok(res.map(Body::new))
}
