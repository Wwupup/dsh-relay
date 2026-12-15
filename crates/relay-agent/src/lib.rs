use anyhow::{bail, Result};
use common::{
    proxy::{self, Body},
    tunnel,
};
use futures_util::future::poll_fn;
use http::{Request, Response, StatusCode};
use hyper::{body::Incoming, server::conn::http1, service::service_fn};
use hyper_util::rt::TokioIo;
use std::{convert::Infallible, net::Ipv4Addr, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
    time::timeout,
};
use tokio_tungstenite::WebSocketStream;
use tokio_util::{compat::FuturesAsyncReadCompatExt, sync::CancellationToken};

async fn local(
    req: Request<Incoming>,
    port: u16,
    stop: CancellationToken,
) -> Result<Response<Body>, Infallible> {
    let mut req = req.map(Body::new);
    proxy::local_headers(req.headers_mut(), port);
    let result: Result<_> = async {
        let io = timeout(
            Duration::from_secs(4),
            TcpStream::connect((Ipv4Addr::LOCALHOST, port)),
        )
        .await??;
        io.set_nodelay(true)?;
        proxy::forward(req, io, stop).await
    }
    .await;
    Ok(match result {
        Ok(mut response) => {
            // Keep root-relative redirects on the chosen public device host.
            if let Some(location) = response.headers_mut().get_mut(http::header::LOCATION) {
                if let Some(path) = location
                    .to_str()
                    .ok()
                    .and_then(|v| v.strip_prefix(&format!("http://127.0.0.1:{port}/")))
                {
                    if !path.starts_with('/') {
                        if let Ok(v) = format!("/{path}").parse() {
                            *location = v;
                        }
                    }
                }
            }
            response
        }
        Err(_) => Response::builder()
            .status(StatusCode::BAD_GATEWAY)
            .header("content-type", "text/plain; charset=utf-8")
            .body(Body::from(format!(
                "无法连接本机 DSH，请确认 Web 服务正在 127.0.0.1:{port} 运行。"
            )))
            .unwrap(),
    })
}

pub async fn serve<T: AsyncRead + AsyncWrite + Unpin>(
    ws: WebSocketStream<T>,
    port: u16,
) -> Result<()> {
    let (mut mux, pump) = tunnel::attach(ws, yamux::Mode::Server);
    let stop = CancellationToken::new();
    let _guard = stop.clone().drop_guard();
    tokio::pin!(pump);
    loop {
        let stream = tokio::select! {
            result=&mut pump=>return result,
            next=poll_fn(|cx|mux.poll_next_inbound(cx))=>match next {Some(r)=>r?,None=>bail!("网关关闭隧道")}
        };
        let cancel = stop.clone();
        tokio::spawn(async move {
            let service = service_fn(|req| local(req, port, cancel.clone()));
            let connection = http1::Builder::new()
                .keep_alive(false)
                .serve_connection(TokioIo::new(stream.compat()), service)
                .with_upgrades();
            tokio::select! { _=cancel.cancelled()=>{}, _=connection=>{} }
        });
    }
}
