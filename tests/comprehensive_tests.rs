use clap::Parser;
use http::{HeaderMap, HeaderValue};
use kiwi::cli::Cli;
use kiwi::metrics::{
    BenchmarkReport, BufferbloatGrade, EdgeTelemetry, IspAuditReport, KernelTcpInfo, LatencyStats,
    PlatformInfo, ResourceProfile, ThroughputStats,
};
use kiwi::platform::{is_virtual_interface, is_wireless_interface};
use kiwi::protocol::telemetry::parse_edge_telemetry;
use kiwi::ui::bento::render_bento_box;
use kiwi::ui::braille::{calculate_gauge_scale, render_braille_canvas, render_tachometer};

#[test]
fn test_cli_flags_and_modes() {
    let cli = Cli::parse_from(["kiwi", "--fast", "--plain", "-4"]);
    assert!(cli.fast);
    assert!(cli.plain);
    assert!(cli.ipv4_only);
    assert!(!cli.ipv6_only);
    assert_eq!(cli.phase_duration_secs(), 2.0);
    assert_eq!(cli.idle_probe_count(), 5);
    assert!(cli.is_plain_effective());

    let cli_deep = Cli::parse_from(["kiwi", "--deep", "--json", "-6", "--streams", "8"]);
    assert!(cli_deep.deep);
    assert!(cli_deep.json);
    assert!(cli_deep.ipv6_only);
    assert_eq!(cli_deep.streams, 8);
    assert_eq!(cli_deep.phase_duration_secs(), 10.0);
    assert_eq!(cli_deep.idle_probe_count(), 30);
    assert!(cli_deep.is_json_effective());
}

#[test]
fn test_latency_statistics_calculations() {
    // 1. Empty samples
    let empty = LatencyStats::calculate(vec![], 10);
    assert_eq!(empty.packet_loss_pct, 100.0);
    assert_eq!(empty.min_ms, 0.0);
    assert_eq!(empty.median_ms, 0.0);

    // 2. Single sample
    let single = LatencyStats::calculate(vec![25.0], 1);
    assert_eq!(single.packet_loss_pct, 0.0);
    assert_eq!(single.min_ms, 25.0);
    assert_eq!(single.median_ms, 25.0);
    assert_eq!(single.p90_ms, 25.0);
    assert_eq!(single.jitter_ms, 0.0);

    // 3. Multiple samples (odd count: 5 samples)
    let odd_samples = vec![10.0, 30.0, 20.0, 50.0, 40.0];
    let odd = LatencyStats::calculate(odd_samples, 5);
    assert_eq!(odd.min_ms, 10.0);
    assert_eq!(odd.median_ms, 30.0);
    assert_eq!(odd.p90_ms, 50.0);
    assert_eq!(odd.packet_loss_pct, 0.0);
    // Jitter calculation: |30-10| + |20-30| + |50-20| + |40-50| = 20 + 10 + 30 + 10 = 70 / 4 = 17.5
    assert!((odd.jitter_ms - 17.5).abs() < 1e-4);

    // 4. Partial packet loss: 7 samples out of 10 probes
    let partial = LatencyStats::calculate(vec![20.0, 22.0, 21.0, 23.0, 20.0, 22.0, 21.0], 10);
    assert_eq!(partial.packet_loss_pct, 30.0);
}

#[test]
fn test_bufferbloat_grading_matrix() {
    // Grade A+: RPM >= 1200, delta <= 15ms
    let grade_a_plus = BufferbloatGrade::compute(20.0, 25.0, Some(27.0));
    // Working RTT = (25 + 27)/2 = 26ms -> RPM = 60000/26 = 2308, delta = 6ms
    assert_eq!(grade_a_plus.grade, "A+");
    assert_eq!(grade_a_plus.rating_label, "ULTRA RESPONSIVE");
    assert!(grade_a_plus.rpm >= 1200);

    // Grade A: RPM 800 - 1199, delta <= 35ms
    let grade_a = BufferbloatGrade::compute(25.0, 55.0, Some(55.0));
    // Working RTT = 55ms -> RPM = 60000/55 = 1091, delta = 30ms
    assert_eq!(grade_a.grade, "A");
    assert_eq!(grade_a.rating_label, "EXCELLENT");

    // Grade B: RPM 400 - 799, delta <= 80ms
    let grade_b = BufferbloatGrade::compute(30.0, 95.0, Some(105.0));
    // Working RTT = 100ms -> RPM = 600, delta = 70ms
    assert_eq!(grade_b.grade, "B");
    assert_eq!(grade_b.rating_label, "ACCEPTABLE");

    // Grade C: RPM 150 - 399, delta <= 200ms
    let grade_c = BufferbloatGrade::compute(30.0, 200.0, Some(220.0));
    // Working RTT = 210ms -> RPM = 286, delta = 180ms
    assert_eq!(grade_c.grade, "C");
    assert_eq!(grade_c.rating_label, "NOTICEABLE BUFFERBLOAT");

    // Grade F: RPM < 150 or delta > 200ms
    let grade_f = BufferbloatGrade::compute(30.0, 500.0, Some(550.0));
    assert_eq!(grade_f.grade, "F");
    assert_eq!(grade_f.rating_label, "SEVERE BUFFERBLOAT");

    // Edge case: Loaded latency lower than idle (jitter artifact) -> delta clamped to 0.0
    let jitter_artifact = BufferbloatGrade::compute(40.0, 35.0, Some(35.0));
    assert_eq!(jitter_artifact.delta_ms, 0.0);
}

#[test]
fn test_edge_telemetry_parser() {
    let mut headers = HeaderMap::new();
    headers.insert("colo", HeaderValue::from_static("BOM"));
    headers.insert("asn", HeaderValue::from_static("55836"));
    headers.insert("city", HeaderValue::from_static("Bhopal"));
    headers.insert("country", HeaderValue::from_static("IN"));
    headers.insert(
        "cf-meta-ip",
        HeaderValue::from_static("2409:40c4:19:8727::1"),
    );
    headers.insert(
        "server-timing",
        HeaderValue::from_static(
            r#"cfL4;desc="?proto=TCP&rtt=42899&min_rtt=39859&rtt_var=16481&sent=5&recv=7&lost=0&retrans=2&sent_bytes=2858&recv_bytes=720&delivery_rate=73129&cwnd=53&unsent_bytes=0""#,
        ),
    );

    let telem = parse_edge_telemetry(&headers);
    assert_eq!(telem.colo, "BOM");
    assert_eq!(telem.asn, Some(55836));
    assert_eq!(telem.city, "Bhopal");
    assert_eq!(telem.country, "IN");
    assert_eq!(telem.client_ip, "2409:40c4:19:8727::1");
    assert_eq!(telem.cf_l4_proto.as_deref(), Some("TCP"));
    assert_eq!(telem.cf_l4_rtt_us, Some(42899));
    assert_eq!(telem.cf_l4_min_rtt_us, Some(39859));
    assert_eq!(telem.cf_l4_cwnd, Some(53));
    assert_eq!(telem.cf_l4_retrans, Some(2));
    assert_eq!(telem.cf_l4_delivery_rate, Some(73129));
}

