use crate::cli::Cli;
use crate::engine::probe::ClientHandle;
use crate::metrics::{
    BenchmarkReport, BufferbloatGrade, EdgeTelemetry, IspAuditReport, LatencyStats,
    ResourceProfile, ThroughputStats,
};
use crate::platform::detect_platform_info;
use crate::protocol::dns::{DnsCandidates, resolve_host};
use crate::protocol::h2::H2Client;
use crate::protocol::h3::H3Client;
use crate::protocol::happy_eyeballs::connect_happy_eyeballs_ext;
use crate::protocol::http1::Http1Client;
use crate::protocol::stream::{SharedFd, read_tcp_info_from_shared};
use crate::ui::{LiveUiState, TerminalRenderer, TestPhase};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use tokio::time::sleep;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SaturationMode {
    Download,
    Upload,
    Bidirectional,
}

struct SaturationConfig<'a> {
    host: &'a str,
    streams: usize,
    connections: usize,
    duration: Duration,
    mode: SaturationMode,
    suppress_ui: bool,
    low_bandwidth: bool,
    plain_http: bool,
    probe_pending: Arc<AtomicBool>,
    candidates: &'a DnsCandidates,
    specified_iface: Option<&'a str>,
}

struct SaturationResult {
    down_stats: ThroughputStats,
    up_stats: ThroughputStats,
    latency: LatencyStats,
    telemetry: Option<EdgeTelemetry>,
}

