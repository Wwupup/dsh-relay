//! Only the local service account (or root) can issue pairing invites and revoke keys.
//! No administration port or web endpoint. Dropping the SSH console cancels the invite.
use crate::{
    auth::now,
    trust::{Claim, Pairing},
    App,
};
use anyhow::{ensure, Context, Result};
use rand::{rngs::OsRng, Rng};
use std::{
    fs,
    io::{BufRead, IsTerminal, Write},
    os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt},
    path::Path,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
    sync::oneshot,
    time::timeout,
};

pub fn listen(app: &App) -> Result<()> {
    let path = app.path.with_extension("sock");
    if let Ok(meta) = fs::symlink_metadata(&path) {
        ensure!(
            meta.file_type().is_socket() && std::os::unix::net::UnixStream::connect(&path).is_err(),
            "管理套接字已在使用"
        );
        fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    let uid = fs::metadata(path)?.uid();
    let app = app.clone();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            if socket
                .peer_cred()
                .is_ok_and(|c| c.uid() == uid || c.uid() == 0)
            {
                let app = app.clone();
                tokio::spawn(async move {
                    let _ = timeout(Duration::from_secs(300), serve(app, socket)).await;
                });
            }
        }
    });
    Ok(())
}

fn revoke(app: &App, id: &str) -> Result<()> {
    let mut rt = app.inner.lock().unwrap();
    let label = rt.security.trusted.remove(id).context("unknown device")?;
    if let Err(e) = rt.security.save(&app.path) {
        rt.security.trusted.insert(id.into(), label);
        return Err(e);
    }
    rt.sessions.retain(|_, s| s.owner != id);
    Ok(())
}
fn confirm(app: &App, claim: Claim) -> Result<()> {
    ensure!(!claim.accepted.is_closed(), "配对请求已断开");
    let mut rt = app.inner.lock().unwrap();
    ensure!(
        rt.security.trusted.len() < 64 && !rt.security.trusted.contains_key(&claim.id),
        "已配对或数量已达上限"
    );
    rt.security.trusted.insert(claim.id.clone(), claim.label);
    if let Err(e) = rt.security.save(&app.path) {
        rt.security.trusted.remove(&claim.id);
        return Err(e);
    }
    let _ = claim.accepted.send(());
    Ok(())
}
async fn serve(app: App, socket: UnixStream) -> Result<()> {
    let (read, mut out) = socket.into_split();
    let mut input = BufReader::new(read).lines();
    match input.next_line().await?.as_deref() {
        Some(command) if command.starts_with("PING ") => {
            let link = app.inner.lock().unwrap().reserve_probe(&command[5..]);
            let result = match link {
                Ok(link) => link.probe(Default::default()).await,
                Err(status) => Err(status),
            };
            let line = match result {
                Ok(ms) => format!("{ms} ms\n"),
                Err(status) => format!("ERR {status}\n"),
            };
            out.write_all(line.as_bytes()).await?;
            return Ok(());
        }
        Some(command @ ("PAIR" | "PAIR3")) => {
            let qr = common::token();
            let code = format!("{:010}", OsRng.gen_range(0..10_000_000_000u64));
            let (tx, rx) = oneshot::channel();
            {
                let mut rt = app.inner.lock().unwrap();
                rt.trust.expire(now());
                ensure!(rt.trust.pairing.is_none(), "已有配对窗口");
                rt.trust.pairing = Some(Pairing {
                    qr: qr.clone(),
                    code: code.clone(),
                    until: now() + 180,
                    claim: tx,
                });
            }
            // PAIR stays byte-compatible with older local consoles.
            let payload = if command == "PAIR3" {
                format!("DSH3:{}:{}", app.config.gateway, qr.to_ascii_uppercase())
            } else {
                qr
            };
            out.write_all(format!("{code} {payload}\n").as_bytes())
                .await?;
            let claim = tokio::select! {
                claim=timeout(Duration::from_secs(180),rx)=>claim??,
                _=input.next_line()=>return Ok(()),
            };
            let mode = if claim.scanned { "QR" } else { "PIN" };
            out.write_all(format!("{mode} {} {}\n", claim.id, claim.label).as_bytes())
                .await?;
            if !claim.scanned {
                let answer = timeout(Duration::from_secs(90), input.next_line()).await??;
                ensure!(answer.as_deref() == Some("YES"), "取消");
            }
            confirm(&app, claim)?;
        }
        Some("MANAGE") => {
            let list = serde_json::to_string(&app.inner.lock().unwrap().security.trusted)?;
            out.write_all(format!("{list}\n").as_bytes()).await?;
            let id = input.next_line().await?.context("取消")?;
            revoke(&app, &id)?;
        }
        _ => return Ok(()),
    }
    out.write_all(b"OK\n").await?;
    Ok(())
}

