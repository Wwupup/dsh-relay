#[cfg(unix)]
mod admin;
mod auth;
mod config;
mod link;
mod trust;
mod web;

use anyhow::Result;
use config::Config;
use std::{
    collections::HashMap,
    net::Ipv4Addr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

struct Grant {
    key: String,
    stop: CancellationToken,
    // A short-lived, one-shot user intent from the trusted dashboard.
    assist_until: u64,
}

struct Session {
    owner: String,
    expires: u64,
    stop: CancellationToken,
    tickets: HashMap<String, (String, u64)>,
    grants: HashMap<String, Grant>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

struct Runtime {
    trust: trust::Pending,
    security: auth::Security,
    sessions: HashMap<String, Session>,
    links: HashMap<String, link::Link>,
}
impl Runtime {
    fn expire(&mut self) {
        let t = auth::now();
        self.trust.expire(t);
        self.sessions.retain(|_, s| s.expires > t);
    }
}
struct Gateway {
    config: Config,
    path: PathBuf,
    inner: Mutex<Runtime>,
}
type App = Arc<Gateway>;
impl Gateway {
    fn load(config: Config, path: PathBuf) -> Result<App> {
        config.validate()?;
        let security = auth::Security::read(&path)?;
        Ok(Arc::new(Self {
            config,
            path,
            inner: Mutex::new(Runtime {
                security,
                trust: Default::default(),
                sessions: HashMap::new(),
                links: HashMap::new(),
            }),
        }))
    }
}

fn router(app: App) -> axum::Router {
    let timer = Arc::downgrade(&app);
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let Some(app) = timer.upgrade() else { break };
            app.inner.lock().unwrap().expire();
        }
    });
    axum::Router::new()
        .fallback(web::handle)
        .layer(axum::extract::DefaultBodyLimit::max(4096))
        .with_state(app)
}

#[tokio::main(worker_threads = 2)]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let cmd = args.next().unwrap_or_else(|| "serve".into());
    match cmd.as_str() {
        #[cfg(unix)]
        "ping" => {
            let id = args.next().unwrap_or_default();
            return admin::ping(
                Path::new(&args.next().unwrap_or_else(|| "server.toml".into())),
                &id,
            );
        }
        #[cfg(unix)]
        "trust" | "manage" => {
            return admin::console(
                Path::new(&args.next().unwrap_or_else(|| "server.toml".into())),
                cmd == "manage",
            )
        }
        "provision" => return config::init(args.next().unwrap_or_default(), args.collect()),
        "--version" => {
            println!("relay-server {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        "--help" | "-h" => {
            println!("relay-server provision <IPv4> home:8080 [work:8080 ...]\nrelay-server [serve|caddy] [server.toml]\nrelay-server trust|manage [server.toml] (Unix)\nrelay-server ping <id> [server.toml] (Unix)\nrelay-server token");
            return Ok(());
        }
        "token" => {
            println!("{}", common::token());
            return Ok(());
        }
        "serve" | "caddy" => {}
        _ => anyhow::bail!("未知命令，使用 --help 查看用法"),
    }
    let file = args.next().unwrap_or_else(|| "server.toml".into());
    let config: Config = common::load(Path::new(&file))?;
    config.validate()?;
    if cmd == "caddy" {
        print!("{}", config.caddy());
        return Ok(());
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, config.listen_port)).await?;
    eprintln!(
        "监听 {}，网关 https://{}/（需 HTTPS 反代）",
        listener.local_addr()?,
        config.gateway
    );
    let app = Gateway::load(config, Path::new(&file).with_extension("state"))?;
    #[cfg(unix)]
    admin::listen(&app)?;
    axum::serve(listener, router(app)).await?;
    Ok(())
}
#[cfg(test)]
mod tests;