#[test]
fn test_braille_canvas_and_tachometer() {
    // Braille canvas with empty history
    let (top_empty, bot_empty) = render_braille_canvas(&[], 20);
    assert_eq!(top_empty.chars().count(), 20);
    assert_eq!(bot_empty.chars().count(), 20);
    assert!(top_empty.chars().all(|c| c == ' '));

    // Braille canvas with varying throughput waveform
    let history = vec![
        10.0, 50.0, 100.0, 300.0, 550.0, 400.0, 200.0, 100.0, 50.0, 10.0,
    ];
    let (top_wave, bot_wave) = render_braille_canvas(&history, 15);
    assert_eq!(top_wave.chars().count(), 15);
    assert_eq!(bot_wave.chars().count(), 15);
    // Must contain braille pattern symbols
    assert!(
        bot_wave
            .chars()
            .any(|c| (c as u32) >= 0x2800 && (c as u32) <= 0x28FF)
    );

    // Tachometer gauge
    let tacho_0 = render_tachometer(0.0, 100.0, 10);
    assert_eq!(tacho_0, "[░░░░░░░░░░]");
    let tacho_50 = render_tachometer(50.0, 100.0, 10);
    assert_eq!(tacho_50, "[█████░░░░░]");
    let tacho_100 = render_tachometer(100.0, 100.0, 10);
    assert_eq!(tacho_100, "[██████████]");
    let tacho_over = render_tachometer(150.0, 100.0, 10);
    assert_eq!(tacho_over, "[██████████]");

    // Gauge auto-scaling
    assert_eq!(calculate_gauge_scale(30.0), 50.0);
    assert_eq!(calculate_gauge_scale(85.0), 100.0);
    assert_eq!(calculate_gauge_scale(220.0), 250.0);
    assert_eq!(calculate_gauge_scale(420.0), 500.0);
    assert_eq!(calculate_gauge_scale(900.0), 1000.0);
    assert_eq!(calculate_gauge_scale(2200.0), 2500.0);
    assert_eq!(calculate_gauge_scale(4500.0), 5000.0);
    assert_eq!(calculate_gauge_scale(8500.0), 10000.0);
}

#[test]
fn test_platform_interface_classification() {
    assert!(is_virtual_interface("vethb01b3e2"));
    assert!(is_virtual_interface("docker0"));
    assert!(is_virtual_interface("br-0a2abbe5a7a3"));
    assert!(is_virtual_interface("tun0"));
    assert!(is_virtual_interface("wg0"));
    assert!(is_virtual_interface("tailscale0"));
    assert!(!is_virtual_interface("eth0"));
    assert!(!is_virtual_interface("en0"));
    assert!(!is_virtual_interface("wlp0s20f3"));

    assert!(is_wireless_interface("wlp0s20f3"));
    assert!(is_wireless_interface("wlan0"));
    assert!(is_wireless_interface("Wi-Fi"));
    assert!(is_wireless_interface("Wireless Network Connection"));
    assert!(!is_wireless_interface("lo"));
    assert!(!is_wireless_interface("eth0"));
}

#[test]
fn test_bento_box_receipt_rendering() {
    let report = BenchmarkReport {
        version: "1.0.0".to_string(),
        timestamp: "Unix(1793094558)".to_string(),
        target_host: "speed.cloudflare.com".to_string(),
        protocol: "Dual-Stack IPv6 · h2 over TLS 1.3".to_string(),
        is_bidirectional: false,
        edge: EdgeTelemetry {
            colo: "BOM".to_string(),
            asn: Some(55836),
            city: "Bhopal".to_string(),
            country: "IN".to_string(),
            client_ip: "2409:40c4:19:8727::1".to_string(),
            cf_l4_proto: Some("TCP".to_string()),
            cf_l4_rtt_us: Some(42899),
            cf_l4_min_rtt_us: Some(39859),
            cf_l4_cwnd: Some(53),
            cf_l4_retrans: Some(0),
            cf_l4_delivery_rate: Some(73129),
            kernel_tcp: None,
        },
        idle_latency: LatencyStats {
            min_ms: 28.4,
            median_ms: 28.4,
            p90_ms: 29.5,
            jitter_ms: 0.9,
            samples: vec![28.4, 29.5],
            packet_loss_pct: 0.0,
        },
        download: ThroughputStats {
            bps: 526_400_000.0,
            mbps: 526.4,
            peak_mbps: 541.2,
            total_bytes: 384_000_000,
            duration_secs: 5.0,
            history: vec![500.0, 526.4],
        },
        loaded_down_latency: LatencyStats {
            min_ms: 32.0,
            median_ms: 34.8,
            p90_ms: 34.8,
            jitter_ms: 1.2,
            samples: vec![34.8],
            packet_loss_pct: 0.0,
        },
        upload: ThroughputStats {
            bps: 139_800_000.0,
            mbps: 139.8,
            peak_mbps: 145.0,
            total_bytes: 100_000_000,
            duration_secs: 5.0,
            history: vec![130.0, 139.8],
        },
        loaded_up_latency: LatencyStats {
            min_ms: 35.0,
            median_ms: 37.6,
            p90_ms: 37.6,
            jitter_ms: 1.5,
            samples: vec![37.6],
            packet_loss_pct: 0.0,
        },
        responsiveness: BufferbloatGrade {
            grade: "A+".to_string(),
            rpm: 1657,
            working_rtt_ms: 36.2,
            delta_ms: 7.8,
            rating_label: "ULTRA RESPONSIVE".to_string(),
        },
        platform: PlatformInfo {
            interface_name: "wlp0s20f3".to_string(),
            link_speed_mbps: Some(866),
            link_type: "Wi-Fi 6".to_string(),
            is_virtual: false,
            bottleneck_warning: None,
        },
        resources: ResourceProfile {
            cold_start_ms: 3.2,
            peak_rss_mb: 3.6,
            duration_secs: 6.4,
        },
        isp_audit: None,
    };

    let bento = render_bento_box(&report, 86);
    assert!(bento.contains("KIWI BENCHMARK RECEIPT"));
    assert!(bento.contains("DOWNLOAD BANDWIDTH"));
    assert!(bento.contains("526.4 Mbps"));
    assert!(bento.contains("UPLOAD BANDWIDTH"));
    assert!(bento.contains("139.8 Mbps"));
    assert!(bento.contains("GRADE A+"));
    assert!(bento.contains("1657 RPM"));
    assert!(bento.contains("BOM"));
    assert!(bento.contains("wlp0s20f3"));

    // Narrow terminal responsive bento rendering (60 cols)
    let bento_narrow = render_bento_box(&report, 60);
    assert!(bento_narrow.contains("KIWI BENCHMARK RECEIPT"));
    assert!(bento_narrow.contains("DOWNLOAD BANDWIDTH"));
    assert!(bento_narrow.contains("526.4 Mbps"));
    assert!(bento_narrow.contains("UPLOAD BANDWIDTH"));
    assert!(bento_narrow.contains("GRADE A+"));

    // Verify no line exceeds the target width
    for line in bento_narrow.lines() {
        if !line.is_empty() {
            assert!(
                kiwi::ui::art::visible_width(line) <= 60,
                "Line '{}' width {} exceeded 60",
                line,
                kiwi::ui::art::visible_width(line)
            );
        }
    }
}

