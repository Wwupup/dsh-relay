use crate::{
    web::{header, Request, Response, WebResult},
    App,
};
use axum::body::Body;
use common::{
    proxy,
    tunnel::{self, Mux},
};
use futures_util::future::poll_fn;
use http::{header::*, StatusCode};
use hyper_util::rt::TokioIo;
use std::{
    task::{ready, Poll},
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use tokio::{
    sync::{mpsc, oneshot},
    time::timeout,
};
use tokio_tungstenite::{
    tungstenite::{handshake::server::create_response_with_body, protocol::Role},
    WebSocketStream,
};
use tokio_util::compat::FuturesAsyncReadCompatExt;
use tokio_util::sync::CancellationToken;

type Reply = oneshot::Sender<yamux::Stream>;
#[derive(Clone)]
pub struct Link {
    queue: mpsc::Sender<Reply>,
    pub stop: CancellationToken,
    last_probe: Option<Instant>,
}
impl crate::Runtime {
    // Shared across authenticated sessions and the local administration socket.
    // Rate limit only diagnostics, never the user's HTTP/WS streams.
    pub fn reserve_probe(&mut self, id: &str) -> Result<Link, StatusCode> {
        if self.security.disabled.contains(id) {
            return Err(StatusCode::FORBIDDEN);
        }
        let link = self
            .links
            .get_mut(id)
            .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
        if link
            .last_probe
            .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
        {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        link.last_probe = Some(Instant::now());
        Ok(link.clone())
    }
}
impl Link {
    // Always build a fresh anonymous request. A 401 from Harness is a successful
    // round trip; never redeem a ticket or relay any upstream data to the caller.
    pub async fn probe(&self, stop: CancellationToken) -> Result<u128, StatusCode> {
        let _guard = stop.clone().drop_guard();
        let start = Instant::now();
        let probe = async {
            let stream = self.open().await?;
            let req = http::Request::head("/")
                .header(HOST, "localhost")
                .body(Body::empty())
                .unwrap();
            let res = proxy::forward(req, stream.compat(), stop.clone())
                .await
                .map_err(|_| StatusCode::BAD_GATEWAY)?;
            if res.status().is_server_error() {
                return Err(StatusCode::BAD_GATEWAY);
            }
            Ok(start.elapsed().as_millis())
        };
        tokio::select! {
            _ = stop.cancelled() => Err(StatusCode::UNAUTHORIZED),
            _ = self.stop.cancelled() => Err(StatusCode::SERVICE_UNAVAILABLE),
            result = timeout(Duration::from_secs(5), probe) => result.map_err(|_| StatusCode::GATEWAY_TIMEOUT)?,
        }
    }

    pub async fn open(&self) -> Result<yamux::Stream, StatusCode> {
        let (tx, rx) = oneshot::channel();
        self.queue
            .try_send(tx)
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        timeout(Duration::from_secs(5), rx)
            .await
            .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
            .map_err(|_| StatusCode::BAD_GATEWAY)
    }
}

// Only the gateway is allowed to open streams. Keep polling inbound even
// while outbound is idle so flow-control updates and data can progress.
async fn drive(mut mux: Mux, mut rx: mpsc::Receiver<Reply>) {
    let mut pending = None;
    loop {
        let Some((reply, stream)) = poll_fn(|cx| {
            if mux.poll_next_inbound(cx).is_ready() {
                return Poll::Ready(None);
            }
            if pending.is_none() {
                pending = ready!(rx.poll_recv(cx));
            }
            if pending.is_none() {
                return Poll::Ready(None);
            }
            let stream = ready!(mux.poll_new_outbound(cx));
            Poll::Ready(pending.take().zip(stream.ok()))
        })
        .await
        else {
            break;
        };
        let _ = reply.send(stream);
    }
}

pub fn connect(app: App, mut req: Request, id: String) -> WebResult {
    let deny = StatusCode::FORBIDDEN;
    let expected = app.config.devices.get(&id).ok_or(deny)?;
    let supplied = header(req.headers(), "authorization")
        .strip_prefix("Bearer ")
        .ok_or(deny)?;
    if req.headers().contains_key(ORIGIN)
        || !bool::from(supplied.as_bytes().ct_eq(expected.as_bytes()))
    {
        return Err(deny);
    }
    let response: Response =
        create_response_with_body(&req, Body::empty).map_err(|_| StatusCode::BAD_REQUEST)?;
    let (queue, rx) = mpsc::channel(64);
    let link = Link {
        queue,
        last_probe: None,
        stop: CancellationToken::new(),
    };
    {
        let mut rt = app.inner.lock().unwrap();
        if rt.security.disabled.contains(&id) {
            return Err(deny);
        }
        if rt.links.contains_key(&id) {
            return Err(StatusCode::CONFLICT);
        }
        rt.links.insert(id.clone(), link.clone());
    }
    let upgrade = hyper::upgrade::on(&mut req);
    tokio::spawn(async move {
        let run = async {
            let Ok(Ok(io)) = timeout(Duration::from_secs(5), upgrade).await else {
                return;
            };
            let ws = WebSocketStream::from_raw_socket(
                TokioIo::new(io),
                Role::Server,
                Some(tunnel::ws_config()),
            )
            .await;
            let (mux, pump) = tunnel::attach(ws, yamux::Mode::Client);
            eprintln!("设备 {id} 已连接");
            tokio::select! { _=drive(mux,rx)=>{}, _=pump=>{} }
        };
        tokio::select! { _=link.stop.cancelled()=>{}, _=run=>{} }
        let mut rt = app.inner.lock().unwrap();
        if rt
            .links
            .get(&id)
            .is_some_and(|l| l.queue.same_channel(&link.queue))
        {
            rt.links.remove(&id);
        }
        eprintln!("设备 {id} 已断开");
    });
    Ok(response)
}
