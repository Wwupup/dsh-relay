//! Device keys are proved by signing a fresh challenge, not by presenting a device ID.
use crate::{
    auth::{now, TTL},
    App, Runtime, Session,
};
use http::StatusCode;
use ring::{digest, signature};
use serde::Deserialize;
use std::{collections::HashMap, net::IpAddr, time::Duration};
use subtle::ConstantTimeEq;
use tokio::sync::oneshot;

const DENY: StatusCode = StatusCode::FORBIDDEN;
const BUSY: StatusCode = StatusCode::SERVICE_UNAVAILABLE;

// Display only: untrusted input is also printed on an SSH terminal.
pub fn display_name(raw: &str) -> String {
    let name: String = raw
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_().’'·".contains(*c))
        .take(32)
        .collect();
    let name = name.trim();
    if name.is_empty() {
        "个人设备".into()
    } else {
        name.into()
    }
}

pub struct Claim {
    pub label: String,
    pub scanned: bool,
    pub id: String,
    pub accepted: oneshot::Sender<()>,
}
pub struct Pairing {
    pub qr: String,
    pub code: String,
    pub until: u64,
    pub claim: oneshot::Sender<Claim>,
}
#[derive(Default)]
pub struct Pending {
    pub pairing: Option<Pairing>,
    challenges: HashMap<String, (u64, IpAddr)>,
}
impl Pending {
    pub fn expire(&mut self, t: u64) {
        self.challenges.retain(|_, (until, _)| *until > t);
        if self
            .pairing
            .as_ref()
            .is_some_and(|p| p.until <= t || p.claim.is_closed())
        {
            self.pairing = None;
        }
    }
}

pub fn challenge(app: &App, ip: IpAddr) -> Result<String, StatusCode> {
    let mut rt = app.inner.lock().unwrap();
    let t = now();
    rt.trust.expire(t);
    if rt.security.banned(ip, t) {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    if rt.trust.challenges.len() >= 1024
        || rt
            .trust
            .challenges
            .values()
            .filter(|(_, src)| *src == ip)
            .count()
            >= 32
    {
        return Err(BUSY);
    }
    let nonce = common::token();
    rt.trust.challenges.insert(nonce.clone(), (t + 90, ip));
    Ok(nonce)
}

#[derive(Deserialize)]
pub struct Proof {
    #[serde(default)]
    name: String,
    key: String,
    nonce: String,
    signature: String,
    code: String,
}
impl Proof {
    fn verify(&self, domain: &str) -> Option<String> {
        let key = hex::decode(&self.key).ok()?;
        if key.len() != 65 || key[0] != 4 {
            return None;
        }
        let sig = hex::decode(&self.signature).ok()?;
        let message = format!(
            "DSH Relay v1\nhttps://{domain}\n{}\n{}",
            self.nonce, self.code
        );
        let algorithm = if sig.len() == 64 {
            &signature::ECDSA_P256_SHA256_FIXED
        } else {
            &signature::ECDSA_P256_SHA256_ASN1
        };
        signature::UnparsedPublicKey::new(algorithm, &key)
            .verify(message.as_bytes(), &sig)
            .ok()?;
        Some(hex::encode(digest::digest(&digest::SHA256, &key)))
    }
}

fn issue(rt: &mut Runtime, id: String) -> Result<String, StatusCode> {
    if !rt.security.trusted.contains_key(&id) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    rt.expire();
    // One active management session per phone, including after a WebView reload.
    rt.sessions.retain(|_, s| s.owner != id);
    if rt.sessions.len() >= 256 {
        return Err(BUSY);
    }
    let key = common::token();
    rt.sessions.insert(
        key.clone(),
        Session {
            owner: id,
            expires: now() + TTL,
            stop: Default::default(),
            tickets: Default::default(),
            grants: Default::default(),
        },
    );
    Ok(key)
}

pub async fn login(app: App, ip: IpAddr, proof: Proof) -> Result<String, StatusCode> {
    // Each nonce has exactly one attempt; no signature, key or code in request URLs.
    let (id, accepted) = tokio::task::spawn_blocking({
        let app = app.clone();
        move || {
            let mut rt = app.inner.lock().unwrap();
            rt.trust.expire(now());
            if rt.security.banned(ip, now()) {
                return Err(StatusCode::TOO_MANY_REQUESTS);
            }
            let Some((_, origin)) = rt.trust.challenges.remove(&proof.nonce) else {
                return Err(DENY);
            };
            if origin != ip {
                return Err(DENY);
            }
            let valid = proof.verify(&app.config.gateway);
            let enrolling = !proof.code.is_empty();
            let pairing = rt.trust.pairing.as_ref();
            let scanned =
                pairing.is_some_and(|p| bool::from(p.qr.as_bytes().ct_eq(proof.code.as_bytes())));
            let matches = !enrolling
                || scanned
                || pairing
                    .is_some_and(|p| bool::from(p.code.as_bytes().ct_eq(proof.code.as_bytes())));
            let Some(id) = valid.filter(|_| matches) else {
                let status = rt.security.fail(ip, now());
                rt.security.save(&app.path).map_err(|_| BUSY)?;
                return Err(status);
            };
            let pending = if enrolling {
                let pair = rt.trust.pairing.take().ok_or(DENY)?;
                let (tx, rx) = oneshot::channel();
                pair.claim
                    .send(Claim {
                        label: display_name(&proof.name),
                        scanned,
                        id: id.clone(),
                        accepted: tx,
                    })
                    .map_err(|_| DENY)?;
                Some(rx)
            } else {
                None
            };
            Ok((id, pending))
        }
    })
    .await
    .map_err(|_| BUSY)??;
    if let Some(approval) = accepted {
        tokio::time::timeout(Duration::from_secs(100), approval)
            .await
            .map_err(|_| DENY)?
            .map_err(|_| DENY)?;
    }
    let mut rt = app.inner.lock().unwrap();
    let session = issue(&mut rt, id)?;
    if rt.security.failures.remove(&ip).is_some() && rt.security.save(&app.path).is_err() {
        rt.sessions.remove(&session);
        return Err(BUSY);
    }
    Ok(session)
}