#[test]
fn test_probe_pending_guard_raii() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let flag = AtomicBool::new(false);
    assert!(!flag.load(Ordering::Relaxed));

    {
        let _guard = kiwi::protocol::ProbePendingGuard::activate(&flag);
        assert!(flag.load(Ordering::Relaxed));
    }

    // Must be automatically restored on drop
    assert!(!flag.load(Ordering::Relaxed));
}

#[cfg(target_os = "linux")]
#[test]
fn test_linux_bottleneck_evaluation() {
    use kiwi::platform::{WirelessStats, evaluate_bottlenecks};

    // 1. Half-duplex physical link
    let half_dup = evaluate_bottlenecks(
        false,
        false,
        Some(1000),
        Some("half"),
        Some("up"),
        Some(1),
        None,
    );
    assert!(half_dup.is_some());
    assert!(half_dup.unwrap().contains("Half-duplex"));

    // 2. Degraded 100 Mbps Ethernet port
    let degraded_100 = evaluate_bottlenecks(
        false,
        false,
        Some(100),
        Some("full"),
        Some("up"),
        Some(1),
        None,
    );
    assert!(degraded_100.is_some());
    assert!(degraded_100.unwrap().contains("100 Mbps link detected"));

    // 3. Severe 10 Mbps Ethernet port
    let severe_10 = evaluate_bottlenecks(
        false,
        false,
        Some(10),
        Some("full"),
        Some("up"),
        Some(1),
        None,
    );
    assert!(severe_10.is_some());
    assert!(severe_10.unwrap().contains("Severe 10 Mbps bottleneck"));

    // 4. Physical carrier lost
    let carrier_lost = evaluate_bottlenecks(
        false,
        false,
        Some(1000),
        Some("full"),
        Some("down"),
        Some(0),
        None,
    );
    assert!(carrier_lost.is_some());
    assert!(carrier_lost.unwrap().contains("carrier signal lost"));

    // 5. Weak Wi-Fi signal (-82 dBm)
    let weak_wifi = evaluate_bottlenecks(
        false,
        true,
        None,
        None,
        Some("up"),
        Some(1),
        Some(WirelessStats {
            link_quality: Some(25),
            signal_level_dbm: Some(-82),
        }),
    );
    assert!(weak_wifi.is_some());
    assert!(weak_wifi.unwrap().contains("Weak Wi-Fi signal (-82 dBm)"));

    // 6. Healthy link (Gigabit Ethernet)
    let healthy_eth = evaluate_bottlenecks(
        false,
        false,
        Some(1000),
        Some("full"),
        Some("up"),
        Some(1),
        None,
    );
    assert!(healthy_eth.is_none());

    // 7. Healthy Wi-Fi (-42 dBm, link quality 68/70)
    let healthy_wifi = evaluate_bottlenecks(
        false,
        true,
        None,
        None,
        Some("up"),
        Some(1),
        Some(WirelessStats {
            link_quality: Some(68),
            signal_level_dbm: Some(-42),
        }),
    );
    assert!(healthy_wifi.is_none());
}

#[test]
fn test_extended_virtual_interface_prefixes() {
    assert!(is_virtual_interface("tap0"));
    assert!(is_virtual_interface("cni0"));
    assert!(is_virtual_interface("flannel.1"));
    assert!(is_virtual_interface("kube-bridge"));
    assert!(is_virtual_interface("podman0"));
    assert!(is_virtual_interface("utun3"));
    assert!(is_virtual_interface("vEthernet (WSL)"));
}

#[test]
fn test_loaded_packet_loss_calculation() {
    // 8 samples collected out of 10 attempted probes -> 20.0% packet loss
    let samples = vec![30.0, 32.0, 31.0, 33.0, 34.0, 32.0, 31.0, 35.0];
    let stats = LatencyStats::calculate(samples, 10);
    assert_eq!(stats.samples.len(), 8);
    assert!((stats.packet_loss_pct - 20.0).abs() < 1e-4);
}

#[test]
fn test_latency_stats_underflow_and_zero_probes_edge_cases() {
    // 1. total_probes < samples.len() (must not overflow/panic)
    let samples = vec![20.0, 22.0, 21.0];
    let stats = LatencyStats::calculate(samples, 2);
    assert_eq!(stats.packet_loss_pct, 0.0);
    assert_eq!(stats.samples.len(), 3);

    // 2. total_probes == 0 with empty samples (must report 0.0% loss without division by zero/overflow)
    let empty_zero = LatencyStats::calculate(vec![], 0);
    assert_eq!(empty_zero.packet_loss_pct, 0.0);
    assert_eq!(empty_zero.min_ms, 0.0);
}

#[cfg(target_os = "linux")]
#[test]
fn test_linux_bottleneck_carrier_down_override() {
    use kiwi::platform::evaluate_bottlenecks;

    // Carrier signal present (1), but administrative state is explicitly 'down'
    let warning = evaluate_bottlenecks(
        false,
        false,
        Some(1000),
        Some("full"),
        Some("down"),
        Some(1),
        None,
    );
    assert!(warning.is_some());
    assert!(warning.unwrap().contains("operational state is 'down'"));
}

#[cfg(target_os = "linux")]
#[test]
fn test_linux_default_route_ipv4_tie_break() {
    use kiwi::platform::parse_default_route_ipv4;

    // 1. Dual-homed system with identical metric (100):
    // docker0 (virtual bridge) listed first, eth0 (physical Gigabit) listed second.
    // parse_default_route_ipv4 must select physical eth0 over virtual docker0!
    let mock_routes_virtual_tie = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n\
docker0\t00000000\t010011AC\t0003\t0\t0\t100\t00000000\t0\t0\t0\n\
eth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n";
    assert_eq!(
        parse_default_route_ipv4(mock_routes_virtual_tie),
        Some("eth0".to_string())
    );

    // 2. Dual-homed system with identical metric (100):
    // wlan0 (Wi-Fi) listed first, eth0 (Ethernet) listed second.
    // Wired physical Ethernet must be prioritized over Wi-Fi when metrics tie!
    let mock_routes_wifi_tie = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n\
wlan0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n\
eth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n";
    assert_eq!(
        parse_default_route_ipv4(mock_routes_wifi_tie),
        Some("eth0".to_string())
    );

    // 3. Metric priority beats interface type:
    // wlan0 metric 50, eth0 metric 100 -> lower metric wlan0 wins!
    let mock_routes_metric_priority = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n\
eth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n\
wlan0\t00000000\t0101A8C0\t0003\t0\t0\t50\t00000000\t0\t0\t0\n";
    assert_eq!(
        parse_default_route_ipv4(mock_routes_metric_priority),
        Some("wlan0".to_string())
    );

    // 4. Inactive route (Flags = 0002 without RTF_UP 0x0001) must be ignored
    let mock_routes_down = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n\
eth0\t00000000\t0101A8C0\t0000\t0\t0\t10\t00000000\t0\t0\t0\n\
eth1\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n";
    assert_eq!(
        parse_default_route_ipv4(mock_routes_down),
        Some("eth1".to_string())
    );
}