pub async fn run_benchmark(cli: &Cli) -> Result<BenchmarkReport, Box<dyn std::error::Error>> {
    let bench_start = Instant::now();

    // 1. Link Layer Telemetry
    let platform_info = detect_platform_info(cli.interface.as_deref());

    let is_json = cli.is_json_effective();
    let is_plain = cli.is_plain_effective();

    if cli.plain && !is_json && !cli.prometheus {
        println!(
            "KIWI: Starting network intelligence benchmark on {}...",
            platform_info.interface_name
        );
    }

    // 2. DNS Resolution via Happy Eyeballs candidates
    let port = cli.port.unwrap_or(if cli.http { 80 } else { 443 });
    let effective_plain_http = cli.http || (port != 443 && port != 8443);
    let candidates = resolve_host(&cli.host, port, cli.ipv4_only, cli.ipv6_only).await?;

    // 3. Establish connection (HTTP/3 QUIC if --quic and not --http, else TCP/TLS with Happy Eyeballs)
    let (mut client, proto_desc, cold_start_ms) = if cli.quic && !effective_plain_http {
        match H3Client::connect_with_iface(&cli.host, &candidates, cli.interface.as_deref()).await {
            Ok(h3) => {
                let cold_start = bench_start.elapsed().as_secs_f64() * 1000.0;
                let ip_family = if h3.peer_addr.is_ipv6() {
                    "Dual-Stack IPv6"
                } else {
                    "IPv4"
                };
                let desc = format!("{} ({}) · HTTP/3 (QUIC/UDP)", ip_family, h3.peer_addr.ip());
                (ClientHandle::H3(h3), desc, cold_start)
            }
            Err(e) => {
                if cli.plain && !is_json && !cli.prometheus {
                    eprintln!(
                        "  [!] HTTP/3 QUIC connection to {} failed ({}), falling back to Happy Eyeballs TCP/TLS...",
                        cli.host, e
                    );
                }
                establish_tcp_client(
                    &cli.host,
                    &candidates,
                    cli.interface.as_deref(),
                    effective_plain_http,
                    bench_start,
                )
                .await?
            }
        }
    } else {
        establish_tcp_client(
            &cli.host,
            &candidates,
            cli.interface.as_deref(),
            effective_plain_http,
            bench_start,
        )
        .await?
    };

    // 4. Initialize Live UI State & Terminal Renderer
    let mut renderer = TerminalRenderer::new(is_plain || is_json, cli.low_bandwidth);

    let mut ui_state = LiveUiState {
        phase: TestPhase::IdleLatency,
        current_mbps: 0.0,
        peak_mbps: 0.0,
        down_mbps: 0.0,
        up_mbps: 0.0,
        total_bytes: 0,
        elapsed_secs: 0.0,
        active_streams: 1,
        throughput_history: Vec::new(),
        idle_stats: None,
        live_loaded_ping_ms: None,
        edge_telemetry: EdgeTelemetry::default(),
        protocol_desc: proto_desc.clone(),
        frame_tick: 0,
    };

    let probe_pending = Arc::new(AtomicBool::new(false));

    // 5. Phase 1: Baseline Unloaded Idle Latency
    if !is_plain && !is_json {
        renderer.render_frame(&ui_state);
    }

    let idle_probes_count = cli.idle_probe_count();
    let mut running_idle_samples = Vec::with_capacity(idle_probes_count);
    let (idle_stats, mut edge_telemetry_opt) =
        crate::engine::probe::run_idle_latency_test_with_progress_ext(
            &mut client,
            idle_probes_count,
            &probe_pending,
            &cli.host,
            &candidates,
            cli.interface.as_deref(),
            effective_plain_http,
            |probe_idx, rtt_ms, telem| {
                if !is_plain && !is_json {
                    running_idle_samples.push(rtt_ms);
                    ui_state.idle_stats = Some(LatencyStats::calculate(
                        running_idle_samples.clone(),
                        probe_idx,
                    ));
                    ui_state.live_loaded_ping_ms = Some(rtt_ms);
                    ui_state.elapsed_secs = bench_start.elapsed().as_secs_f64();
                    if let Some(t) = telem {
                        merge_telemetry(&mut ui_state.edge_telemetry, t.clone());
                    }
                    renderer.render_frame(&ui_state);
                }
            },
        )
        .await;

    let mut edge_telemetry = edge_telemetry_opt.take().unwrap_or_default();
    ui_state.idle_stats = Some(idle_stats.clone());
    ui_state.edge_telemetry = edge_telemetry.clone();

    if cli.plain && !is_json && !cli.prometheus {
        println!(
            "  Idle Latency: {:.1} ms (Jitter: ±{:.1} ms, Loss: {:.1}%)",
            idle_stats.median_ms, idle_stats.jitter_ms, idle_stats.packet_loss_pct
        );
    }

    // 6. Phase 2 & 3: Saturation Tests (Simultaneous Full-Duplex or Sequential)
    let phase_duration = Duration::from_secs_f64(cli.phase_duration_secs());
    let (download_stats, upload_stats, loaded_down_latency, loaded_up_latency) = if cli
        .bidirectional
    {
        ui_state.phase = TestPhase::Bidirectional;
        ui_state.active_streams = cli.streams * 2;
        ui_state.throughput_history.clear();

        let cfg = SaturationConfig {
            host: &cli.host,
            streams: cli.streams,
            connections: cli.connections.max(1),
            duration: phase_duration,
            mode: SaturationMode::Bidirectional,
            suppress_ui: is_plain || is_json,
            low_bandwidth: cli.low_bandwidth,
            plain_http: effective_plain_http,
            probe_pending: probe_pending.clone(),
            candidates: &candidates,
            specified_iface: cli.interface.as_deref(),
        };
        let res = run_saturation_phase(&mut client, cfg, &mut ui_state, &mut renderer).await;

        if let Some(t) = res.telemetry {
            merge_telemetry(&mut edge_telemetry, t);
            ui_state.edge_telemetry = edge_telemetry.clone();
        }

        if cli.plain && !is_json && !cli.prometheus {
            println!(
                "  Full-Duplex Saturation: Down {:.1} Mbps (Peak: {:.1}) / Up {:.1} Mbps (Peak: {:.1}) | Loaded P90: {:.1} ms",
                res.down_stats.mbps,
                res.down_stats.peak_mbps,
                res.up_stats.mbps,
                res.up_stats.peak_mbps,
                res.latency.p90_ms
            );
        }

        (
            res.down_stats,
            res.up_stats,
            res.latency.clone(),
            res.latency,
        )
    } else {
        // Sequential Download Test
        ui_state.phase = TestPhase::Download;
        ui_state.active_streams = cli.streams;
        ui_state.throughput_history.clear();

        let down_cfg = SaturationConfig {
            host: &cli.host,
            streams: cli.streams,
            connections: cli.connections.max(1),
            duration: phase_duration,
            mode: SaturationMode::Download,
            suppress_ui: is_plain || is_json,
            low_bandwidth: cli.low_bandwidth,
            plain_http: effective_plain_http,
            probe_pending: probe_pending.clone(),
            candidates: &candidates,
            specified_iface: cli.interface.as_deref(),
        };
        let down_res =
            run_saturation_phase(&mut client, down_cfg, &mut ui_state, &mut renderer).await;

        if let Some(t) = down_res.telemetry {
            merge_telemetry(&mut edge_telemetry, t);
            ui_state.edge_telemetry = edge_telemetry.clone();
        }

        if cli.plain && !is_json && !cli.prometheus {
            println!(
                "  Download Throughput: {:.1} Mbps (Peak: {:.1} Mbps, Loaded P90: {:.1} ms)",
                down_res.down_stats.mbps, down_res.down_stats.peak_mbps, down_res.latency.p90_ms
            );
        }

        // Re-validate client connection health before Upload phase
        let client_healthy = match &mut client {
            ClientHandle::H2(h2) => h2.send_request.clone().ready().await.is_ok(),
            ClientHandle::Http1(_) | ClientHandle::H3(_) => true,
        };
        if !client_healthy
            && let Ok(conn) = connect_happy_eyeballs_ext(
                &cli.host,
                &candidates,
                cli.interface.as_deref(),
                effective_plain_http,
            )
            .await
        {
            let is_h2 = conn.alpn.as_deref().map(|p| p == b"h2").unwrap_or(false);
            if is_h2 {
                if let Ok(new_h2) = H2Client::new(conn.stream, cli.host.clone()).await {
                    client = ClientHandle::H2(new_h2);
                }
            } else {
                client =
                    ClientHandle::Http1(Box::new(Http1Client::new(conn.stream, cli.host.clone())));
            }
        }

        // Sequential Upload Test
        ui_state.phase = TestPhase::Upload;
        ui_state.active_streams = cli.streams;
        ui_state.throughput_history.clear();

        let up_cfg = SaturationConfig {
            host: &cli.host,
            streams: cli.streams,
            connections: cli.connections.max(1),
            duration: phase_duration,
            mode: SaturationMode::Upload,
            suppress_ui: is_plain || is_json,
            low_bandwidth: cli.low_bandwidth,
            plain_http: effective_plain_http,
            probe_pending: probe_pending.clone(),
            candidates: &candidates,
            specified_iface: cli.interface.as_deref(),
        };
        let up_res = run_saturation_phase(&mut client, up_cfg, &mut ui_state, &mut renderer).await;

        if let Some(t) = up_res.telemetry {
            merge_telemetry(&mut edge_telemetry, t);
            ui_state.edge_telemetry = edge_telemetry.clone();
        }

        if cli.plain && !is_json && !cli.prometheus {
            println!(
                "  Upload Throughput: {:.1} Mbps (Peak: {:.1} Mbps, Loaded P90: {:.1} ms)",
                up_res.up_stats.mbps, up_res.up_stats.peak_mbps, up_res.latency.p90_ms
            );
        }

        (
            down_res.down_stats,
            up_res.up_stats,
            down_res.latency,
            up_res.latency,
        )
    };

    // 7. Compute Responsiveness & Bufferbloat Grading (loss-aware)
    let responsiveness = BufferbloatGrade::compute_with_loss(
        idle_stats.median_ms,
        loaded_down_latency.p90_ms,
        loaded_down_latency.packet_loss_pct,
        Some(loaded_up_latency.p90_ms),
        loaded_up_latency.packet_loss_pct,
    );

    // 8. Optional ISP Speedtest Neutrality Audit
    let isp_audit = if cli.audit_isp {
        ui_state.phase = TestPhase::AuditIsp;
        ui_state.throughput_history.clear();
        ui_state.current_mbps = 0.0;
        ui_state.peak_mbps = 0.0;
        if !is_plain && !is_json {
            renderer.render_frame(&ui_state);
        } else if cli.plain && !is_json && !cli.prometheus {
            println!(
                "  Starting ISP Speedtest Neutrality Audit: {} (Comparison) vs {} (Primary)...",
                cli.audit_host, cli.host
            );
        }

        match run_audit_target(&cli.audit_host, cli, &mut renderer, &mut ui_state).await {
            Ok((audit_mbps, audit_idle_ms)) => {
                let audit_report = IspAuditReport::compute(
                    &cli.audit_host,
                    audit_mbps,
                    audit_idle_ms,
                    &cli.host,
                    download_stats.mbps,
                    idle_stats.median_ms,
                );
                if cli.plain && !is_json && !cli.prometheus {
                    println!(
                        "  ISP Neutrality Audit: {} (Ratio: {:.2})\n     Comparison: {:.1} Mbps vs Primary: {:.1} Mbps",
                        audit_report.verdict,
                        audit_report.neutrality_ratio,
                        audit_report.anycast_download_mbps,
                        audit_report.on_net_download_mbps
                    );
                }
                Some(audit_report)
            }
            Err(e) => {
                if cli.plain && !is_json && !cli.prometheus {
                    eprintln!(
                        "  [!] ISP Neutrality Audit failed against {}: {}",
                        cli.audit_host, e
                    );
                }
                None
            }
        }
    } else {
        None
    };

    let total_elapsed = bench_start.elapsed().as_secs_f64();
    let current_rss = ResourceProfile::current_rss_mb();

    let report = BenchmarkReport {
        version: env!("CARGO_PKG_VERSION").to_string(),
        timestamp: utc_rfc3339_now(),
        target_host: cli.host.clone(),
        protocol: proto_desc,
        is_bidirectional: cli.bidirectional,
        edge: edge_telemetry,
        idle_latency: idle_stats,
        download: download_stats,
        loaded_down_latency,
        upload: upload_stats,
        loaded_up_latency,
        responsiveness,
        platform: platform_info,
        resources: ResourceProfile {
            cold_start_ms,
            peak_rss_mb: current_rss,
            duration_secs: total_elapsed,
        },
        isp_audit,
    };

    // 9. Output formatting
    ui_state.phase = TestPhase::Complete;
    if cli.prometheus {
        let prom_str = crate::ui::prometheus::format_prometheus(&report);
        print!("{}", prom_str);
    } else if is_json {
        let json_str = serde_json::to_string_pretty(&report)?;
        println!("{}", json_str);
    } else {
        renderer.finish_and_print_receipt(&report);
    }

    if let Some(ref svg_path) = cli.export_svg {
        if let Err(e) = crate::ui::svg::export_svg(&report, svg_path) {
            eprintln!("[!] Failed to export SVG receipt to {}: {}", svg_path, e);
        } else if !cli.prometheus && !is_json {
            println!("  Vector SVG receipt card exported to: {}", svg_path);
        }
    }

    Ok(report)
}

