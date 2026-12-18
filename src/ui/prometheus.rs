use crate::metrics::BenchmarkReport;

/// Escape Prometheus label values per OpenMetrics / Prometheus text exposition 0.0.4 spec.
pub fn escape_prom_label(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

fn fmt_f64(val: f64, decimals: usize) -> String {
    if val.is_nan() {
        "NaN".to_string()
    } else if val == f64::INFINITY {
        "+Inf".to_string()
    } else if val == f64::NEG_INFINITY {
        "-Inf".to_string()
    } else {
        format!("{:.*}", decimals, val)
    }
}

/// Formats a complete BenchmarkReport into standard Prometheus exposition format (text 0.0.4).
pub fn format_prometheus(report: &BenchmarkReport) -> String {
    let mut out = String::with_capacity(2048);
    let host = escape_prom_label(&report.target_host);
    let iface = escape_prom_label(&report.platform.interface_name);
    let grade = escape_prom_label(&report.responsiveness.grade);
    let rating = escape_prom_label(&report.responsiveness.rating_label);

    // Download metrics
    out.push_str(
        "# HELP kiwi_download_mbps Saturated download throughput in megabits per second\n",
    );
    out.push_str("# TYPE kiwi_download_mbps gauge\n");
    out.push_str(&format!(
        "kiwi_download_mbps{{target=\"{}\",interface=\"{}\"}} {}\n",
        host,
        iface,
        fmt_f64(report.download.mbps, 2)
    ));

    out.push_str(
        "# HELP kiwi_download_peak_mbps Peak download throughput in megabits per second\n",
    );
    out.push_str("# TYPE kiwi_download_peak_mbps gauge\n");
    out.push_str(&format!(
        "kiwi_download_peak_mbps{{target=\"{}\"}} {}\n",
        host,
        fmt_f64(report.download.peak_mbps, 2)
    ));

    out.push_str(
        "# HELP kiwi_download_bytes_total Total bytes transferred during download phase\n",
    );
    out.push_str("# TYPE kiwi_download_bytes_total counter\n");
    out.push_str(&format!(
        "kiwi_download_bytes_total{{target=\"{}\"}} {}\n",
        host, report.download.total_bytes
    ));

    // Upload metrics
    out.push_str("# HELP kiwi_upload_mbps Saturated upload throughput in megabits per second\n");
    out.push_str("# TYPE kiwi_upload_mbps gauge\n");
    out.push_str(&format!(
        "kiwi_upload_mbps{{target=\"{}\",interface=\"{}\"}} {}\n",
        host,
        iface,
        fmt_f64(report.upload.mbps, 2)
    ));

    out.push_str("# HELP kiwi_upload_peak_mbps Peak upload throughput in megabits per second\n");
    out.push_str("# TYPE kiwi_upload_peak_mbps gauge\n");
    out.push_str(&format!(
        "kiwi_upload_peak_mbps{{target=\"{}\"}} {}\n",
        host,
        fmt_f64(report.upload.peak_mbps, 2)
    ));

    out.push_str("# HELP kiwi_upload_bytes_total Total bytes transferred during upload phase\n");
    out.push_str("# TYPE kiwi_upload_bytes_total counter\n");
    out.push_str(&format!(
        "kiwi_upload_bytes_total{{target=\"{}\"}} {}\n",
        host, report.upload.total_bytes
    ));

    // Baseline Idle Latency
    out.push_str("# HELP kiwi_idle_latency_ms Baseline unloaded idle latency in milliseconds\n");
    out.push_str("# TYPE kiwi_idle_latency_ms gauge\n");
    out.push_str(&format!(
        "kiwi_idle_latency_ms{{target=\"{}\"}} {}\n",
        host,
        fmt_f64(report.idle_latency.median_ms, 2)
    ));

    out.push_str("# HELP kiwi_idle_jitter_ms Baseline unloaded idle jitter in milliseconds\n");
    out.push_str("# TYPE kiwi_idle_jitter_ms gauge\n");
    out.push_str(&format!(
        "kiwi_idle_jitter_ms{{target=\"{}\"}} {}\n",
        host,
        fmt_f64(report.idle_latency.jitter_ms, 2)
    ));

    out.push_str("# HELP kiwi_idle_packet_loss_percent Baseline idle packet loss percentage\n");
    out.push_str("# TYPE kiwi_idle_packet_loss_percent gauge\n");
    out.push_str(&format!(
        "kiwi_idle_packet_loss_percent{{target=\"{}\"}} {}\n",
        host,
        fmt_f64(report.idle_latency.packet_loss_pct, 2)
    ));

    // Loaded Working Latencies
    out.push_str(
        "# HELP kiwi_loaded_down_latency_ms Loaded download P90 latency in milliseconds\n",
    );
    out.push_str("# TYPE kiwi_loaded_down_latency_ms gauge\n");
    out.push_str(&format!(
        "kiwi_loaded_down_latency_ms{{target=\"{}\"}} {}\n",
        host,
        fmt_f64(report.loaded_down_latency.p90_ms, 2)
    ));

    out.push_str("# HELP kiwi_loaded_up_latency_ms Loaded upload P90 latency in milliseconds\n");
    out.push_str("# TYPE kiwi_loaded_up_latency_ms gauge\n");
    out.push_str(&format!(
        "kiwi_loaded_up_latency_ms{{target=\"{}\"}} {}\n",
        host,
        fmt_f64(report.loaded_up_latency.p90_ms, 2)
    ));

    // Responsiveness & Bufferbloat Grade
    out.push_str("# HELP kiwi_bufferbloat_rpm Round-trips Per Minute responsiveness under load\n");
    out.push_str("# TYPE kiwi_bufferbloat_rpm gauge\n");
    out.push_str(&format!(
        "kiwi_bufferbloat_rpm{{grade=\"{}\",rating=\"{}\"}} {}\n",
        grade, rating, report.responsiveness.rpm
    ));

    out.push_str(
        "# HELP kiwi_bufferbloat_delta_ms Bufferbloat working latency delta in milliseconds\n",
    );
    out.push_str("# TYPE kiwi_bufferbloat_delta_ms gauge\n");
    out.push_str(&format!(
        "kiwi_bufferbloat_delta_ms{{target=\"{}\"}} {}\n",
        host,
        fmt_f64(report.responsiveness.delta_ms, 2)
    ));

    out.push_str("# HELP kiwi_responsiveness_grade Bufferbloat letter grade\n");
    out.push_str("# TYPE kiwi_responsiveness_grade gauge\n");
    out.push_str(&format!(
        "kiwi_responsiveness_grade{{grade=\"{}\",rating=\"{}\"}} 1\n",
        grade, rating
    ));

    // Full-duplex indicator
    out.push_str("# HELP kiwi_is_bidirectional Flag indicating if test was run in simultaneous full-duplex mode\n");
    out.push_str("# TYPE kiwi_is_bidirectional gauge\n");
    out.push_str(&format!(
        "kiwi_is_bidirectional {}\n",
        if report.is_bidirectional { 1 } else { 0 }
    ));

    // TCP Edge & Kernel Telemetry
    if let Some(cwnd) = report.edge.cf_l4_cwnd {
        out.push_str("# HELP kiwi_tcp_cwnd_packets TCP congestion window size in packets\n");
        out.push_str("# TYPE kiwi_tcp_cwnd_packets gauge\n");
        out.push_str(&format!("kiwi_tcp_cwnd_packets {}\n", cwnd));
    }
    if let Some(retrans) = report.edge.cf_l4_retrans {
        out.push_str("# HELP kiwi_tcp_retransmissions TCP retransmitted segments count\n");
        out.push_str("# TYPE kiwi_tcp_retransmissions gauge\n");
        out.push_str(&format!("kiwi_tcp_retransmissions {}\n", retrans));
    }
    if let Some(rtt) = report.edge.cf_l4_rtt_us {
        out.push_str(
            "# HELP kiwi_tcp_rtt_microseconds TCP smoothed round-trip time in microseconds\n",
        );
        out.push_str("# TYPE kiwi_tcp_rtt_microseconds gauge\n");
        out.push_str(&format!("kiwi_tcp_rtt_microseconds {}\n", rtt));
    }
    if let Some(min_rtt) = report.edge.cf_l4_min_rtt_us {
        out.push_str(
            "# HELP kiwi_tcp_min_rtt_microseconds TCP minimum round-trip time in microseconds\n",
        );
        out.push_str("# TYPE kiwi_tcp_min_rtt_microseconds gauge\n");
        out.push_str(&format!("kiwi_tcp_min_rtt_microseconds {}\n", min_rtt));
    }

    if let Some(ktcp) = report.edge.kernel_tcp {
        out.push_str("# HELP kiwi_kernel_tcp_cwnd Congestion window sampled directly from OS kernel socket\n");
        out.push_str("# TYPE kiwi_kernel_tcp_cwnd gauge\n");
        out.push_str(&format!("kiwi_kernel_tcp_cwnd {}\n", ktcp.snd_cwnd));

        out.push_str("# HELP kiwi_kernel_tcp_rtt_microseconds Smoothed RTT sampled directly from OS kernel socket\n");
        out.push_str("# TYPE kiwi_kernel_tcp_rtt_microseconds gauge\n");
        out.push_str(&format!(
            "kiwi_kernel_tcp_rtt_microseconds {}\n",
            ktcp.rtt_us
        ));

        out.push_str("# HELP kiwi_kernel_tcp_retransmissions Total retransmissions sampled directly from OS kernel socket\n");
        out.push_str("# TYPE kiwi_kernel_tcp_retransmissions counter\n");
        out.push_str(&format!(
            "kiwi_kernel_tcp_retransmissions {}\n",
            ktcp.total_retrans.max(ktcp.retrans)
        ));
    }

    // ISP Neutrality Audit
    if let Some(ref audit) = report.isp_audit {
        let verdict = escape_prom_label(&audit.verdict);
        let on_net = escape_prom_label(&audit.on_net_host);
        let anycast = escape_prom_label(&audit.anycast_host);

        out.push_str(
            "# HELP kiwi_isp_neutrality_ratio ISP speedtest neutrality ratio (Comparison / Primary)\n",
        );
        out.push_str("# TYPE kiwi_isp_neutrality_ratio gauge\n");
        out.push_str(&format!(
            "kiwi_isp_neutrality_ratio{{verdict=\"{}\"}} {}\n",
            verdict,
            fmt_f64(audit.neutrality_ratio, 4)
        ));

        out.push_str("# HELP kiwi_isp_on_net_download_mbps Primary target throughput in megabits per second\n");
        out.push_str("# TYPE kiwi_isp_on_net_download_mbps gauge\n");
        out.push_str(&format!(
            "kiwi_isp_on_net_download_mbps{{host=\"{}\"}} {}\n",
            on_net,
            fmt_f64(audit.on_net_download_mbps, 2)
        ));

        out.push_str("# HELP kiwi_isp_anycast_download_mbps Comparison target throughput in megabits per second\n");
        out.push_str("# TYPE kiwi_isp_anycast_download_mbps gauge\n");
        out.push_str(&format!(
            "kiwi_isp_anycast_download_mbps{{host=\"{}\"}} {}\n",
            anycast,
            fmt_f64(audit.anycast_download_mbps, 2)
        ));

        out.push_str("# HELP kiwi_isp_is_throttled Flag indicating whether ISP throttling or QoS shaping was detected\n");
        out.push_str("# TYPE kiwi_isp_is_throttled gauge\n");
        out.push_str(&format!(
            "kiwi_isp_is_throttled {}\n",
            if audit.is_throttled { 1 } else { 0 }
        ));
    }

    // Process & System Footprint
    out.push_str(
        "# HELP kiwi_cold_start_seconds Connect/handshake initialization time in seconds\n",
    );
    out.push_str("# TYPE kiwi_cold_start_seconds gauge\n");
    out.push_str(&format!(
        "kiwi_cold_start_seconds {}\n",
        fmt_f64(report.resources.cold_start_ms / 1000.0, 6)
    ));

    out.push_str("# HELP kiwi_peak_rss_bytes Process peak resident set size in bytes\n");
    out.push_str("# TYPE kiwi_peak_rss_bytes gauge\n");
    out.push_str(&format!(
        "kiwi_peak_rss_bytes {}\n",
        fmt_f64(report.resources.peak_rss_mb * 1024.0 * 1024.0, 0)
    ));

    out
}