#[cfg(target_os = "linux")]
#[test]
fn test_linux_default_route_ipv6_tie_break_and_flags() {
    use kiwi::platform::parse_default_route_ipv6;

    // 1. Dual-homed IPv6 default routes with identical metric:
    // docker0 listed first, eth0 listed second -> eth0 wins!
    let mock_ipv6 = "\
00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000400 00000001 00000000 08000003 docker0\n\
00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000002 00000400 00000001 00000000 08000003 eth0\n";
    assert_eq!(
        parse_default_route_ipv6(mock_ipv6),
        Some("eth0".to_string())
    );

    // 2. Route with RTF_REJECT (0x0200) must be skipped even with metric 0
    let mock_ipv6_reject = "\
00000000000000000000000000000000 00 00000000000000000000000000000000 00 00000000000000000000000000000000 00000000 00000001 00000000 00200200 eth0\n\
00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000002 00000400 00000001 00000000 08000003 eth1\n";
    assert_eq!(
        parse_default_route_ipv6(mock_ipv6_reject),
        Some("eth1".to_string())
    );
}

#[test]
fn test_cli_ipv4_and_ipv6_mutual_exclusivity() {
    // Both -4 and -6 passed concurrently must fail argument parsing
    let res = Cli::try_parse_from(["kiwi", "-4", "-6"]);
    assert!(
        res.is_err(),
        "Cli parsing should fail when both -4 and -6 are supplied"
    );
}

#[test]
fn test_bufferbloat_extreme_edge_cases() {
    // 1. Zero/sub-millisecond working RTT: RPM must be clamped cleanly without u32 overflow
    let near_zero = BufferbloatGrade::compute(0.0, 0.0001, Some(0.0001));
    assert_eq!(near_zero.rpm, 999_999);
    assert_eq!(near_zero.grade, "A+");

    // 2. NaN values in idle or working latency must default cleanly without panics
    let nan_case = BufferbloatGrade::compute(f64::NAN, f64::NAN, Some(f64::NAN));
    assert_eq!(nan_case.rpm, 0);
    assert_eq!(nan_case.delta_ms, 0.0);
    assert_eq!(nan_case.grade, "F");

    // 3. Negative working RTT (impossible clock skew) sanitized
    let neg_case = BufferbloatGrade::compute(10.0, -5.0, Some(-10.0));
    assert_eq!(neg_case.rpm, 0);
    assert_eq!(neg_case.delta_ms, 0.0);

    // 4. Extremely high loaded latency (100 seconds = 0.6 RPM -> rounds to 1 RPM)
    let slow = BufferbloatGrade::compute(20.0, 100_000.0, Some(100_000.0));
    assert!(slow.rpm <= 1);
    assert_eq!(slow.grade, "F");
    assert_eq!(slow.rating_label, "SEVERE BUFFERBLOAT");
}

#[test]
fn test_latency_stats_nan_and_negative_filtering() {
    // 1. Vector containing NaN and negative values must be filtered out
    let dirty_samples = vec![20.0, f64::NAN, -5.0, 25.0, f64::INFINITY, 30.0];
    let stats = LatencyStats::calculate(dirty_samples, 6);
    assert_eq!(stats.samples.len(), 3);
    assert_eq!(stats.min_ms, 20.0);
    assert_eq!(stats.median_ms, 25.0);
    assert_eq!(stats.p90_ms, 30.0);
    // 3 valid samples out of 6 total probes -> 50% packet loss
    assert_eq!(stats.packet_loss_pct, 50.0);

    // 2. All NaN samples -> 100% packet loss
    let all_nan = vec![f64::NAN, f64::NAN];
    let nan_stats = LatencyStats::calculate(all_nan, 2);
    assert_eq!(nan_stats.packet_loss_pct, 100.0);
    assert_eq!(nan_stats.samples.len(), 0);

    // 3. Exactly identical samples -> jitter must be exactly 0.0
    let identical = vec![15.5, 15.5, 15.5, 15.5];
    let id_stats = LatencyStats::calculate(identical, 4);
    assert_eq!(id_stats.jitter_ms, 0.0);
}

#[test]
fn test_gauge_scale_extreme_values() {
    // 1. Zero peak Mbps
    assert_eq!(calculate_gauge_scale(0.0), 50.0);

    // 2. NaN and negative numbers default to safe minimum scale
    assert_eq!(calculate_gauge_scale(f64::NAN), 50.0);
    assert_eq!(calculate_gauge_scale(-100.0), 50.0);

    // 3. 10 Gbps (10,000 Mbps) -> 11,000 Mbps
    assert_eq!(calculate_gauge_scale(10_000.0), 11_000.0);

    // 4. 100 Gbps (100,000 Mbps) -> 101,000 Mbps
    assert_eq!(calculate_gauge_scale(100_000.0), 101_000.0);
}

#[test]
fn test_bento_box_responsive_narrow_and_ultrawide() {
    let report = BenchmarkReport {
        version: "1.0.0".to_string(),
        timestamp: "Unix(1793094558)".to_string(),
        target_host: "speed.cloudflare.com".to_string(),
        protocol: "Dual-Stack IPv6 · h2 over TLS 1.3".to_string(),
        is_bidirectional: false,
        edge: EdgeTelemetry {
            colo: "BOM".to_string(),
            asn: Some(55836),
            city: "Bhopal".to_string(),
            country: "IN".to_string(),
            client_ip: "2409:40c4:19:8727::1".to_string(),
            cf_l4_proto: Some("TCP".to_string()),
            cf_l4_rtt_us: Some(42899),
            cf_l4_min_rtt_us: Some(39859),
            cf_l4_cwnd: Some(53),
            cf_l4_retrans: Some(0),
            cf_l4_delivery_rate: Some(73129),
            kernel_tcp: None,
        },
        idle_latency: LatencyStats {
            min_ms: 28.4,
            median_ms: 28.4,
            p90_ms: 29.5,
            jitter_ms: 0.9,
            samples: vec![28.4, 29.5],
            packet_loss_pct: 0.0,
        },
        download: ThroughputStats {
            bps: 526_400_000.0,
            mbps: 526.4,
            peak_mbps: 541.2,
            total_bytes: 384_000_000,
            duration_secs: 5.0,
            history: vec![500.0, 526.4],
        },
        loaded_down_latency: LatencyStats {
            min_ms: 32.0,
            median_ms: 34.8,
            p90_ms: 34.8,
            jitter_ms: 1.2,
            samples: vec![34.8],
            packet_loss_pct: 0.0,
        },
        upload: ThroughputStats {
            bps: 139_800_000.0,
            mbps: 139.8,
            peak_mbps: 145.0,
            total_bytes: 100_000_000,
            duration_secs: 5.0,
            history: vec![130.0, 139.8],
        },
        loaded_up_latency: LatencyStats {
            min_ms: 35.0,
            median_ms: 37.6,
            p90_ms: 37.6,
            jitter_ms: 1.5,
            samples: vec![37.6],
            packet_loss_pct: 0.0,
        },
        responsiveness: BufferbloatGrade {
            grade: "A+".to_string(),
            rpm: 1657,
            working_rtt_ms: 36.2,
            delta_ms: 7.8,
            rating_label: "ULTRA RESPONSIVE".to_string(),
        },
        platform: PlatformInfo {
            interface_name: "wlp0s20f3".to_string(),
            link_speed_mbps: Some(866),
            link_type: "Wi-Fi 6".to_string(),
            is_virtual: false,
            bottleneck_warning: None,
        },
        resources: ResourceProfile {
            cold_start_ms: 3.2,
            peak_rss_mb: 3.6,
            duration_secs: 6.4,
        },
        isp_audit: None,
    };

    // Test extreme narrow viewport: 40 columns (mobile Termux split pane)
    let bento_40 = render_bento_box(&report, 40);
    for line in bento_40.lines() {
        if !line.is_empty() {
            assert!(
                kiwi::ui::art::visible_width(line) <= 40,
                "Line '{}' exceeded 40 columns (width={})",
                line,
                kiwi::ui::art::visible_width(line)
            );
        }
    }

    // Test compact viewport: 55 columns
    let bento_55 = render_bento_box(&report, 55);
    for line in bento_55.lines() {
        if !line.is_empty() {
            assert!(
                kiwi::ui::art::visible_width(line) <= 55,
                "Line '{}' exceeded 55 columns (width={})",
                line,
                kiwi::ui::art::visible_width(line)
            );
        }
    }

    // Test ultrawide viewport: 240 columns
    let bento_240 = render_bento_box(&report, 240);
    assert!(bento_240.contains("KIWI BENCHMARK RECEIPT"));
    for line in bento_240.lines() {
        if !line.is_empty() {
            assert!(
                kiwi::ui::art::visible_width(line) <= 84,
                "Line exceeded max 84 columns on ultrawide (width={})",
                kiwi::ui::art::visible_width(line)
            );
        }
    }
}

