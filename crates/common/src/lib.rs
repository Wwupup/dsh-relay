use anyhow::{ensure, Context, Result};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path};

pub mod proxy;
pub mod tunnel;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentConfig {
    pub gateway: String,
    pub device: String,
    pub agent_token: String,
    pub dsh_port: u16,
    #[serde(default)]
    pub desktop: bool,
}
pub fn valid_label(s: &str) -> bool {
    (1..=63).contains(&s.len())
        && !s.starts_with('-')
        && !s.ends_with('-')
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl AgentConfig {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.gateway.parse::<std::net::Ipv4Addr>().is_ok(),
            "gateway 须为中继 IPv4 地址"
        );
        ensure!(
            valid_label(&self.device),
            "设备 ID 只能使用小写字母、数字及中间的短横线"
        );
        ensure!(
            self.agent_token.len() == 64 && self.agent_token.bytes().all(|c| c.is_ascii_hexdigit()),
            "agent_token 须是 32 字节随机数的十六进制表示"
        );
        ensure!(self.dsh_port > 0, "DSH 端口不能是 0");
        Ok(())
    }
}

pub fn token() -> String {
    let mut bytes = [0; 32];
    OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn load<T: serde::de::DeserializeOwned>(file: &Path) -> Result<T> {
    let data = fs::read_to_string(file).with_context(|| format!("无法读取 {}", file.display()))?;
    // Avoid echoing secrets from malformed TOML in service logs.
    toml::from_str(&data)
        .map_err(|e| anyhow::anyhow!("{} 格式错误，位置 {:?}", file.display(), e.span()))
}

pub fn create_private(file: &Path, data: &[u8]) -> Result<()> {
    let mut opts = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts
        .write(true)
        .create_new(true)
        .open(file)
        .with_context(|| format!("无法新建 {}（不会覆盖已有文件）", file.display()))?;
    f.write_all(data)?;
    f.sync_all()?;
    Ok(())
}

pub fn save<T: Serialize>(file: &Path, conf: &T) -> Result<()> {
    create_private(file, toml::to_string_pretty(conf)?.as_bytes())
}