async fn establish_tcp_client(
    host: &str,
    candidates: &DnsCandidates,
    iface: Option<&str>,
    plain_http: bool,
    bench_start: Instant,
) -> Result<(ClientHandle, String, f64), Box<dyn std::error::Error>> {
    let conn = connect_happy_eyeballs_ext(host, candidates, iface, plain_http).await?;
    let cold_start = bench_start.elapsed().as_secs_f64() * 1000.0;
    let ip_family = if conn.is_ipv6 {
        "Dual-Stack IPv6"
    } else {
        "IPv4"
    };
    let desc = if conn.stream.is_tls() {
        let alpn = conn
            .alpn
            .as_deref()
            .map(|p| String::from_utf8_lossy(p).into_owned())
            .unwrap_or_else(|| "http/1.1".to_string());
        format!(
            "{} ({}) · {} over TLS 1.3",
            ip_family,
            conn.peer_addr.ip(),
            alpn
        )
    } else {
        format!(
            "{} ({}) · HTTP/1.1 (LAN / Plain)",
            ip_family,
            conn.peer_addr.ip()
        )
    };
    let is_h2 = conn.alpn.as_deref().map(|p| p == b"h2").unwrap_or(false);
    let client = if is_h2 {
        ClientHandle::H2(H2Client::new(conn.stream, host.to_string()).await?)
    } else {
        ClientHandle::Http1(Box::new(Http1Client::new(conn.stream, host.to_string())))
    };
    Ok((client, desc, cold_start))
}