#[test]
fn test_isp_speedtest_neutrality_audit_grading() {
    // 1. Honest routing: ratio >= 0.85
    let honest = IspAuditReport::compute(
        "speed.fastly.com",
        480.0,
        18.0,
        "speed.cloudflare.com",
        500.0,
        16.0,
    );
    assert!(!honest.is_throttled);
    assert_eq!(honest.verdict, "NEUTRAL · HONEST ROUTING");
    assert!(honest.neutrality_ratio >= 0.85);

    // 2. Mild shaping: ratio between 0.65 and 0.84
    let mild = IspAuditReport::compute(
        "speed.fastly.com",
        350.0,
        25.0,
        "speed.cloudflare.com",
        500.0,
        15.0,
    );
    assert!(!mild.is_throttled);
    assert_eq!(mild.verdict, "MILD PEERING SHAPING");
    assert!(mild.neutrality_ratio >= 0.65 && mild.neutrality_ratio < 0.85);

    // 3. Aggressive shaping / cheating: ratio < 0.65
    let cheated = IspAuditReport::compute(
        "speed.fastly.com",
        150.0,
        45.0,
        "speed.cloudflare.com",
        600.0,
        12.0,
    );
    assert!(cheated.is_throttled);
    assert_eq!(cheated.verdict, "AGGRESSIVE SHAPING / CHEATING");
    assert!(cheated.neutrality_ratio < 0.65);
    assert!(cheated.analysis.contains("Severe ISP QoS bias"));
}

#[test]
fn test_prometheus_metrics_exposition() {
    let report = BenchmarkReport {
        version: "1.0.0".to_string(),
        timestamp: "Unix(1793094558)".to_string(),
        target_host: "speed.cloudflare.com".to_string(),
        protocol: "IPv4 (104.16.1.1) · h2 over TLS 1.3".to_string(),
        is_bidirectional: false,
        edge: EdgeTelemetry {
            colo: "FRA".to_string(),
            asn: Some(13335),
            city: "Frankfurt".to_string(),
            country: "DE".to_string(),
            client_ip: "198.51.100.1".to_string(),
            cf_l4_proto: Some("TCP".to_string()),
            cf_l4_rtt_us: Some(15000),
            cf_l4_min_rtt_us: Some(14000),
            cf_l4_cwnd: Some(42),
            cf_l4_retrans: Some(1),
            cf_l4_delivery_rate: Some(120000),
            kernel_tcp: Some(KernelTcpInfo {
                rtt_us: 15200,
                min_rtt_us: 14100,
                snd_cwnd: 45,
                retrans: 1,
                total_retrans: 2,
                delivery_rate_bps: Some(950_000_000),
            }),
        },
        idle_latency: LatencyStats {
            min_ms: 14.0,
            median_ms: 15.0,
            p90_ms: 16.0,
            jitter_ms: 0.5,
            samples: vec![14.0, 15.0, 16.0],
            packet_loss_pct: 0.0,
        },
        download: ThroughputStats {
            bps: 850_000_000.0,
            mbps: 850.0,
            peak_mbps: 910.0,
            total_bytes: 500_000_000,
            duration_secs: 5.0,
            history: vec![800.0, 850.0],
        },
        loaded_down_latency: LatencyStats {
            min_ms: 16.0,
            median_ms: 18.0,
            p90_ms: 19.5,
            jitter_ms: 0.8,
            samples: vec![18.0, 19.5],
            packet_loss_pct: 0.0,
        },
        upload: ThroughputStats {
            bps: 200_000_000.0,
            mbps: 200.0,
            peak_mbps: 215.0,
            total_bytes: 125_000_000,
            duration_secs: 5.0,
            history: vec![190.0, 200.0],
        },
        loaded_up_latency: LatencyStats {
            min_ms: 18.0,
            median_ms: 20.0,
            p90_ms: 22.0,
            jitter_ms: 1.1,
            samples: vec![20.0, 22.0],
            packet_loss_pct: 0.0,
        },
        responsiveness: BufferbloatGrade {
            grade: "A+".to_string(),
            rpm: 2100,
            working_rtt_ms: 19.5,
            delta_ms: 4.5,
            rating_label: "ULTRA RESPONSIVE".to_string(),
        },
        platform: PlatformInfo {
            interface_name: "eth0".to_string(),
            link_speed_mbps: Some(1000),
            link_type: "Gigabit Ethernet".to_string(),
            is_virtual: false,
            bottleneck_warning: None,
        },
        resources: ResourceProfile {
            cold_start_ms: 2.8,
            peak_rss_mb: 3.4,
            duration_secs: 10.2,
        },
        isp_audit: None,
    };

    let prom = kiwi::ui::prometheus::format_prometheus(&report);
    assert!(prom.contains("kiwi_download_mbps{"));
    assert!(prom.contains("850.00"));
    assert!(prom.contains("kiwi_upload_mbps{"));
    assert!(prom.contains("200.00"));
    assert!(prom.contains("kiwi_idle_latency_ms{"));
    assert!(prom.contains("15.00"));
    assert!(prom.contains("kiwi_bufferbloat_rpm{"));
    assert!(prom.contains("2100"));
    assert!(prom.contains("kiwi_responsiveness_grade{"));
    assert!(prom.contains("grade=\"A+\""));
    assert!(prom.contains("kiwi_kernel_tcp_cwnd 45"));
}