pub fn ping(path: &Path, id: &str) -> Result<()> {
    ensure!(
        common::valid_label(id),
        "需要设备 ID，例如 relay-server ping home"
    );
    let mut socket = std::os::unix::net::UnixStream::connect(path.with_extension("sock"))?;
    socket.set_read_timeout(Some(Duration::from_secs(7)))?;
    writeln!(socket, "PING {id}")?;
    let reply = std::io::BufReader::new(socket)
        .lines()
        .next()
        .context("网关未响应")??;
    ensure!(reply.ends_with(" ms"), "测速失败: {reply}");
    println!("网关 ↔ {id}: {reply}");
    Ok(())
}

pub fn console(path: &Path, manage: bool) -> Result<()> {
    use qrcode::{render::unicode::Dense1x2, QrCode};
    ensure!(
        std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
        "请使用 SSH 交互终端"
    );
    let mut socket = std::os::unix::net::UnixStream::connect(path.with_extension("sock"))?;
    let mut lines = std::io::BufReader::new(socket.try_clone()?).lines();
    let mut receive = || {
        lines
            .next()
            .context("窗口已关闭、超时或已在另一终端配对")?
            .map_err(anyhow::Error::from)
    };
    let ask = |prompt: &str| -> Result<String> {
        print!("{prompt}");
        std::io::stdout().flush()?;
        let mut text = String::new();
        std::io::stdin().read_line(&mut text)?;
        Ok(text.trim().to_string())
    };
    if manage {
        writeln!(socket, "MANAGE")?;
        let list: std::collections::BTreeMap<String, String> = serde_json::from_str(&receive()?)?;
        if list.is_empty() {
            println!("还没有已授权设备。");
            return Ok(());
        }
        for (i, (id, name)) in list.iter().enumerate() {
            println!(
                "{}. {}  {}",
                i + 1,
                &id[..12],
                crate::trust::display_name(name)
            )
        }
        let choice = ask("撤销哪个设备？输入编号，直接回车退出：")?;
        if choice.is_empty() {
            return Ok(());
        }
        let index = choice
            .parse::<usize>()?
            .checked_sub(1)
            .context("无效编号")?;
        let (id, name) = list.iter().nth(index).context("无效编号")?;
        let name = crate::trust::display_name(name);
        if !ask(&format!("确认撤销 {name} 并断开其会话？[y/N] "))?.eq_ignore_ascii_case("y")
        {
            return Ok(());
        }
        writeln!(socket, "{id}")?;
    } else {
        writeln!(socket, "PAIR3")?;
        let invite = receive()?;
        let (code, payload) = invite.split_once(' ').context("请升级网关")?;
        let gateway = payload
            .strip_prefix("DSH3:")
            .and_then(|v| v.split_once(':'))
            .context("请升级网关并重启服务")?
            .0;
        let qr = QrCode::new(payload)?;
        println!("网关 {gateway} · 请用自己的 DSH Relay 扫码，核对 IP。切勿分享！3 分钟有效，关闭窗口取消。\n{}\n无法扫码？手动输入 {} {}，再在此处确认。",qr.render::<Dense1x2>().dark_color(Dense1x2::Light).light_color(Dense1x2::Dark).build(),&code[..5],&code[5..]);
        let info = receive()?;
        let mut fields = info.splitn(3, ' ');
        let mode = fields.next().context("无效请求")?;
        let id = fields.next().context("无效请求")?;
        let name = fields.next().context("无效请求")?;
        print!("\x1b[2J\x1b[H");
        println!("设备：{name}");
        if mode == "PIN" {
            println!("安全码：{}", id[..12].to_uppercase());
            if !ask("仅当与手机安全码一致时输入 Y 授权，直接回车拒绝：[y/N] ")?
                .eq_ignore_ascii_case("y")
            {
                println!("已取消。");
                return Ok(());
            }
            writeln!(socket, "YES")?;
        }
    }
    ensure!(receive()? == "OK", "操作失败");
    println!(
        "{}",
        if manage {
            "已撤销，该设备需重新配对。"
        } else {
            "网关配对成功。若手机显示配对码，请在 Harness 桌面窗口右下角或「设置 → 手机连接」核对并批准。"
        }
    );
    Ok(())
}
