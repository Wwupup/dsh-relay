use anyhow::Result;
use http::StatusCode;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    net::IpAddr,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub const TTL: u64 = 12 * 3600;
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Serialize, Deserialize, Default)]
pub struct Security {
    #[serde(default)]
    pub trusted: BTreeMap<String, String>,
    pub failures: BTreeMap<IpAddr, (u8, u64)>,
    pub disabled: BTreeSet<String>,
}
impl Security {
    pub fn read(path: &Path) -> Result<Self> {
        if !path.try_exists()? {
            return Ok(Self::default());
        }
        Ok(serde_json::from_slice(&fs::read(path)?)?)
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        let tmp = path.with_extension(format!("{}.state.tmp", common::token()));
        common::create_private(&tmp, &serde_json::to_vec(self)?)?;
        fs::rename(tmp, path)?;
        #[cfg(unix)]
        fs::File::open(path.canonicalize()?.parent().unwrap())?.sync_all()?;
        Ok(())
    }
    pub fn banned(&mut self, ip: IpAddr, t: u64) -> bool {
        self.failures
            .retain(|_, (_, until)| *until == 0 || *until > t);
        self.failures.get(&ip).is_some_and(|(n, _)| *n >= 5)
    }
    pub fn fail(&mut self, ip: IpAddr, t: u64) -> StatusCode {
        let entry = self.failures.entry(ip).or_default();
        entry.0 += 1;
        if entry.0 >= 5 {
            entry.1 = t + 86400;
            StatusCode::TOO_MANY_REQUESTS
        } else {
            StatusCode::UNAUTHORIZED
        }
    }
}
