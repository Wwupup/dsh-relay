// A private, live Unix stream replaces the Windows PID marker. Never reuse a
// cached port after EOF, a plugin reload, or a crashed host leaving a socket.
use anyhow::{ensure, Context, Result};
use common::AgentConfig;
use std::{
    os::unix::fs::{FileTypeExt, MetadataExt},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{
    io::AsyncReadExt,
    net::UnixStream,
    time::{sleep, timeout},
};

async fn connect(path: &Path, uid: u32) -> Result<(UnixStream, u16)> {
    let meta = path.symlink_metadata()?;
    ensure!(
        meta.file_type().is_socket() && meta.uid() == uid,
        "不可信的 Desktop 套接字"
    );
    let mut stream = UnixStream::connect(path).await?;
    ensure!(stream.peer_cred()?.uid() == uid, "Desktop 用户不匹配");
    let port = stream.read_u16().await?;
    ensure!(port != 0, "无效的 Desktop 端口");
    Ok((stream, port))
}

pub(super) async fn follow(config: AgentConfig, path: PathBuf) -> Result<()> {
    let dir = path
        .parent()
        .context("缺少 Agent 目录")?
        .symlink_metadata()?;
    ensure!(
        dir.is_dir() && dir.mode() & 0o077 == 0,
        "Desktop 模式需要私有目录 (0700)，请传入完整配置路径"
    );
    loop {
        if let Ok(Ok((mut stream, port))) =
            timeout(Duration::from_secs(2), connect(&path, dir.uid())).await
        {
            tokio::select! {
                result = super::run(&config,port) => return result,
                // Nothing else belongs on this stream. Any byte, error or EOF invalidates the port.
                _ = stream.read_u8() => eprintln!("桌面 Host 已离线，等待重新启动"),
            }
        }
        sleep(Duration::from_secs(2)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{io::AsyncWriteExt, net::UnixListener};
    #[tokio::test]
    async fn private_channel_invalidates_on_exit() {
        let path = std::env::temp_dir().join(format!("relay-{:016x}.sock", rand::random::<u64>()));
        let listener = UnixListener::bind(&path).unwrap();
        let uid = path.metadata().unwrap().uid();
        assert!(connect(&path, uid.wrapping_add(1)).await.is_err());
        for port in [0, 5555u16, 5556] {
            let send = async {
                let (mut sock, _) = listener.accept().await.unwrap();
                sock.write_u16(port).await.unwrap();
            };
            let (_, res) = tokio::join!(send, connect(&path, uid));
            if port == 0 {
                assert!(res.is_err());
                continue;
            }
            let (mut stream, received) = res.unwrap();
            assert_eq!(received, port);
            assert!(stream.read_u8().await.is_err());
        }
        drop(listener);
        assert!(connect(&path, uid).await.is_err());
        std::fs::remove_file(path).unwrap();
    }
}