/// Pure-Rust UTC RFC 3339 timestamp using Howard Hinnant's civil-from-days algorithm.
fn utc_rfc3339_now() -> String {
    use std::time::SystemTime;
    let secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let days = (secs / 86_400) as i64;
    let sod = secs % 86_400;
    let hour = sod / 3600;
    let min = (sod % 3600) / 60;
    let sec = sod % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };

    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year, m, d, hour, min, sec
    )
}

fn merge_telemetry(target: &mut EdgeTelemetry, new_data: EdgeTelemetry) {
    if target.colo.is_empty() && !new_data.colo.is_empty() {
        target.colo = new_data.colo;
    }
    if target.asn.is_none() && new_data.asn.is_some() {
        target.asn = new_data.asn;
    }
    if target.city.is_empty() && !new_data.city.is_empty() {
        target.city = new_data.city;
    }
    if target.country.is_empty() && !new_data.country.is_empty() {
        target.country = new_data.country;
    }
    if target.client_ip.is_empty() && !new_data.client_ip.is_empty() {
        target.client_ip = new_data.client_ip;
    }
    if new_data
        .cf_l4_cwnd
        .is_some_and(|v| v > 0 || target.cf_l4_cwnd.is_none())
    {
        target.cf_l4_cwnd = new_data.cf_l4_cwnd;
    }
    if new_data.cf_l4_retrans.is_some() {
        target.cf_l4_retrans = new_data.cf_l4_retrans;
    }
    if new_data
        .cf_l4_rtt_us
        .is_some_and(|v| v > 0 || target.cf_l4_rtt_us.is_none())
    {
        target.cf_l4_rtt_us = new_data.cf_l4_rtt_us;
    }
    if new_data
        .cf_l4_min_rtt_us
        .is_some_and(|v| v > 0 || target.cf_l4_min_rtt_us.is_none())
    {
        target.cf_l4_min_rtt_us = new_data.cf_l4_min_rtt_us;
    }
    if new_data
        .cf_l4_delivery_rate
        .is_some_and(|v| v > 0 || target.cf_l4_delivery_rate.is_none())
    {
        target.cf_l4_delivery_rate = new_data.cf_l4_delivery_rate;
    }
    if new_data.kernel_tcp.is_some() {
        target.kernel_tcp = new_data.kernel_tcp;
    }
}

async fn run_audit_target(
    audit_host: &str,
    cli: &Cli,
    renderer: &mut TerminalRenderer,
    ui_state: &mut LiveUiState,
) -> Result<(f64, f64), Box<dyn std::error::Error>> {
    let audit_port = 443;
    let audit_candidates =
        resolve_host(audit_host, audit_port, cli.ipv4_only, cli.ipv6_only).await?;
    let (mut audit_client, _, _) = establish_tcp_client(
        audit_host,
        &audit_candidates,
        cli.interface.as_deref(),
        false,
        Instant::now(),
    )
    .await?;

    let probe_pending = Arc::new(AtomicBool::new(false));
    let (idle_stats, _) = crate::engine::probe::run_idle_latency_test_with_progress_ext(
        &mut audit_client,
        5,
        &probe_pending,
        audit_host,
        &audit_candidates,
        cli.interface.as_deref(),
        false,
        |_, _, _| {},
    )
    .await;

    // Match duration, streams, and connection count with primary test for fair apples-to-apples comparison
    let audit_duration = Duration::from_secs_f64(cli.phase_duration_secs());
    let config = SaturationConfig {
        host: audit_host,
        streams: cli.streams,
        connections: cli.connections.max(1),
        duration: audit_duration,
        mode: SaturationMode::Download,
        suppress_ui: cli.is_plain_effective() || cli.is_json_effective(),
        low_bandwidth: cli.low_bandwidth,
        plain_http: false,
        probe_pending,
        candidates: &audit_candidates,
        specified_iface: cli.interface.as_deref(),
    };

    let res = run_saturation_phase(&mut audit_client, config, ui_state, renderer).await;
    Ok((res.down_stats.mbps, idle_stats.median_ms))
}

