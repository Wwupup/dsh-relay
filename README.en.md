# DSH Relay

[中文](README.md) · [Setup](docs/quickstart.md) · [Security](SECURITY.md) · [Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md)

Continue a DeepSeek Harness (DSH) session from your phone. The workspace, files and running jobs stay on your Windows or Linux computer. The phone opens that host’s own Web UI, not a streamed desktop or a copy of your session history.

This is an independent, unofficial project. It does not bundle DeepSeek Harness, provide a public gateway or require a hosted account.

<p align="center">
  <img src="docs/images/login.png" width="220" alt="Pair a phone">
  <img src="docs/images/board.png" width="220" alt="Select a paired computer">
</p>

The mobile UI is in Chinese. Screenshots use synthetic data.

## How it works

```text
Android / HarmonyOS  ── HTTPS ──▶  Caddy + relay-server  ◀── WSS / Yamux ──  relay-agent  ──▶  DSH on loopback
```

One trusted Linux server with a stable public IPv4 is enough. Each computer connects **outbound** with its own token. The relay carries HTTP, server-sent events and WebSockets. Desktop plugins handle phone approval, remote workspace selection and touch controls. A standalone `dsh web` instance is also supported, with fewer desktop features.

This is not peer-to-peer or end-to-end encrypted. The gateway terminates TLS and can read requests and responses. A paired phone can have access to files and command execution. Use only your own trusted hosts; this is not a multi-tenant isolation boundary.

## Get started

1. **Gateway.** Follow the [server setup](docs/quickstart.md) on a dedicated Linux machine with systemd, SSH and Caddy supporting short-lived IP certificates. Build `relay-server` with `cargo build --release --locked -p relay-server`. Provision once and enable the generated Caddy configuration. Keep the Rust service and DSH bound to loopback. Verify the IP certificate before pairing.
2. **Computer.** Open DSH Desktop once, then exit it. Transfer only this computer’s `agent-home.toml` privately. From the repository root, as the desktop user with Node.js 22+ and stable Rust:

   ```sh
   cargo build --locked --release -p relay-agent
   node scripts/relay.mjs install ./agent-home.toml
   node scripts/relay.mjs status
   ```

   Use `--bin PATH` for a prebuilt Agent or `--web` for a standalone loopback Web server. Restart Desktop after installation. See [host modes](docs/hosts.md).
3. **Phone.** For Android ARM64, run `bash mobile/build-android.sh` in Linux/WSL with the [Android toolchain](mobile/README.md). This creates a personally signed preview APK. An unsigned CI APK needs your signature before installation. For [HarmonyOS ARM64](mobile/harmony/README.md), use DevEco Studio and your own device signing profile. A clean checkout builds a universal client; no IP edits are necessary.
4. **Pair.** From a trusted computer with verified SSH access to the gateway, run `node scripts/relay.mjs pair`. Tap **扫码配对**, scan the one-time QR and compare the IP with your terminal before confirming. The QR grants access; never share it. If DSH asks for a separate approval, match its code on the computer. Future logins use the device key. A single online host opens automatically.

Run `node scripts/relay.mjs manage` to revoke a lost phone, then review the separate sessions in each DSH host. Disabling a computer disconnects it; this does **not** stop existing jobs. See [operations and migration](docs/operations.md) before changing the gateway IP or reinstalling.

## Builds and support

- Windows and Linux x86-64 Agent; Linux x86-64 gateway. Linux Desktop GUI and user-service startup need an actual desktop session; WSL tests do not cover these.
- Android and HarmonyOS ARM64. The universal pairing flow is tested with Chromium and local fixtures; check native camera, signing and navigation on hardware before deploying.
- [CI](https://github.com/Wwupup/dsh-relay/actions/workflows/ci.yml) builds from source. For [tagged releases](https://github.com/Wwupup/dsh-relay/releases), check `SHA256SUMS` and mark Linux binaries executable with `chmod +x`. No private signing material is distributed.

Licensed under [Apache-2.0](LICENSE). See [NOTICE](NOTICE) for third-party components. Do not post real IP addresses, tokens, scan codes, session data or unredacted logs in issues.
