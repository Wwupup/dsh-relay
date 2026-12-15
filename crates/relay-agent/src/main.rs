// Never open a console window when Task Scheduler starts the desktop agent.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(windows)]
mod desktop;
#[cfg(target_os = "linux")]
mod linux;
use anyhow::{Context, Result};
use common::{tunnel, AgentConfig};
use rand::Rng;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use tokio::time::{sleep, timeout};
use tokio_tungstenite::{connect_async_with_config, tungstenite::client::IntoClientRequest};

async fn run(config: &AgentConfig, port: u16) -> Result<()> {
    maintain(&config.gateway, &config.device, &config.agent_token, port).await
}

async fn maintain(host: &str, device: &str, token: &str, port: u16) -> Result<()> {
    let url = format!("wss://{host}{}{device}", tunnel::ENDPOINT);
    let mut delay = 1u64;
    loop {
        let mut request = url.as_str().into_client_request()?;
        let mut auth: http::HeaderValue = format!("Bearer {token}").parse()?;
        auth.set_sensitive(true);
        request
            .headers_mut()
            .insert(http::header::AUTHORIZATION, auth);
        let connect = connect_async_with_config(request, Some(tunnel::ws_config()), true);
        match timeout(Duration::from_secs(15), connect).await {
            Ok(Ok((ws, _))) => {
                eprintln!("已连接 {device} → 127.0.0.1:{port}，中继 {host}");
                let start = Instant::now();
                if let Err(err) = relay_agent::serve(ws, port).await {
                    eprintln!("{host} 隧道断开：{err}");
                }
                if start.elapsed() >= Duration::from_secs(30) {
                    delay = 1;
                }
            }
            Ok(Err(err)) => eprintln!("{host} 连接失败：{err}（403 请检查设备令牌或看板停用状态）"),
            Err(_) => eprintln!("连接网关超时"),
        }
        let ms = rand::thread_rng().gen_range(delay * 750..=delay * 1250);
        eprintln!("{:.1} 秒后重试", ms as f64 / 1000.0);
        sleep(Duration::from_millis(ms)).await;
        delay = (delay * 2).min(48);
    }
}

async fn follow(config: AgentConfig, file: PathBuf) -> Result<()> {
    if !config.desktop {
        return run(&config, config.dsh_port).await;
    }
    #[cfg(target_os = "linux")]
    return linux::follow(config, file.with_file_name("desktop.sock")).await;
    #[cfg(not(any(windows, target_os = "linux")))]
    anyhow::bail!("当前平台不支持 Desktop 模式");
    #[cfg(windows)]
    follow_windows(config, file.with_file_name("desktop.endpoint")).await
}

#[cfg(windows)]
async fn follow_windows(config: AgentConfig, path: PathBuf) -> Result<()> {
    let mut tick = tokio::time::interval(Duration::from_secs(2));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut previous = None;
    let mut tunnel = None;
    loop {
        tokio::select! {
            _ = tick.tick() => {
                let marker = desktop::current(&path);
                if marker == previous { continue; }
                // Dropping the old connection also cancels open HTTP/WS streams.
                tunnel = marker.as_ref().map(|ep| Box::pin(run(&config, ep.port)));
                if marker.is_none() { eprintln!("桌面 Host 已离线，等待重新启动"); }
                previous = marker;
            },
            result = async { tunnel.as_mut().unwrap().await }, if tunnel.is_some() => return result,
        }
    }
}

#[tokio::main(worker_threads = 2)]
async fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let mut arg = args.next();
    let check = arg.as_deref() == Some("--check".as_ref());
    if check {
        arg = args.next();
    }
    if arg.as_deref() == Some("--version".as_ref()) {
        println!("relay-agent {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if arg.as_deref() == Some("--help".as_ref()) {
        println!("relay-agent [--check] [agent.toml]  （默认读可执行文件旁的 agent.toml）");
        return Ok(());
    }
    let file = arg
        .map(PathBuf::from)
        .unwrap_or(std::env::current_exe()?.with_file_name("agent.toml"));
    let config: AgentConfig = common::load(&file)
        .context("请把初始化生成的 agent-设备名.toml 放到程序旁并命名为 agent.toml，或传入路径")?;
    config.validate()?;
    if check {
        return Ok(());
    }
    // A duplicate launch must not race the background desktop agent.
    #[cfg(unix)]
    let _instance = {
        use std::os::unix::fs::OpenOptionsExt;
        let lock = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(file.with_extension("lock"))?;
        lock.try_lock().context("Agent 已在运行或无法锁定配置")?;
        lock
    };
    #[cfg(windows)]
    let _instance = {
        use std::os::windows::fs::OpenOptionsExt;
        let lock = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(file.with_extension("lock"));
        match lock {
            Ok(f) => f,
            Err(e) if e.raw_os_error() == Some(32) => {
                eprintln!("Agent 已在运行");
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        }
    };
    let file = std::path::absolute(file)?;
    tokio::select! { r=follow(config,file)=>r, _=tokio::signal::ctrl_c()=>Ok(()) }
}