#[test]
fn test_vector_svg_receipt_export() {
    let report = BenchmarkReport {
        version: "1.0.0".to_string(),
        timestamp: "Unix(1793094558)".to_string(),
        target_host: "speed.cloudflare.com".to_string(),
        protocol: "Dual-Stack IPv6 · h2 over TLS 1.3".to_string(),
        is_bidirectional: true,
        edge: EdgeTelemetry {
            colo: "LHR".to_string(),
            asn: Some(13335),
            city: "London".to_string(),
            country: "GB".to_string(),
            client_ip: "2001:db8::1".to_string(),
            cf_l4_proto: Some("TCP".to_string()),
            cf_l4_rtt_us: Some(12000),
            cf_l4_min_rtt_us: Some(11000),
            cf_l4_cwnd: Some(60),
            cf_l4_retrans: Some(0),
            cf_l4_delivery_rate: Some(150000),
            kernel_tcp: None,
        },
        idle_latency: LatencyStats {
            min_ms: 11.0,
            median_ms: 12.0,
            p90_ms: 12.8,
            jitter_ms: 0.3,
            samples: vec![11.0, 12.0, 12.8],
            packet_loss_pct: 0.0,
        },
        download: ThroughputStats {
            bps: 950_000_000.0,
            mbps: 950.0,
            peak_mbps: 980.0,
            total_bytes: 600_000_000,
            duration_secs: 5.0,
            history: vec![900.0, 950.0],
        },
        loaded_down_latency: LatencyStats {
            min_ms: 13.0,
            median_ms: 14.5,
            p90_ms: 15.0,
            jitter_ms: 0.5,
            samples: vec![14.5, 15.0],
            packet_loss_pct: 0.0,
        },
        upload: ThroughputStats {
            bps: 450_000_000.0,
            mbps: 450.0,
            peak_mbps: 470.0,
            total_bytes: 300_000_000,
            duration_secs: 5.0,
            history: vec![420.0, 450.0],
        },
        loaded_up_latency: LatencyStats {
            min_ms: 14.0,
            median_ms: 16.0,
            p90_ms: 17.0,
            jitter_ms: 0.7,
            samples: vec![16.0, 17.0],
            packet_loss_pct: 0.0,
        },
        responsiveness: BufferbloatGrade {
            grade: "A+".to_string(),
            rpm: 2500,
            working_rtt_ms: 15.0,
            delta_ms: 3.0,
            rating_label: "ULTRA RESPONSIVE".to_string(),
        },
        platform: PlatformInfo {
            interface_name: "eth0".to_string(),
            link_speed_mbps: Some(1000),
            link_type: "Gigabit Ethernet".to_string(),
            is_virtual: false,
            bottleneck_warning: None,
        },
        resources: ResourceProfile {
            cold_start_ms: 2.1,
            peak_rss_mb: 3.2,
            duration_secs: 5.4,
        },
        isp_audit: Some(IspAuditReport::compute(
            "speed.fastly.com",
            930.0,
            12.5,
            "speed.cloudflare.com",
            950.0,
            12.0,
        )),
    };

    let svg_str = kiwi::ui::svg::render_svg_card(&report);
    assert!(svg_str.starts_with("<svg"));
    assert!(svg_str.trim().ends_with("</svg>"));
    assert!(svg_str.contains("KIWI NETWORK RECEIPT"));
    assert!(svg_str.contains("950.0"));
    assert!(svg_str.contains("450.0"));
    assert!(svg_str.contains("Peak: 980.0 Mbps"));
    assert!(svg_str.contains("Peak: 470.0 Mbps"));
    assert!(svg_str.contains("GRADE A+"));
    assert!(svg_str.contains("Full-Duplex Simultaneous Saturation"));
    assert!(svg_str.contains("NEUTRAL"));
    assert!(svg_str.contains("HONEST ROUTING"));
}

#[test]
fn test_bidirectional_and_quic_cli_parsing() {
    let cli = Cli::parse_from([
        "kiwi",
        "--bidirectional",
        "--quic",
        "--prometheus",
        "--audit-isp",
    ]);
    assert!(cli.bidirectional);
    assert!(cli.quic);
    assert!(cli.prometheus);
    assert!(cli.audit_isp);
    assert!(!cli.is_json_effective());
    assert!(cli.is_plain_effective());

    let cli_alias = Cli::parse_from([
        "kiwi",
        "--simultaneous",
        "--server",
        "--port",
        "9090",
        "--connections",
        "4",
    ]);
    assert!(cli_alias.bidirectional);
    assert!(cli_alias.server);
    assert_eq!(cli_alias.port, Some(9090));
    assert_eq!(cli_alias.connections, 4);
}

#[tokio::test]
async fn test_server_daemon_down_and_up_loopback() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    // Find an ephemeral port
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    // Spawn kiwi embedded speedtest server
    let server_task = tokio::spawn(async move {
        let _ = kiwi::engine::server::run_server(port).await;
    });

    // Wait briefly for server bind
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    // 1. Test GET /down with bytes parameter and drain full response body before keep-alive reuse
    let mut stream = TcpStream::connect(format!("127.0.0.1:{}", port))
        .await
        .expect("Failed to connect to kiwi server");
    let req = "GET /down?bytes=50000 HTTP/1.1\r\nHost: localhost\r\nConnection: keep-alive\r\n\r\n";
    stream.write_all(req.as_bytes()).await.unwrap();

    let mut collected = Vec::with_capacity(50512);
    let mut tmp = [0u8; 8192];
    let header_end_pos;
    loop {
        let n = stream.read(&mut tmp).await.unwrap();
        assert!(n > 0, "Unexpected EOF reading /down response");
        collected.extend_from_slice(&tmp[..n]);
        if let Some(pos) = collected.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end_pos = pos + 4;
            break;
        }
    }
    let header_str = String::from_utf8_lossy(&collected[..header_end_pos]);
    assert!(header_str.contains("HTTP/1.1 200 OK"));
    assert!(header_str.contains("Content-Length: 50000"));
    while collected.len() - header_end_pos < 50000 {
        let n = stream.read(&mut tmp).await.unwrap();
        assert!(n > 0, "Unexpected EOF draining /down body");
        collected.extend_from_slice(&tmp[..n]);
    }
    assert_eq!(collected.len() - header_end_pos, 50000);

    // 2. Test POST /up where headers and entire body are sent in a single contiguous write segment
    let mut up_payload = Vec::new();
    let body = vec![0x55u8; 32768]; // 32 KB payload
    let up_header = format!(
        "POST /up HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
        body.len()
    );
    up_payload.extend_from_slice(up_header.as_bytes());
    up_payload.extend_from_slice(&body);

    stream.write_all(&up_payload).await.unwrap();
    let mut up_resp_buf = [0u8; 1024];
    let n = stream.read(&mut up_resp_buf).await.unwrap();
    let up_resp_str = String::from_utf8_lossy(&up_resp_buf[..n]);
    assert!(up_resp_str.contains("HTTP/1.1 200 OK"));
    assert!(up_resp_str.contains("OK"));

    // 3. Test GET /down byte ceiling safety cap (max 1 GB per request)
    let req_huge =
        "GET /down?bytes=999999999999 HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    stream.write_all(req_huge.as_bytes()).await.unwrap();
    let mut huge_buf = [0u8; 2048];
    let n = stream.read(&mut huge_buf).await.unwrap();
    let huge_resp = String::from_utf8_lossy(&huge_buf[..n]);
    assert!(huge_resp.contains("Content-Length: 1000000000"));

    server_task.abort();
}

