use anyhow::{ensure, Result};
use common::AgentConfig;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub gateway: String,
    pub listen_port: u16,
    pub devices: BTreeMap<String, String>,
    // Stable public origins. Never reassign a port to another computer.
    pub ports: BTreeMap<String, u16>,
}
impl Config {
    fn agent(&self, id: &str, port: u16) -> AgentConfig {
        AgentConfig {
            gateway: self.gateway.clone(),
            device: id.to_owned(),
            agent_token: self.devices[id].clone(),
            dsh_port: port,
            desktop: false,
        }
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.listen_port > 0
                && !self.devices.is_empty()
                && self.devices.keys().eq(self.ports.keys()),
            "设备与端口不一致"
        );
        let mut tokens = HashSet::new();
        let mut ports = HashSet::new();
        for (id, token) in &self.devices {
            self.agent(id, 1).validate()?;
            let p = self.ports[id];
            ensure!(
                tokens.insert(token) && matches!(p, 443 | 9443..=9474) && ports.insert(p),
                "设备令牌和端口须独立，使用 443 或 9443-9474"
            );
        }
        ensure!(ports.contains(&443), "缺少主设备端口 443");
        Ok(())
    }
    pub fn host(&self, id: &str) -> String {
        match self.ports[id] {
            443 => self.gateway.clone(),
            p => format!("{}:{p}", self.gateway),
        }
    }
    pub fn caddy(&self) -> String {
        let sites = self
            .devices
            .keys()
            .map(|id| format!("https://{}", self.host(id)))
            .collect::<Vec<_>>()
            .join(", ");
        include_str!("../../../deploy/Caddyfile.example")
            .replace("https://203.0.113.10", &sites)
            .replace("203.0.113.10", &self.gateway)
            .replace(
                "127.0.0.1:17890",
                &format!("127.0.0.1:{}", self.listen_port),
            )
    }
}
pub fn init(gateway: String, ids: Vec<String>) -> Result<()> {
    ensure!((1..=33).contains(&ids.len()), "提供 1-33 台设备");
    let mut cfg = Config {
        gateway,
        listen_port: 17890,
        devices: BTreeMap::new(),
        ports: BTreeMap::new(),
    };
    let mut agents = Vec::new();
    for (i, spec) in ids.iter().enumerate() {
        let (id, port) = spec.split_once(':').unwrap_or((spec, "8080"));
        ensure!(
            cfg.devices.insert(id.to_owned(), common::token()).is_none(),
            "设备 ID 重复"
        );
        cfg.ports
            .insert(id.to_owned(), if i == 0 { 443 } else { 9442 + i as u16 });
        let agent = cfg.agent(id, port.parse()?);
        agent.validate()?;
        ensure!(
            !Path::new(&format!("agent-{id}.toml")).exists(),
            "已有设备配置"
        );
        agents.push(agent);
    }
    cfg.validate()?;
    for name in ["server.toml", "server.state", "Caddyfile.relay"] {
        ensure!(!Path::new(name).exists(), "请在空目录中初始化");
    }
    common::save(Path::new("server.toml"), &cfg)?;
    for agent in agents {
        common::save(Path::new(&format!("agent-{}.toml", agent.device)), &agent)?;
    }
    common::create_private(Path::new("Caddyfile.relay"), cfg.caddy().as_bytes())
}
