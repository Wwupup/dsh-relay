use anyhow::{bail, Context, Result};
use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use tokio::{
    io::{duplex, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream},
    time::{interval, timeout, MissedTickBehavior},
};
use tokio_tungstenite::{
    tungstenite::{protocol::WebSocketConfig, Message},
    WebSocketStream,
};
use tokio_util::compat::{Compat, TokioAsyncReadCompatExt};

pub const ENDPOINT: &str = "/_relay/v1/tunnel/";
pub type Mux = yamux::Connection<Compat<DuplexStream>>;
const IDLE: Duration = Duration::from_secs(50);

pub fn ws_config() -> WebSocketConfig {
    WebSocketConfig::default()
        .write_buffer_size(0)
        .read_buffer_size(32768)
        .max_frame_size(Some(131072))
        .max_message_size(Some(131072))
}

// Separate pumps: a large upload must not prevent a simultaneous download
// from draining. No detached tasks; dropping the pump drops both WS halves.
pub fn attach<T>(
    ws: WebSocketStream<T>,
    mode: yamux::Mode,
) -> (Mux, impl std::future::Future<Output = Result<()>>)
where
    T: AsyncRead + AsyncWrite + Unpin,
{
    let (pipe, wire) = duplex(256 * 1024);
    let mut config = yamux::Config::default();
    config
        .set_max_num_streams(128)
        .set_max_connection_receive_window(Some(64 * 1024 * 1024))
        .set_read_after_close(false);
    let mux = yamux::Connection::new(pipe.compat(), config, mode);
    let pump = async move {
        let (mut tx, mut rx) = ws.split();
        let (mut read, mut write) = tokio::io::split(wire);
        let receive = async {
            loop {
                match timeout(IDLE, rx.next())
                    .await
                    .context("心跳超时")?
                    .transpose()?
                {
                    Some(Message::Binary(data)) => timeout(IDLE, write.write_all(&data)).await??,
                    Some(Message::Ping(_) | Message::Pong(_)) => (),
                    None | Some(Message::Close(_)) => bail!("隧道已关闭"),
                    _ => bail!("不支持的隧道帧"),
                }
            }
        };
        let send = async {
            let mut tick = interval(Duration::from_secs(15));
            tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
            let mut bytes = vec![0; 65536];
            loop {
                let message = tokio::select! {
                    _ = tick.tick() => Message::Ping(Default::default()),
                    n = read.read(&mut bytes) => {
                        let n=n?;
                        if n == 0 {bail!("Yamux 已关闭")}
                        Message::binary(bytes[..n].to_vec())
                    }
                };
                timeout(IDLE, tx.send(message)).await??;
            }
        };
        tokio::select! {r=receive=>r, r=send=>r}
    };
    (mux, pump)
}