async fn run_saturation_phase(
    client: &mut ClientHandle,
    config: SaturationConfig<'_>,
    ui_state: &mut LiveUiState,
    renderer: &mut TerminalRenderer,
) -> SaturationResult {
    let down_bytes = Arc::new(AtomicU64::new(0));
    let up_bytes = Arc::new(AtomicU64::new(0));
    let stop_signal = Arc::new(AtomicBool::new(false));
    let loaded_samples = Arc::new(Mutex::new(Vec::new()));
    let captured_telemetry = Arc::new(Mutex::new(None));
    let active_fd_slot: Arc<Mutex<Option<SharedFd>>> = Arc::new(Mutex::new(client.fd_slot()));

    let mut stream_handles = Vec::with_capacity(if config.mode == SaturationMode::Bidirectional {
        config.streams * 2
    } else {
        config.streams
    });

    let spawn_download = matches!(
        config.mode,
        SaturationMode::Download | SaturationMode::Bidirectional
    );
    let spawn_upload = matches!(
        config.mode,
        SaturationMode::Upload | SaturationMode::Bidirectional
    );

    match client {
        ClientHandle::H2(h2) => {
            let mut conn_pool = vec![(h2.send_request.clone(), h2.fd_slot.clone())];
            if config.connections > 1 {
                for _ in 1..config.connections {
                    if let Ok(conn) = connect_happy_eyeballs_ext(
                        config.host,
                        config.candidates,
                        config.specified_iface,
                        config.plain_http,
                    )
                    .await
                        && let Ok(extra_h2) =
                            H2Client::new(conn.stream, config.host.to_string()).await
                    {
                        conn_pool.push((extra_h2.send_request, extra_h2.fd_slot));
                    }
                }
            }

            for direction_down in [true, false] {
                if direction_down && !spawn_download {
                    continue;
                }
                if !direction_down && !spawn_upload {
                    continue;
                }
                for i in 0..config.streams {
                    let (send_req, fd) = conn_pool[i % conn_pool.len()].clone();
                    let host_clone = config.host.to_string();
                    let candidates_clone = config.candidates.clone();
                    let iface_clone = config.specified_iface.map(|s| s.to_string());
                    let bytes_counter = if direction_down {
                        down_bytes.clone()
                    } else {
                        up_bytes.clone()
                    };
                    let stop_flag = stop_signal.clone();
                    let probe_flag = config.probe_pending.clone();
                    let telem_target = captured_telemetry.clone();
                    let fd_target = active_fd_slot.clone();
                    let plain_http = config.plain_http;

                    let handle = tokio::spawn(async move {
                        let mut current_send_req = send_req;
                        let mut current_fd = fd;
                        while !stop_flag.load(Ordering::Relaxed) {
                            {
                                let mut g = fd_target.lock().await;
                                *g = Some(current_fd.clone());
                            }
                            let res = if direction_down {
                                H2Client::run_download_stream(
                                    current_send_req.clone(),
                                    host_clone.clone(),
                                    5_000_000,
                                    bytes_counter.clone(),
                                    stop_flag.clone(),
                                    probe_flag.clone(),
                                )
                                .await
                            } else {
                                H2Client::run_upload_stream(
                                    current_send_req.clone(),
                                    host_clone.clone(),
                                    bytes_counter.clone(),
                                    stop_flag.clone(),
                                    probe_flag.clone(),
                                )
                                .await
                            };
                            if let Ok(Some(t)) = res {
                                let mut guard = telem_target.lock().await;
                                if guard.is_none() {
                                    *guard = Some(t);
                                }
                            }

                            if !stop_flag.load(Ordering::Relaxed) {
                                if let Ok(conn) = connect_happy_eyeballs_ext(
                                    &host_clone,
                                    &candidates_clone,
                                    iface_clone.as_deref(),
                                    plain_http,
                                )
                                .await
                                {
                                    if let Ok(new_h2) =
                                        H2Client::new(conn.stream, host_clone.clone()).await
                                    {
                                        current_send_req = new_h2.send_request;
                                        current_fd = new_h2.fd_slot;
                                    }
                                } else {
                                    sleep(Duration::from_millis(50)).await;
                                }
                            }
                        }
                    });
                    stream_handles.push(handle);
                }
            }
        }
        ClientHandle::Http1(_) => {
            for direction_down in [true, false] {
                if direction_down && !spawn_download {
                    continue;
                }
                if !direction_down && !spawn_upload {
                    continue;
                }
                for _ in 0..config.streams {
                    let host_clone = config.host.to_string();
                    let candidates_clone = config.candidates.clone();
                    let iface_clone = config.specified_iface.map(|s| s.to_string());
                    let bytes_counter = if direction_down {
                        down_bytes.clone()
                    } else {
                        up_bytes.clone()
                    };
                    let stop_flag = stop_signal.clone();
                    let probe_flag = config.probe_pending.clone();
                    let telem_target = captured_telemetry.clone();
                    let fd_target = active_fd_slot.clone();
                    let plain_http = config.plain_http;

                    let handle = tokio::spawn(async move {
                        while !stop_flag.load(Ordering::Relaxed) {
                            if let Ok(conn) = connect_happy_eyeballs_ext(
                                &host_clone,
                                &candidates_clone,
                                iface_clone.as_deref(),
                                plain_http,
                            )
                            .await
                            {
                                let h1_stream = Http1Client::new(conn.stream, host_clone.clone());
                                {
                                    let mut g = fd_target.lock().await;
                                    *g = Some(h1_stream.fd_slot.clone());
                                }
                                let res = if direction_down {
                                    h1_stream
                                        .run_download_stream(
                                            5_000_000,
                                            bytes_counter.clone(),
                                            stop_flag.clone(),
                                            probe_flag.clone(),
                                        )
                                        .await
                                } else {
                                    h1_stream
                                        .run_upload_stream(
                                            bytes_counter.clone(),
                                            stop_flag.clone(),
                                            probe_flag.clone(),
                                        )
                                        .await
                                };
                                if let Ok(Some(t)) = res {
                                    let mut guard = telem_target.lock().await;
                                    if guard.is_none() {
                                        *guard = Some(t);
                                    }
                                }
                            } else {
                                sleep(Duration::from_millis(50)).await;
                            }
                        }
                    });
                    stream_handles.push(handle);
                }
            }
        }
        ClientHandle::H3(h3) => {
            let mut conn_pool = vec![h3.send_request.clone()];
            if config.connections > 1 {
                for _ in 1..config.connections {
                    if let Ok(extra_h3) = H3Client::connect_with_iface(
                        config.host,
                        config.candidates,
                        config.specified_iface,
                    )
                    .await
                    {
                        conn_pool.push(extra_h3.send_request);
                    }
                }
            }

            for direction_down in [true, false] {
                if direction_down && !spawn_download {
                    continue;
                }
                if !direction_down && !spawn_upload {
                    continue;
                }
                for i in 0..config.streams {
                    let send_req = conn_pool[i % conn_pool.len()].clone();
                    let host_clone = config.host.to_string();
                    let candidates_clone = config.candidates.clone();
                    let iface_clone = config.specified_iface.map(|s| s.to_string());
                    let bytes_counter = if direction_down {
                        down_bytes.clone()
                    } else {
                        up_bytes.clone()
                    };
                    let stop_flag = stop_signal.clone();
                    let probe_flag = config.probe_pending.clone();
                    let telem_target = captured_telemetry.clone();

                    let handle = tokio::spawn(async move {
                        let mut current_send_req = send_req;
                        while !stop_flag.load(Ordering::Relaxed) {
                            let res = if direction_down {
                                H3Client::run_download_stream(
                                    current_send_req.clone(),
                                    host_clone.clone(),
                                    5_000_000,
                                    bytes_counter.clone(),
                                    stop_flag.clone(),
                                    probe_flag.clone(),
                                )
                                .await
                            } else {
                                H3Client::run_upload_stream(
                                    current_send_req.clone(),
                                    host_clone.clone(),
                                    bytes_counter.clone(),
                                    stop_flag.clone(),
                                    probe_flag.clone(),
                                )
                                .await
                            };
                            if let Ok(Some(t)) = res {
                                let mut guard = telem_target.lock().await;
                                if guard.is_none() {
                                    *guard = Some(t);
                                }
                            }

                            if !stop_flag.load(Ordering::Relaxed) {
                                if let Ok(new_h3) = H3Client::connect_with_iface(
                                    &host_clone,
                                    &candidates_clone,
                                    iface_clone.as_deref(),
                                )
                                .await
                                {
                                    current_send_req = new_h3.send_request;
                                } else {
                                    sleep(Duration::from_millis(50)).await;
                                }
                            }
                        }
                    });
                    stream_handles.push(handle);
                }
            }
        }
    }

    // In-band latency probe loop (consistent reconnect behavior across H1, H2, and H3)
    let probe_stop = stop_signal.clone();
    let probe_samples_target = loaded_samples.clone();
    let probe_flag = config.probe_pending.clone();
    let attempted_probes = Arc::new(AtomicU64::new(0));
    let attempted_counter = attempted_probes.clone();

    let mut probe_handle = match client {
        ClientHandle::H2(h2) => {
            let mut probe_client = h2.clone();
            let host_probe = config.host.to_string();
            let candidates_probe = config.candidates.clone();
            let iface_probe = config.specified_iface.map(|s| s.to_string());
            let plain_http = config.plain_http;

            tokio::spawn(async move {
                while !probe_stop.load(Ordering::Relaxed) {
                    sleep(Duration::from_millis(150)).await;
                    if probe_stop.load(Ordering::Relaxed) {
                        break;
                    }
                    attempted_counter.fetch_add(1, Ordering::Relaxed);
                    match probe_client.dispatch_probe(&probe_flag).await {
                        Ok((rtt, _)) => {
                            let mut guard = probe_samples_target.lock().await;
                            guard.push(rtt);
                        }
                        Err(_) => {
                            if let Ok(conn) = connect_happy_eyeballs_ext(
                                &host_probe,
                                &candidates_probe,
                                iface_probe.as_deref(),
                                plain_http,
                            )
                            .await
                                && let Ok(new_h2) =
                                    H2Client::new(conn.stream, host_probe.clone()).await
                            {
                                probe_client = new_h2;
                            }
                        }
                    }
                }
            })
        }
        ClientHandle::Http1(_) => {
            let host_probe = config.host.to_string();
            let candidates_probe = config.candidates.clone();
            let iface_probe = config.specified_iface.map(|s| s.to_string());
            let plain_http = config.plain_http;

            tokio::spawn(async move {
                let mut h1_probe_opt: Option<Http1Client> = None;
                while !probe_stop.load(Ordering::Relaxed) {
                    sleep(Duration::from_millis(150)).await;
                    if probe_stop.load(Ordering::Relaxed) {
                        break;
                    }
                    if h1_probe_opt.is_none() {
                        if let Ok(conn) = connect_happy_eyeballs_ext(
                            &host_probe,
                            &candidates_probe,
                            iface_probe.as_deref(),
                            plain_http,
                        )
                        .await
                        {
                            h1_probe_opt = Some(Http1Client::new(conn.stream, host_probe.clone()));
                        } else {
                            attempted_counter.fetch_add(1, Ordering::Relaxed);
                            continue;
                        }
                    }

                    if let Some(mut h1) = h1_probe_opt.take() {
                        attempted_counter.fetch_add(1, Ordering::Relaxed);
                        match h1.dispatch_probe(&probe_flag).await {
                            Ok((rtt, _)) => {
                                let mut guard = probe_samples_target.lock().await;
                                guard.push(rtt);
                                h1_probe_opt = Some(h1);
                            }
                            Err(_) => {
                                if let Ok(new_conn) = connect_happy_eyeballs_ext(
                                    &host_probe,
                                    &candidates_probe,
                                    iface_probe.as_deref(),
                                    plain_http,
                                )
                                .await
                                {
                                    h1_probe_opt =
                                        Some(Http1Client::new(new_conn.stream, host_probe.clone()));
                                }
                            }
                        }
                    }
                }
            })
        }
        ClientHandle::H3(h3) => {
            let mut probe_client = h3.clone();
            let host_probe = config.host.to_string();
            let candidates_probe = config.candidates.clone();
            let iface_probe = config.specified_iface.map(|s| s.to_string());

            tokio::spawn(async move {
                while !probe_stop.load(Ordering::Relaxed) {
                    sleep(Duration::from_millis(150)).await;
                    if probe_stop.load(Ordering::Relaxed) {
                        break;
                    }
                    attempted_counter.fetch_add(1, Ordering::Relaxed);
                    match probe_client.dispatch_probe(&probe_flag).await {
                        Ok((rtt, _)) => {
                            let mut guard = probe_samples_target.lock().await;
                            guard.push(rtt);
                        }
                        Err(_) => {
                            if let Ok(new_h3) = H3Client::connect_with_iface(
                                &host_probe,
                                &candidates_probe,
                                iface_probe.as_deref(),
                            )
                            .await
                            {
                                probe_client = new_h3;
                            }
                        }
                    }
                }
            })
        }
    };

    // UI Tick & 500ms Sliding-Window Sampler Loop
    let layout = crate::ui::layout::TerminalLayout::current(config.low_bandwidth);
    let tick_interval = Duration::from_millis(1000 / layout.fps);
    let phase_start = Instant::now();
    let mut down_window: VecDeque<(Instant, u64)> = VecDeque::with_capacity(16);
    let mut up_window: VecDeque<(Instant, u64)> = VecDeque::with_capacity(16);
    down_window.push_back((phase_start, 0));
    up_window.push_back((phase_start, 0));

    let mut peak_down_mbps = 0.0f64;
    let mut peak_up_mbps = 0.0f64;
    let mut peak_combined_mbps = 0.0f64;
    let mut down_history: Vec<f64> = Vec::with_capacity(128);
    let mut up_history: Vec<f64> = Vec::with_capacity(128);

    while phase_start.elapsed() < config.duration {
        sleep(tick_interval).await;
        let now = Instant::now();
        let cur_down = down_bytes.load(Ordering::Relaxed);
        let cur_up = up_bytes.load(Ordering::Relaxed);

        down_window.push_back((now, cur_down));
        up_window.push_back((now, cur_up));
        let window_cutoff = now - Duration::from_millis(500);
        while down_window.len() > 2 && down_window.front().is_some_and(|(t, _)| *t < window_cutoff)
        {
            down_window.pop_front();
        }
        while up_window.len() > 2 && up_window.front().is_some_and(|(t, _)| *t < window_cutoff) {
            up_window.pop_front();
        }

        let down_mbps = sliding_window_mbps(&down_window);
        let up_mbps = sliding_window_mbps(&up_window);
        let combined_mbps = down_mbps + up_mbps;

        // Only update peak once >= 200ms has elapsed to suppress sub-RTT burst noise
        if phase_start.elapsed() >= Duration::from_millis(200) {
            if down_mbps > peak_down_mbps {
                peak_down_mbps = down_mbps;
            }
            if up_mbps > peak_up_mbps {
                peak_up_mbps = up_mbps;
            }
            if combined_mbps > peak_combined_mbps {
                peak_combined_mbps = combined_mbps;
            }
        }

        if spawn_download {
            down_history.push(down_mbps);
        }
        if spawn_upload {
            up_history.push(up_mbps);
        }

        let active_mbps = match config.mode {
            SaturationMode::Download => down_mbps,
            SaturationMode::Upload => up_mbps,
            SaturationMode::Bidirectional => combined_mbps,
        };
        let active_peak = match config.mode {
            SaturationMode::Download => peak_down_mbps,
            SaturationMode::Upload => peak_up_mbps,
            SaturationMode::Bidirectional => peak_combined_mbps,
        };

        ui_state.throughput_history.push(active_mbps);

        let latest_ping = {
            let guard = loaded_samples.lock().await;
            guard.last().copied()
        };

        // Sample live kernel TCP telemetry from an active socket (safe via SharedFd lock)
        let active_slot = {
            let g = active_fd_slot.lock().await;
            g.clone()
        };
        if let Some(slot) = active_slot
            && let Some(ktcp) = read_tcp_info_from_shared(&slot)
        {
            ui_state.edge_telemetry.kernel_tcp = Some(ktcp);
            let mut telem_guard = captured_telemetry.lock().await;
            let entry = telem_guard.get_or_insert_with(EdgeTelemetry::default);
            entry.kernel_tcp = Some(ktcp);
        }

        ui_state.current_mbps = active_mbps;
        ui_state.peak_mbps = active_peak;
        if spawn_download {
            ui_state.down_mbps = down_mbps;
        }
        if spawn_upload {
            ui_state.up_mbps = up_mbps;
        }
        ui_state.total_bytes = cur_down + cur_up;
        ui_state.elapsed_secs = phase_start.elapsed().as_secs_f64();
        ui_state.live_loaded_ping_ms = latest_ping;
        ui_state.frame_tick = ui_state.frame_tick.wrapping_add(1);

        if !config.suppress_ui {
            renderer.render_frame(ui_state);
        }
    }

    // Snapshot active transfer duration BEFORE halting/draining workers so teardown timeouts never skew Mbps!
    let active_secs = phase_start.elapsed().as_secs_f64();

    // Stop all workers concurrently under a single bounded 600ms teardown budget
    stop_signal.store(true, Ordering::Release);
    let teardown_deadline = tokio::time::Instant::now() + Duration::from_millis(600);
    if tokio::time::timeout_at(teardown_deadline, &mut probe_handle)
        .await
        .is_err()
    {
        probe_handle.abort();
    }
    for mut h in stream_handles {
        let timed_out = tokio::time::Instant::now() >= teardown_deadline
            || tokio::time::timeout_at(teardown_deadline, &mut h)
                .await
                .is_err();
        if timed_out {
            h.abort();
        }
    }
    config.probe_pending.store(false, Ordering::Release);

    let total_down = down_bytes.load(Ordering::Relaxed);
    let total_up = up_bytes.load(Ordering::Relaxed);

    let avg_down_bps = if active_secs > 0.0 {
        (total_down as f64 * 8.0) / active_secs
    } else {
        0.0
    };
    let avg_up_bps = if active_secs > 0.0 {
        (total_up as f64 * 8.0) / active_secs
    } else {
        0.0
    };
    let avg_down_mbps = avg_down_bps / 1_000_000.0;
    let avg_up_mbps = avg_up_bps / 1_000_000.0;

    // Guarantee peak_mbps is never lower than final steady-state average (e.g. if all uploads ACKed near end)
    if peak_down_mbps < avg_down_mbps {
        peak_down_mbps = avg_down_mbps;
    }
    if peak_up_mbps < avg_up_mbps {
        peak_up_mbps = avg_up_mbps;
    }

    let final_samples = {
        let guard = loaded_samples.lock().await;
        guard.clone()
    };
    let total_attempted =
        (attempted_probes.load(Ordering::Relaxed) as usize).max(final_samples.len());
    let latency = LatencyStats::calculate(final_samples, total_attempted);

    let telemetry = {
        let guard = captured_telemetry.lock().await;
        guard.clone()
    };

    let d_stats = ThroughputStats {
        bps: avg_down_bps,
        mbps: avg_down_mbps,
        peak_mbps: peak_down_mbps,
        total_bytes: total_down,
        duration_secs: if spawn_download { active_secs } else { 0.0 },
        history: down_history,
    };

    let u_stats = ThroughputStats {
        bps: avg_up_bps,
        mbps: avg_up_mbps,
        peak_mbps: peak_up_mbps,
        total_bytes: total_up,
        duration_secs: if spawn_upload { active_secs } else { 0.0 },
        history: up_history,
    };

    SaturationResult {
        down_stats: d_stats,
        up_stats: u_stats,
        latency,
        telemetry,
    }
}

fn sliding_window_mbps(window: &VecDeque<(Instant, u64)>) -> f64 {
    if let (Some((t0, b0)), Some((t1, b1))) = (window.front(), window.back()) {
        let dt = t1.saturating_duration_since(*t0).as_secs_f64();
        if dt > 0.0 {
            let db = b1.saturating_sub(*b0);
            return (db as f64 * 8.0) / (dt * 1_000_000.0);
        }
    }
    0.0
}