#[test]
fn test_cli_validation_guards() {
    assert!(Cli::try_parse_from(["kiwi", "--streams", "0"]).is_err());
    assert!(Cli::try_parse_from(["kiwi", "--connections", "0"]).is_err());
    assert!(Cli::try_parse_from(["kiwi", "--fast", "--deep"]).is_err());
    assert!(Cli::try_parse_from(["kiwi", "--json", "--prometheus"]).is_err());
}

#[test]
fn test_bufferbloat_loss_and_isp_audit_inconclusive_guards() {
    // 1. 100% download probe loss (0.0 ms) must NOT be halved with upload to give Grade A+
    let down_loss = BufferbloatGrade::compute_with_loss(20.0, 0.0, 100.0, Some(30.0), 0.0);
    assert_eq!(down_loss.grade, "F");
    assert_eq!(down_loss.rpm, 0);
    assert_eq!(down_loss.working_rtt_ms, 30.0);

    // 2. If down_p90_ms == 0.0 in compute(), working_rtt_ms must NOT average 0 with up_p90
    let zero_down = BufferbloatGrade::compute(20.0, 0.0, Some(100.0));
    assert_eq!(zero_down.working_rtt_ms, 100.0);
    assert_eq!(zero_down.rpm, 600);

    // 3. ISP audit with 0.0 Mbps must return INCONCLUSIVE instead of NEUTRAL
    let dead_audit = IspAuditReport::compute(
        "speed.edgecompute.app",
        0.0,
        25.0,
        "speed.cloudflare.com",
        300.0,
        15.0,
    );
    assert_eq!(dead_audit.neutrality_ratio, 0.0);
    assert!(!dead_audit.is_throttled);
    assert!(dead_audit.verdict.contains("INCONCLUSIVE"));
}

#[test]
fn test_svg_and_prometheus_escaping_and_utf8_safety() {
    let report = BenchmarkReport {
        version: "1.2.0".to_string(),
        timestamp: "2026-12-19T00:00:00Z".to_string(),
        target_host: "host\"with\\quotes\n&<script>".to_string(),
        protocol: "IPv4 (127.0.0.1) · HTTP/1.1 (LAN / Plain)".to_string(),
        is_bidirectional: false,
        edge: EdgeTelemetry {
            colo: "".to_string(),
            city: "São Paulo · <script>".to_string(),
            country: "BR".to_string(),
            client_ip: "2001:db8:85a3:0:0:8a2e:370:7334".to_string(),
            ..Default::default()
        },
        idle_latency: LatencyStats::calculate(vec![10.0, 12.0, 14.0], 3),
        download: ThroughputStats {
            bps: 500_000_000.0,
            mbps: 500.0,
            peak_mbps: 520.0,
            total_bytes: 100_000_000,
            duration_secs: 2.0,
            history: vec![450.0, 490.0, 510.0, 500.0],
        },
        loaded_down_latency: LatencyStats::calculate(vec![12.0, 15.0], 2),
        upload: ThroughputStats {
            bps: 200_000_000.0,
            mbps: 200.0,
            peak_mbps: 210.0,
            total_bytes: 50_000_000,
            duration_secs: 2.0,
            history: vec![190.0, 200.0, 210.0],
        },
        loaded_up_latency: LatencyStats::calculate(vec![13.0, 16.0], 2),
        responsiveness: BufferbloatGrade::compute(12.0, 15.0, Some(16.0)),
        platform: PlatformInfo {
            interface_name: "eth0&<tag>\"\\".to_string(),
            link_type: "Ethernet".to_string(),
            ..Default::default()
        },
        resources: ResourceProfile {
            cold_start_ms: 1.5,
            peak_rss_mb: 5.2,
            duration_secs: 4.1,
        },
        isp_audit: Some(IspAuditReport::compute(
            "audit&<bad>",
            150.0,
            20.0,
            "primary\"bad",
            300.0,
            10.0,
        )),
    };

    let svg = kiwi::ui::svg::render_svg_card(&report);
    assert!(!svg.contains("<script>"));
    assert!(svg.contains("&lt;script&gt;"));
    assert!(svg.contains("&amp;"));
    assert!(!svg.contains("Anycast Fleet") || svg.contains("Direct / Custom Target"));

    let prom = kiwi::ui::prometheus::format_prometheus(&report);
    assert!(!prom.contains("host\"with"));
    assert!(prom.contains("host\\\"with\\\\quotes\\n"));

    let plain = kiwi::ui::bento::render_plain_receipt(&report);
    assert!(
        !plain.contains('\x1b'),
        "Plain receipt must contain zero ANSI escape sequences"
    );
    assert!(plain.contains("KIWI BENCHMARK RECEIPT"));

    // Multi-byte UTF-8 boundary truncation must never panic at any width
    for w in 40..=84 {
        let rendered = render_bento_box(&report, w);
        assert!(rendered.contains("KIWI BENCHMARK RECEIPT"));
    }
}

#[tokio::test]
async fn test_hardened_server_split_headers_health_chunked_and_aborted_post() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let server_task = tokio::spawn(async move {
        let _ = kiwi::engine::server::run_server(port).await;
    });
    tokio::time::sleep(std::time::Duration::from_millis(60)).await;

    // 1. /health exact Content-Length == body UTF-8 byte length
    let mut s1 = TcpStream::connect(format!("127.0.0.1:{}", port))
        .await
        .unwrap();
    s1.write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut buf = Vec::new();
    s1.read_to_end(&mut buf).await.unwrap();
    let raw = String::from_utf8_lossy(&buf);
    let (hdrs, body) = raw.split_once("\r\n\r\n").unwrap();
    let cl: usize = hdrs
        .lines()
        .find(|l| l.to_lowercase().starts_with("content-length:"))
        .and_then(|l| l.split(':').nth(1))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert_eq!(
        cl,
        body.len(),
        "/health Content-Length must match exact UTF-8 byte length"
    );

    // 2. Split-packet HTTP header arrival (3 bytes at a time)
    let mut s2 = TcpStream::connect(format!("127.0.0.1:{}", port))
        .await
        .unwrap();
    let split_req = b"GET /down?bytes=64 HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    for chunk in split_req.chunks(3) {
        s2.write_all(chunk).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    let mut split_resp = Vec::new();
    s2.read_to_end(&mut split_resp).await.unwrap();
    let hdr_pos = split_resp
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("Missing CRLFCRLF in split response");
    let sh = String::from_utf8_lossy(&split_resp[..hdr_pos]);
    assert!(sh.contains("200 OK"));
    assert_eq!(split_resp.len() - (hdr_pos + 4), 64);

    // 3. Chunked POST /up
    let mut s3 = TcpStream::connect(format!("127.0.0.1:{}", port))
        .await
        .unwrap();
    s3.write_all(
        b"POST /up HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n5\r\nhello\r\n0\r\n\r\n",
    )
    .await
    .unwrap();
    let mut cresp = Vec::new();
    s3.read_to_end(&mut cresp).await.unwrap();
    assert!(String::from_utf8_lossy(&cresp).contains("200 OK"));

    // 4. Aborted incomplete POST /up must NOT receive 200 OK
    let mut s4 = TcpStream::connect(format!("127.0.0.1:{}", port))
        .await
        .unwrap();
    s4.write_all(
        b"POST /up HTTP/1.1\r\nHost: localhost\r\nContent-Length: 10000\r\nConnection: keep-alive\r\n\r\nshort",
    )
    .await
    .unwrap();
    s4.shutdown().await.unwrap();
    let mut aresp = Vec::new();
    s4.read_to_end(&mut aresp).await.unwrap();
    assert!(
        aresp.is_empty(),
        "Incomplete POST should close without 200 OK, got: {:?}",
        String::from_utf8_lossy(&aresp)
    );

    server_task.abort();
}

