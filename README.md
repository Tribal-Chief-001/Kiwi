<p align="center">
  <img src="assets/banner.svg" alt="Kiwi: Zero-Hijack CLI Network Intelligence &amp; Speedtest Engine" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/Tribal-Chief-001/Kiwi/releases/latest"><img src="https://img.shields.io/github/v/release/Tribal-Chief-001/Kiwi?color=00d9f5&label=release&style=flat-square" alt="Latest Release" /></a>
  <a href="https://github.com/Tribal-Chief-001/Kiwi/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Tribal-Chief-001/Kiwi/ci.yml?branch=main&label=CI%20%28Linux%20%C2%B7%20macOS%20%C2%B7%20Win%29&style=flat-square" alt="CI Status" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-10b981?style=flat-square" alt="MIT License" /></a>
  <img src="https://img.shields.io/badge/platforms-Linux%20%C2%B7%20macOS%20%C2%B7%20Windows-64748b?style=flat-square" alt="Cross-Platform" />
</p>

<p align="center">
  <a href="#-install-in-10-seconds"><b>Install</b></a> ·
  <a href="#-visual-preview">Preview</a> ·
  <a href="#-why-kiwi">Why Kiwi</a> ·
  <a href="#-workflows">Workflows</a> ·
  <a href="#%EF%B8%8F-cli-flag-reference">CLI Reference</a> ·
  <a href="#-architecture">Architecture</a> ·
  <a href="#-troubleshooting--faq">FAQ</a>
</p>

---

## ⚡ Install in 10 Seconds

No Rust toolchain, no Node, no Python, no `sudo`/Admin required. One command installs a single native binary and puts `kiwi` in your `PATH`.

### 🐧 Linux & 🍎 macOS (`x86_64` & `arm64`)
```sh
curl -fsSL https://raw.githubusercontent.com/Tribal-Chief-001/Kiwi/main/install.sh | sh
```

### 🪟 Windows 10 / 11 (PowerShell / Windows Terminal)
```powershell
irm https://raw.githubusercontent.com/Tribal-Chief-001/Kiwi/main/install.ps1 | iex
```

### Run it
```sh
kiwi
```

<p align="center">
  <sub>🔒 SHA256-verified against GitHub Releases (fail-closed) · Zero root/admin required · Zero telemetry · Inspect <a href="install.sh"><code>install.sh</code></a> &amp; <a href="install.ps1"><code>install.ps1</code></a></sub>
</p>

<details>
<summary><b>More install options (Windows CMD, Cargo, Build from source, Manual binaries, Upgrade &amp; Uninstall)</b></summary>

<br/>

#### Windows Command Prompt (`cmd.exe`) or `Win + R`
```cmd
powershell -NoProfile -Command "irm https://raw.githubusercontent.com/Tribal-Chief-001/Kiwi/main/install.ps1 | iex"
```

#### Upgrade
Simply re-run the same one-line install command above — it atomically replaces the existing binary.

