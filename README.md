# 🥝 Kiwi: Zero-Hijack CLI Network Intelligence & Speedtest Engine

<p align="center">
  <b>Ultra-fast, in-place network intelligence, loss-aware bufferbloat responsiveness analytics, kernel TCP introspection, and speedtest engine engineered in Rust.</b>
</p>

<p align="center">
  <a href="https://github.com/Tribal-Chief-001/Kiwi/releases/latest"><img src="https://img.shields.io/github/v/release/Tribal-Chief-001/Kiwi?color=brightgreen&label=Kiwi%20Release" alt="Latest Release" /></a>
  <a href="https://github.com/Tribal-Chief-001/Kiwi/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Tribal-Chief-001/Kiwi/ci.yml?branch=main&label=CI" alt="CI Status" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="License: MIT" /></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-2024_Edition-orange.svg" alt="Rust 2024" /></a>
  <img src="https://img.shields.io/badge/Binary_Size-3.5_MiB-success.svg" alt="Binary Size 3.5 MiB" />
  <img src="https://img.shields.io/badge/TLS-Static_Rustls_Ring-success.svg" alt="Zero System OpenSSL" />
  <img src="https://img.shields.io/badge/Platforms-Linux_·_macOS_·_Windows-lightgrey.svg" alt="Cross-Platform" />
</p>

---

## ⚡ Core Capabilities

Traditional CLI speedtests spawn alternate terminal buffers, depend on heavy browser/Node/Python runtimes or system OpenSSL libraries, or report raw throughput without exposing bufferbloat or socket-level health. **Kiwi** ships as a single **3.5 MiB** native executable with:

- **Zero Terminal Screen Hijacking**: Renders live updates **in-place** directly beneath your prompt using relative ANSI cursor rewinds and DEC Synchronized Output (`\x1b[?2026h` / `\x1b[?2026l`). Never triggers `smcup`/`rmcup`, preserves terminal scrollback, and restores cursor state on panic or `SIGINT`/`SIGTERM`/`SIGHUP`.
- **Low Memory Footprint (~5–12 MB Peak RSS)**: Streams response payloads into reusable stack buffers (`[u8; 16384]`) and measures real OS kernel Peak RSS via `getrusage(RUSAGE_SELF)` / `GetProcessMemoryInfo`.
- **Happy Eyeballs v2 (RFC 8305) + 500ms TLS Guard**: Races IPv6 vs. IPv4 with a 250ms connection delay and 500ms IPv6 TLS handshake guard to bypass PMTUD blackholes automatically, plus pre-connect `SO_BINDTODEVICE` / `IP_BOUND_IF` interface binding (`-I`).
- **Simultaneous Full-Duplex Saturation (`--bidirectional`)**: Saturated concurrent bidirectional traffic across Linux, macOS, and Windows to surface asymmetric bufferbloat and ACK starvation.
- **Loss-Aware RPM & Empirical Latency CDF Sparkline**: Quantifies loaded Round-trips Per Minute (`RPM = 60,000 / working_rtt_ms`), penalizes probe loss explicitly, and renders a min-to-max latency CDF sparkline (` ▂▃▄▅▆▇█`).
- **Kernel `tcp_info` FFI Introspection**: Live socket polling via `getsockopt(TCP_INFO)` on Linux and `TCP_CONNECTION_INFO` on macOS, reporting `snd_cwnd`, smoothed/min RTT, and retransmissions alongside edge headers.
- **Hardened Embedded LAN Daemon (`--server` / `-p`)**: Dual-stack HTTP/1.1 speedtest server supporting `GET /down`, `POST /up` (Content-Length & chunked), and `GET /health` for private LAN / air-gapped benchmarking (~20+ Gbps loopback).
- **Multi-Target Comparison Audit (`--audit-isp`)**: Benchmarks throughput and idle latency parity against a secondary target (`--audit-host`, defaults to `speed.edgecompute.app`) under matched stream/duration settings.
- **HTTP/3 QUIC Mode (`--quic`)**: QUIC/UDP transport via `quinn` + `h3` with Happy Eyeballs IPv6->IPv4 fallback and automatic TCP/TLS fallback if a host closes or filters QUIC.
- **Clean Observability & Vector Exports**: Pipe-safe JSON (`--json` or auto-detected non-TTY stdout), OpenMetrics / Prometheus (`--prometheus`), zero-ANSI plain text (`--plain`), and standalone XML-escaped SVG receipt cards (`--export-svg`).

---

## 📊 Bento-Box Receipt Preview