#[tokio::test]
async fn test_http1_client_hardening_and_loopback_e2e_benchmark() {
    use kiwi::protocol::AnyStream;
    use kiwi::protocol::http1::Http1Client;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    // 1. Verify Http1Client rejects garbage non-HTTP status lines (no unwrap_or(200))
    let bad_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let bad_port = bad_listener.local_addr().unwrap().port();
    let bad_srv = tokio::spawn(async move {
        if let Ok((mut sock, _)) = bad_listener.accept().await {
            let _ = sock.write_all(b"GARBAGE NOT_HTTP\r\n\r\n").await;
        }
    });
    let bad_stream = TcpStream::connect(format!("127.0.0.1:{}", bad_port))
        .await
        .unwrap();
    let mut h1_bad = Http1Client::new(AnyStream::Plain(bad_stream), "127.0.0.1".to_string());
    assert!(
        h1_bad.read_response_headers().await.is_err(),
        "Malformed status line must error cleanly"
    );
    bad_srv.abort();

    // 2. Verify Http1Client upload does NOT count HTTP 500 error bytes
    let err_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let err_port = err_listener.local_addr().unwrap().port();
    let err_srv = tokio::spawn(async move {
        if let Ok((mut sock, _)) = err_listener.accept().await {
            let mut buf = vec![0u8; 262144];
            let mut total = 0;
            while total < 131072 {
                match sock.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => total += n,
                }
                if total >= 131072 {
                    break;
                }
            }
            let _ = sock
                .write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 3\r\nConnection: close\r\n\r\nERR")
                .await;
        }
    });
    let err_stream = TcpStream::connect(format!("127.0.0.1:{}", err_port))
        .await
        .unwrap();
    let h1_err = Http1Client::new(AnyStream::Plain(err_stream), "127.0.0.1".to_string());
    let up_counter = Arc::new(AtomicU64::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let pending = Arc::new(AtomicBool::new(false));
    let _ = h1_err
        .run_upload_stream(up_counter.clone(), stop, pending)
        .await;
    assert_eq!(
        up_counter.load(Ordering::Relaxed),
        0,
        "Rejected 500 POST must count 0 uploaded bytes"
    );
    err_srv.abort();

    // 3. Full End-to-End Loopback Client <-> Server Benchmark (Sequential + Bidirectional + --http on port 8443 proxy test)
    let srv_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let srv_port = srv_listener.local_addr().unwrap().port();
    drop(srv_listener);

    let srv_task = tokio::spawn(async move {
        let _ = kiwi::engine::server::run_server(srv_port).await;
    });
    tokio::time::sleep(std::time::Duration::from_millis(60)).await;

    let cli_seq = Cli::parse_from([
        "kiwi",
        "--host",
        "127.0.0.1",
        "--port",
        &srv_port.to_string(),
        "--http",
        "--fast",
        "--json",
        "--streams",
        "2",
    ]);
    let report_seq = kiwi::engine::run_benchmark(&cli_seq)
        .await
        .expect("Loopback sequential E2E benchmark failed");
    assert!(report_seq.download.mbps > 0.0);
    assert!(report_seq.upload.mbps > 0.0);
    assert!(report_seq.resources.peak_rss_mb > 0.0);
    #[cfg(target_os = "linux")]
    assert!(
        report_seq.edge.kernel_tcp.is_some(),
        "Kernel TCP FFI must be captured on Linux loopback"
    );

    let cli_bidi = Cli::parse_from([
        "kiwi",
        "--host",
        "127.0.0.1",
        "--port",
        &srv_port.to_string(),
        "--http",
        "--bidirectional",
        "--fast",
        "--json",
        "--streams",
        "2",
    ]);
    let report_bidi = kiwi::engine::run_benchmark(&cli_bidi)
        .await
        .expect("Loopback bidirectional E2E benchmark failed");
    assert!(report_bidi.is_bidirectional);
    assert!(report_bidi.download.mbps > 0.0);
    assert!(report_bidi.upload.mbps > 0.0);
    // Download and upload histories must be recorded independently
    assert_ne!(
        report_bidi.download.history, report_bidi.upload.history,
        "Bidirectional download and upload histories must remain independent"
    );

    srv_task.abort();
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[tokio::test]
async fn test_live_kernel_tcp_info_loopback_ffi() {
    use std::os::unix::io::AsRawFd;
    use tokio::io::AsyncWriteExt;
    use tokio::net::{TcpListener, TcpStream};

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let srv = tokio::spawn(async move {
        if let Ok((sock, _)) = listener.accept().await {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            drop(sock);
        }
    });

    let mut stream = TcpStream::connect(format!("127.0.0.1:{}", port))
        .await
        .unwrap();
    stream.write_all(b"ping").await.unwrap();
    let info = kiwi::platform::read_tcp_info(stream.as_raw_fd())
        .expect("read_tcp_info must return Some on active connected socket");
    assert!(info.snd_cwnd > 0, "Expected non-zero congestion window");
    srv.abort();
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn test_invalid_interface_binding_returns_error() {
    let cli = Cli::parse_from([
        "kiwi",
        "--host",
        "127.0.0.1",
        "--port",
        "80",
        "--http",
        "-I",
        "nonexistent_kiwi_if999",
        "--fast",
        "--json",
    ]);
    let res = kiwi::engine::run_benchmark(&cli).await;
    assert!(
        res.is_err(),
        "Binding to nonexistent interface must fail explicitly instead of silently falling back"
    );
}

#[test]
fn test_cdf_sparkline_edge_cases() {
    use kiwi::ui::braille::render_cdf_sparkline;

    assert_eq!(render_cdf_sparkline(&[], 10), "");
    assert_eq!(render_cdf_sparkline(&[10.0], 0), "");
    assert_eq!(render_cdf_sparkline(&[42.0], 5), "▄▄▄▄▄");
    assert_eq!(render_cdf_sparkline(&[25.0, 25.0, 25.0], 6), "▄▄▄▄▄▄");

    let varied = [5.0, 10.0, 20.0, 40.0, 80.0];
    let spark = render_cdf_sparkline(&varied, 10);
    assert_eq!(spark.chars().count(), 10);
    assert!(spark.starts_with(' '));
    assert!(spark.ends_with('█'));
}