#### Manual Pre-Built Binaries + Checksums
Download directly from [GitHub Releases](https://github.com/Tribal-Chief-001/Kiwi/releases/latest):
- `kiwi-linux-x86_64.tar.gz` + `.sha256`
- `kiwi-linux-arm64.tar.gz` + `.sha256`
- `kiwi-macos-arm64.tar.gz` + `.sha256`
- `kiwi-macos-x86_64.tar.gz` + `.sha256`
- `kiwi-windows-x86_64.zip` + `.sha256`

#### Install via Cargo (from source)
```sh
cargo install --git https://github.com/Tribal-Chief-001/Kiwi.git --force
```

#### Build Locally
```sh
git clone https://github.com/Tribal-Chief-001/Kiwi.git
cd Kiwi
cargo build --release
cp target/release/kiwi ~/.local/bin/kiwi
```

#### Uninstall
- **Linux & macOS**:
  ```sh
  curl -fsSL https://raw.githubusercontent.com/Tribal-Chief-001/Kiwi/main/install.sh | sh -s -- --uninstall
  ```
- **Windows (PowerShell)**:
  ```powershell
  $env:KIWI_UNINSTALL="1"; irm https://raw.githubusercontent.com/Tribal-Chief-001/Kiwi/main/install.ps1 | iex
  ```

</details>

---

## 📊 Visual Preview

<p align="center">
  <img src="assets/receipt-preview.svg" alt="Kiwi Obsidian Bento SVG Receipt" width="780" />
  <br/>
  <sub>Standalone obsidian dark-glass receipt card exported directly via <code>kiwi --export-svg receipt.svg</code> (anonymized sample data).</sub>
</p>

<details>
<summary><b>View live in-place terminal Bento receipt</b></summary>

```text
╭── 🥝 KIWI BENCHMARK RECEIPT  [ v1.2.0 ] ─────────────────────────────────────╮
│     . · ⡀ ÷ ⣠⣄ ÷ ⡀ · .      NETWORK INTELLIGENCE & IDENTITY                  │
│   · ÷ * # ⣶ ⣿⣿ ⣶ # * ÷ ·    · · · · · · · · · · · · · · · · · · · · · ·      │
│  : ÷ # @ ⣿ ⠿  ⠿ ⣿ @ # ÷ :   Client    ·  203.0.113.42 (AS13335)              │
│ · ÷ % ⣾ ⡿ ⠋ ·· ⠙ ⢿ ⣾ % ÷ ·  Location  ·  Frankfurt, DE                       │
│ : + # ⣿ ⡿ · ⠂⠐ · ⢿ ⣿ # + :  Edge Node ·  FRA Anycast Fleet                   │
│ · ÷ % ⣾ ⡿ ⠋ ·· ⠙ ⢿ ⣾ % ÷ ·  Transport ·  IPv4 · http/1.1 over TLS 1.3        │
│  : ÷ # @ ⣿ ⠿  ⠿ ⣿ @ # ÷ :   Target    ·  speed.cloudflare.com                │
│   · ⣀ * # ⣶ ⣿⣿ ⣶ # * ⣀ ·    Session   ·  Saturated · Zero Loss               │
╰──────────────────────────────────────────────────────────────────────────────╯
╭── ◈ BANDWIDTH VELOCITY ──────────────────────────────────────────────────────╮
│   ↓ DOWNLOAD BANDWIDTH                                                       │
│      [ 542.8 Mbps ]   Peak: 561.4 Mbps   Rating: [ EXCELLENT ]               │
│      [████████████████████████████▊─────────────]                            │
│ · · · · · · · · · · · · · · · · · · · · · · · · · · · · · · · · · · · · · ·  │
│   ↑ UPLOAD BANDWIDTH                                                         │
│      [ 142.1 Mbps ]   Peak: 148.6 Mbps   Rating: [ GOOD ]                    │
│      [██████████████████████▍───────────────────]                            │
╰──────────────────────────────────────────────────────────────────────────────╯
╭── ◎ LATENCY & RESPONSIVENESS DYNAMICS ───────────────────────────────────────╮
│   ◎ UNLOADED IDLE LATENCY                                                    │
│      [ 28.4 ms ]   Jitter: ±0.8 ms   Packet Loss: 0.0%                       │
│   ◆ LOADED WORKING LATENCY                                                   │
│      [ 36.2 ms ]   Down: 34.8 ms · Up: 37.6 ms   [+7.8 ms Delta]             │
│ · · · · · · · · · · · · · · · · · · · · · · · · · · · · · · · · · · · · · ·  │
│   ◆ BUFFERBLOAT RESPONSIVENESS                                               │
│      [ 1657 RPM ]   [ GRADE A+ ] ──► ULTRA RESPONSIVE · ESPORTS GRADE        │
│      Latency CDF (min..max) : ▂▃▃▄▄▄▄▅▆▆██  Med: 34.8ms · P90: 36.2ms        │
╰──────────────────────────────────────────────────────────────────────────────╯
╭── ◈ EDGE & HARDWARE TELEMETRY ───────────────────────────────────────────────╮
│   Server Telemetry   ·  FRA Anycast Edge · cwnd: 51 · 0 Retrans              │
│   Kernel TCP FFI     ·  snd_cwnd: 45 · rtt: 28.1ms (min: 24.2ms) · 0 retrans │
│   PHY Link Telemetry ·  eth0 (Ethernet) — Nominal capacity                   │
│   Resource Profile   ·  Connect: 84.2ms · Peak RSS: 7.4 MB · Duration: 11.8s │
╰──────────────────────────────────────────────────────────────────────────────╯
```

</details>

---

## ⚡ Why Kiwi?

| Capability | **Kiwi** | `speedtest-cli` | `fast-cli` | `iperf3` |
| :--- | :---: | :---: | :---: | :---: |
| **Runtime & Footprint** | **~3.5 MiB static Rust** (~5–12 MB RSS) | Python runtime | Node / Chromium | C binary (requires server) |
| **Zero Terminal Hijack** | **In-place DEC Sync HUD** | Line-by-line | Spinner | Text log |
| **Loaded Bufferbloat** | **Loss-aware RPM + Grade + CDF** | Idle ping only | Loaded only | Manual flags |
| **Kernel Socket Telemetry** | **`TCP_INFO` / `TCP_CONNECTION_INFO` FFI** | No | No | Partial |
| **Built-in LAN Server** | **Yes (`--server`, ~20+ Gbps loopback)** | No | No | Yes |
| **Exports & Automation** | **Auto-JSON pipe, Prometheus, SVG, Plain** | JSON / CSV | JSON | JSON |

- **Zero Screen Hijacking**: Renders in-place with DEC Synchronized Output (`\x1b[?2026h/l`), preserves terminal scrollback, and restores cursor state on panic or `SIGINT`/`SIGTERM`/`SIGHUP`.
- **Happy Eyeballs v2 + TLS Guard**: Races IPv6 vs. IPv4 with a 250ms connection delay and 500ms IPv6 TLS handshake guard to bypass PMTUD blackholes automatically.
- **Full-Duplex Saturation (`--bidirectional`)**: Concurrent download + upload stress reveals asymmetric bufferbloat and ACK starvation.
- **Loss-Aware RPM & CDF Sparkline**: Computes `RPM = 60,000 / working_rtt_ms`, penalizes probe loss honestly, and renders an empirical min-to-max CDF sparkline.
- **Kernel TCP FFI Introspection**: Live `getsockopt(TCP_INFO)` (Linux) / `TCP_CONNECTION_INFO` (macOS) polling for `snd_cwnd`, RTT, and retransmissions.
- **Hardened Embedded Server & Multi-Target Audit**: Dual-stack HTTP/1.1 LAN daemon (`--server`) plus matched `--audit-isp` neutrality comparison.

---

## 🎯 Workflows

### Everyday Speed & Bufferbloat Check
```sh
kiwi                  # Standard ~5s download + 5s upload with live Bento HUD
kiwi --fast           # Quick 2s per phase sanity check
kiwi --deep           # 10s deep saturation & extended latency audit
kiwi --bidirectional  # Simultaneous full-duplex upload + download stress
```

### Private LAN / Air-Gapped Benchmarking
```sh
# Machine A (server)
kiwi --server --port 8080

# Machine B (client over plain HTTP)
kiwi --host 192.168.1.100 --port 8080 --http
```

### DevOps, CI/CD & Observability
```sh
kiwi | jq .                      # Auto-switches to JSON when piped (zero ANSI)
kiwi --prometheus                # OpenMetrics / Prometheus text 0.0.4 output
kiwi --plain                     # Zero-ANSI human-readable output for logs/SSH
kiwi --export-svg receipt.svg    # Standalone XML-escaped dark-glass SVG card
```

### Network Engineering & Multi-Gigabit Links
```sh
kiwi --connections 4                         # Parallel flows for high-BDP / multi-gig links
kiwi -I eth0                                 # Bind socket to a specific NIC
kiwi -4                                      # Force IPv4 (or -6 for IPv6)
kiwi --audit-isp                             # Compare primary vs secondary target parity
kiwi --quic --host cloudflare-quic.com       # HTTP/3 QUIC (auto TCP/TLS fallback if blocked)
```

---

## 🛠️ CLI Flag Reference

| Flag | Default | Description |
| :--- | :--- | :--- |
| `--fast` | `false` | Ultra-fast 2s per phase sanity check (`5` idle probes); conflicts with `--deep` |
| `--deep` | `false` | Deep 10s per phase diagnostic (`30` idle probes); conflicts with `--fast` |
| `--bidirectional` | `false` | Simultaneous full-duplex saturation (alias: `--simultaneous`) |
| `--connections <N>` | `1` | Parallel TCP/TLS connections for multi-gigabit saturation (min `1`) |
| `--streams <N>` | `4` | Concurrent multiplexed streams per connection (min `1`) |
| `--host <HOST>` | `speed.cloudflare.com` | Custom target hostname |
| `-p, --port <PORT>` | `443` / `8080` | Target TCP port (`443` for client HTTPS, `8080` for `--server`) |
| `--http` | `false` | Plain unencrypted HTTP for LAN / `--server` tests (alias: `--insecure`) |
| `--server` | `false` | Run Kiwi as an embedded dual-stack HTTP/1.1 LAN speedtest server |
| `--quic` | `false` | HTTP/3 QUIC over UDP mode (automatic Happy Eyeballs TCP fallback if blocked) |
| `--audit-isp` | `false` | Run secondary target neutrality & throttling comparison audit |
| `--audit-host <HOST>` | `speed.edgecompute.app` | Secondary comparison host for `--audit-isp` |
| `-I, --interface <IFACE>` | auto | Bind outbound sockets to a specific interface (e.g. `eth0`, `en0`) |
| `-4` / `-6` | dual-stack | Force IPv4-only or IPv6-only (mutually exclusive) |
| `--json` | auto on pipe | Force machine-readable JSON output; conflicts with `--prometheus` |
| `--prometheus` | `false` | Output metrics in Prometheus exposition format (`0.0.4`); conflicts with `--json` |
| `--plain` | `false` | Headless zero-ANSI plain-text receipt (no Braille or cursor rewinds) |
| `--export-svg <PATH>` | none | Export standalone dark-glass Bento SVG receipt card to `<PATH>` |
| `--low-bandwidth` | `false` | SSH / constrained link mode (throttles HUD to 10 FPS, simpler glyphs) |

> **Automatic Pipeline Detection:** Whenever `stdout` is piped or redirected (`kiwi | jq .` or `kiwi > report.json`), Kiwi automatically emits clean JSON with zero ANSI escapes unless `--plain` or `--prometheus` is specified.

---

## 📐 Architecture

1. **DNS & Socket Dialer (`src/protocol/dns.rs`, `happy_eyeballs.rs`)**: Happy Eyeballs v2 dual-stack race, 500ms IPv6 TLS handshake guard, pre-connect `socket2` device binding, and static `rustls` + `ring` TLS 1.3/1.2 session reuse.
2. **Protocol Workers (`src/protocol/http1.rs`, `h2.rs`, `h3.rs`, `stream.rs`)**: Adaptive chunk sizing, server-ACK verified upload byte accounting, event-driven H2 `poll_capacity` backpressure, and `TrackedStream` `SharedFd` locking for race-free `getsockopt` introspection.
3. **Adaptive Engine & Daemon (`src/engine/runner.rs`, `probe.rs`, `server.rs`)**: Unified sequential/bidirectional runner with 500ms sliding-window peak sampling, bounded concurrent teardown (excluded from throughput timing), and hardened dual-stack HTTP/1.1 daemon (256-client cap).
4. **Telemetry & Renderers (`src/platform/`, `src/ui/`)**: OS routing/PHY link diagnostics, real kernel Peak RSS (`getrusage` / `GetProcessMemoryInfo`), fractional-block Bento HUD, zero-ANSI plain output, Prometheus exposition, and XML-safe SVG cards.

---

## ❓ Troubleshooting & FAQ

<details>
<summary><b><code>kiwi: command not found</code> right after installing on Linux or macOS</b></summary>

`curl ... | sh` runs in a subshell, so it cannot mutate your already-open terminal's `PATH`. Either run the exact `export PATH=... && kiwi` line printed by the installer, or open a new terminal window (your `~/.zshrc`, `~/.bashrc`, `~/.config/fish/config.fish`, or `~/.profile` was updated automatically). On Apple Silicon Macs with Homebrew, `/opt/homebrew/bin` is used automatically when writable so `kiwi` works immediately.

</details>

<details>
<summary><b>Boxes or glyphs look garbled on Windows</b></summary>

Use **Windows Terminal** (default on Windows 11) for full TrueColor + Unicode Bento rendering. On legacy Windows 10 `conhost.exe` or `cmd.exe`, pass `kiwi --plain` for clean ASCII output.

</details>

<details>
<summary><b><code>-I / --interface</code> fails with permission denied on Linux (or unsupported on Windows)</b></summary>

Binding directly to a device via `SO_BINDTODEVICE` on Linux requires `CAP_NET_RAW` (or `sudo`). On macOS, `IP_BOUND_IF`/`IPV6_BOUND_IF` works unprivileged. On Windows, device-level binding via `-I` is not implemented and returns an explicit unsupported error.

</details>

<details>
<summary><b>Why does <code>--quic</code> fall back to TCP/TLS against <code>speed.cloudflare.com</code>?</b></summary>

`speed.cloudflare.com` currently serves HTTP/1.1 over TLS 1.3 only (no `h3` ALPN). When QUIC negotiation fails or is blocked by a firewall, Kiwi automatically falls back to Happy Eyeballs TCP/TLS so the test completes reliably. Use `--quic --host <h3-enabled-host>` to benchmark HTTP/3 directly.

</details>

<details>
<summary><b>Can I pin a specific version or customize the install path?</b></summary>

Yes:
- **Linux / macOS**: `curl -fsSL https://raw.githubusercontent.com/Tribal-Chief-001/Kiwi/main/install.sh | KIWI_VERSION=v1.2.0 KIWI_INSTALL_DIR="$HOME/bin" sh`
- **Windows (PowerShell)**: `$env:KIWI_VERSION="v1.2.0"; $env:KIWI_INSTALL_DIR="C:\Tools\Kiwi"; irm https://raw.githubusercontent.com/Tribal-Chief-001/Kiwi/main/install.ps1 | iex`

</details>

---

## 📄 License

Kiwi is open-source software licensed under the **[MIT License](LICENSE)**.