```text
╭── 🥝 KIWI BENCHMARK RECEIPT  [ v1.2.0 ] ─────────────────────────────────────╮
│     . · ⡀ ÷ ⣠⣄ ÷ ⡀ · .      NETWORK INTELLIGENCE & IDENTITY                  │
│   · ÷ * # ⣶ ⣿⣿ ⣶ # * ÷ ·    · · · · · · · · · · · · · · · · · · · · · ·      │
│  : ÷ # @ ⣿ ⠿  ⠿ ⣿ @ # ÷ :   Client    ·  152.58.56.86 (AS55836)             │
│ · ÷ % ⣾ ⡿ ⠋ ·· ⠙ ⢿ ⣾ % ÷ ·  Location  ·  Bhopal, IN                         │
│ : + # ⣿ ⡿ · ⠂⠐ · ⢿ ⣿ # + :  Edge Node ·  NAG Anycast Fleet                   │
│ · ÷ % ⣾ ⡿ ⠋ ·· ⠙ ⢿ ⣾ % ÷ ·  Transport ·  IPv4 · http/1.1 over TLS 1.3       │
│  : ÷ # @ ⣿ ⠿  ⠿ ⣿ @ # ÷ :   Target    ·  speed.cloudflare.com                │
│   · ⣀ * # ⣶ ⣿⣿ ⣶ # * ⣀ ·    Session   ·  Saturated · Zero Loss             │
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
│   Server Telemetry   ·  NAG Anycast Edge · cwnd: 51 · 0 Retrans              │
│   Kernel TCP FFI     ·  snd_cwnd: 45 · rtt: 28.1ms (min: 24.2ms) · 0 retrans │
│   PHY Link Telemetry ·  wlp0s20f3 (Wi-Fi) — Nominal capacity                 │
│   Resource Profile   ·  Connect: 84.2ms · Peak RSS: 7.4 MB · Duration: 11.8s │
╰──────────────────────────────────────────────────────────────────────────────╯
```

---

## 📦 Universal Installation

### 🐧 Linux & 🍎 macOS (Terminal)
```bash
curl -fsSL https://raw.githubusercontent.com/Tribal-Chief-001/Kiwi/main/install.sh | bash
```

### 🪟 Windows (PowerShell / Windows Terminal)
```powershell
irm https://raw.githubusercontent.com/Tribal-Chief-001/Kiwi/main/install.ps1 | iex
```

### 🦀 Cargo (From Source)
```bash
cargo install --git https://github.com/Tribal-Chief-001/Kiwi.git --force
```

### 🔨 Local Build
```bash
git clone https://github.com/Tribal-Chief-001/Kiwi.git
cd Kiwi
cargo build --release
sudo cp target/release/kiwi /usr/local/bin/
```

---

## 🛠️ Complete CLI Flag Reference

```bash
# Standard benchmark (~5s download + 5s upload, live in-place HUD)
kiwi

# Ultra-fast 2s per phase sanity check / 10s deep diagnostic
kiwi --fast
kiwi --deep

# Simultaneous full-duplex saturation
kiwi --bidirectional

# Multi-connection parallel flows for high-BDP / multi-gigabit links
kiwi --connections 4

# Embedded LAN speedtest server daemon + plain HTTP client test
kiwi --server --port 8080
kiwi --host 192.168.1.100 --port 8080 --http

# HTTP/3 QUIC transport mode (automatic Happy Eyeballs TCP fallback if blocked)
kiwi --quic --host cloudflare-quic.com

# Secondary target comparison audit
kiwi --audit-isp --audit-host speed.edgecompute.app

# Observability & export modes
kiwi --json
kiwi --prometheus
kiwi --plain
kiwi --export-svg receipt.svg

# Interface binding & IP family controls
kiwi -I eth0
kiwi -4
kiwi -6
kiwi --low-bandwidth
```

### 🤖 Automatic Pipeline Detection
When stdout is redirected or piped (`kiwi | jq .` or `kiwi > report.json`), Kiwi switches to headless JSON output automatically with zero ANSI escapes.

---

## 📐 Architecture Overview

1. **DNS & Socket Dialer (`src/protocol/dns.rs`, `happy_eyeballs.rs`)**: Happy Eyeballs v2 dual-stack race, 500ms IPv6 TLS handshake guard, pre-connect `socket2` device binding, and static `rustls` + `ring` TLS 1.3/1.2 session reuse.
2. **Protocol Workers (`src/protocol/http1.rs`, `h2.rs`, `h3.rs`, `stream.rs`)**: Adaptive chunk sizing (starts conservatively on lossy/cellular links and scales up smoothly on high-capacity pipes), server-ACK verified upload byte accounting, cooperative `PROBE_PENDING` yielding, and `TrackedStream` `SharedFd` locking for use-after-close-free `getsockopt` introspection.
3. **Adaptive Engine & Daemon (`src/engine/runner.rs`, `probe.rs`, `server.rs`)**: Unified sequential/bidirectional saturation runner with 500ms sliding-window peak sampling, bounded concurrent teardown (excluded from throughput timing), and buffered HTTP/1.1 daemon.
4. **Telemetry & Renderers (`src/platform/`, `src/ui/`)**: OS routing/PHY link diagnostics, kernel Peak RSS (`getrusage` / `GetProcessMemoryInfo`), fractional-block Bento HUD, zero-ANSI plain output, Prometheus exposition, and XML-safe SVG cards.

---

## 📄 License

Kiwi is open-source software licensed under the **[MIT License](LICENSE)**.
