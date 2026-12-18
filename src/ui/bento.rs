use crate::metrics::BenchmarkReport;
use crate::ui::art::{
    BORDER_COLOR, BRIGHT_WHITE, CYBER_CYAN, DEEP_VIOLET, DIM_GRAY, ELECTRIC_AMBER, KIWI_EMERALD,
    NEON_MAGENTA, SOFT_MINT, box_bot, box_row, box_sep, box_top, color_bold, color_fg,
    format_client_identity, gradient_text, pad_to_width, render_cyber_kiwi_point_cloud,
    truncate_plain_to_width, visible_width,
};
use crate::ui::braille::{calculate_gauge_scale, render_sleek_gauge};

/// Renders a sleek floating Bento-Box Receipt with razor-thin rounded micro-borders,
/// glowing TrueColor pill badges, fractional block gauges, deterministic 1-col geometric
/// symbols for pixel-perfect border alignment, and an embedded Cyber-Kiwi point cloud.
pub fn render_bento_box(report: &BenchmarkReport, term_cols: usize) -> String {
    let width = if term_cols < 74 {
        term_cols.clamp(40, 73)
    } else {
        term_cols.clamp(74, 84)
    };
    let inner_width = width.saturating_sub(4);
    let mut out = String::with_capacity(4096);

    out.push('\n');

    // ─── CARD 1: IDENTITY & TOPOLOGY WITH CYBER-KIWI POINT CLOUD ─────────────
    let brand_title = format!(
        "🥝 {}  {}",
        color_bold("KIWI BENCHMARK RECEIPT", KIWI_EMERALD),
        color_fg(&format!("[ v{} ]", report.version), DIM_GRAY)
    );
    out.push_str(&box_top(&brand_title, width));
    out.push('\n');

    let kiwi_art = render_cyber_kiwi_point_cloud();

    let client_ip_str = if report.edge.client_ip.is_empty() {
        "Local Host"
    } else {
        report.edge.client_ip.as_str()
    };
    let right_budget = if width >= 74 {
        inner_width.saturating_sub(28)
    } else {
        inner_width
    };
    let value_budget = right_budget.saturating_sub(13);
    let client_disp = format_client_identity(client_ip_str, report.edge.asn, value_budget);

    let client_loc = if !report.edge.city.is_empty() {
        truncate_plain_to_width(
            &format!("{}, {}", report.edge.city, report.edge.country),
            value_budget,
        )
    } else if report.edge.colo.is_empty() {
        "Local Network".to_string()
    } else {
        "Global Edge".to_string()
    };

    let (edge_node_desc, edge_color) = if !report.edge.colo.is_empty() {
        (
            truncate_plain_to_width(&format!("{} Anycast Fleet", report.edge.colo), value_budget),
            KIWI_EMERALD,
        )
    } else {
        (
            truncate_plain_to_width("Direct / Custom Target", value_budget),
            CYBER_CYAN,
        )
    };

    let proto_disp = {
        let mut p = report.protocol.clone();
        if p.len() > value_budget {
            p = p.replace("Dual-Stack ", "").replace(" over TLS", " · TLS");
        }
        if let Some(open) = p.find('(')
            && let Some(close) = p.find(')')
            && close > open
            && p.len() > value_budget
        {
            p = format!("{}{}", p[..open].trim_end(), &p[close + 1..]);
        }
        truncate_plain_to_width(&p, value_budget)
    };

    let max_loss = report
        .idle_latency
        .packet_loss_pct
        .max(report.loaded_down_latency.packet_loss_pct)
        .max(report.loaded_up_latency.packet_loss_pct);
    let (session_desc, session_color) = if max_loss >= 25.0 {
        (
            format!("Severe Loss · {:.1}% Probe Loss", max_loss),
            NEON_MAGENTA,
        )
    } else if max_loss > 0.0 {
        (
            format!("Lossy Link · {:.1}% Probe Loss", max_loss),
            ELECTRIC_AMBER,
        )
    } else if report.is_bidirectional {
        ("Full-Duplex · Zero Loss".to_string(), CYBER_CYAN)
    } else if report.responsiveness.delta_ms > 200.0 {
        (
            format!("High Bloat · +{:.0}ms", report.responsiveness.delta_ms),
            ELECTRIC_AMBER,
        )
    } else {
        ("Saturated · Zero Loss".to_string(), SOFT_MINT)
    };

    let right_lines: Vec<String> = vec![
        color_bold("NETWORK INTELLIGENCE & IDENTITY", CYBER_CYAN),
        color_fg("· · · · · · · · · · · · · · · · · · · · · ·", (55, 65, 81)),
        format!(
            "{}  {}",
            color_fg("Client    ·", DIM_GRAY),
            color_bold(&client_disp, BRIGHT_WHITE)
        ),
        format!(
            "{}  {}",
            color_fg("Location  ·", DIM_GRAY),
            color_fg(&client_loc, BRIGHT_WHITE)
        ),
        format!(
            "{}  {}",
            color_fg("Edge Node ·", DIM_GRAY),
            color_bold(&edge_node_desc, edge_color)
        ),
        format!(
            "{}  {}",
            color_fg("Transport ·", DIM_GRAY),
            color_fg(&proto_disp, BRIGHT_WHITE)
        ),
        format!(
            "{}  {}",
            color_fg("Target    ·", DIM_GRAY),
            color_fg(
                &truncate_plain_to_width(&report.target_host, value_budget),
                DIM_GRAY
            )
        ),
        format!(
            "{}  {}",
            color_fg("Session   ·", DIM_GRAY),
            color_fg(
                &truncate_plain_to_width(&session_desc, value_budget),
                session_color
            )
        ),
    ];

    if width >= 74 {
        for i in 0..8 {
            let left = kiwi_art.get(i).cloned().unwrap_or_default();
            let right = right_lines.get(i).cloned().unwrap_or_default();

            let left_vis = visible_width(&left);
            let space_gap = 2;
            let right_target = inner_width.saturating_sub(left_vis + space_gap);
            let right_padded = pad_to_width(&right, right_target);

            let combined = format!("{}{}{}", left, " ".repeat(space_gap), right_padded);
            out.push_str(&box_row(&combined, width));
            out.push('\n');
        }
    } else {
        for line in &kiwi_art {
            let art_vis = visible_width(line);
            let pad_left = inner_width.saturating_sub(art_vis) / 2;
            let centered = format!("{}{}", " ".repeat(pad_left), line);
            out.push_str(&box_row(&centered, width));
            out.push('\n');
        }
        out.push_str(&box_sep(width));
        out.push('\n');
        for line in &right_lines {
            out.push_str(&box_row(line, width));
            out.push('\n');
        }
    }

    out.push_str(&box_bot(width));
    out.push('\n');

    // ─── CARD 2: BANDWIDTH VELOCITY ──────────────────────────────────────────
    let band_title = format!(
        "◈ {}",
        gradient_text(
            "BANDWIDTH VELOCITY",
            &[(0.0, CYBER_CYAN), (1.0, KIWI_EMERALD)]
        )
    );
    out.push_str(&box_top(&band_title, width));
    out.push('\n');

    // Download Bandwidth
    let (down_rating, down_rate_color) = rate_throughput(report.download.mbps);
    let down_badge = pill_badge(&format!("{:.1} Mbps", report.download.mbps), KIWI_EMERALD);
    let down_peak_badge = format!(
        "{} {}",
        color_fg("Peak:", DIM_GRAY),
        color_fg(
            &format!("{:.1} Mbps", report.download.peak_mbps),
            BRIGHT_WHITE
        )
    );
    let down_rating_badge = format!("Rating: {}", pill_badge(down_rating, down_rate_color));

    let down_label = color_bold("↓ DOWNLOAD BANDWIDTH", CYBER_CYAN);
    out.push_str(&box_row(&format!("  {}", down_label), width));
    out.push('\n');
    if width >= 66 {
        out.push_str(&box_row(
            &format!(
                "     {}   {}   {}",
                down_badge, down_peak_badge, down_rating_badge
            ),
            width,
        ));
    } else {
        out.push_str(&box_row(
            &format!("     {}   {}", down_badge, down_peak_badge),
            width,
        ));
    }
    out.push('\n');

    let gauge_width = inner_width.saturating_sub(8).min(46);
    let down_scale = calculate_gauge_scale(report.download.peak_mbps.max(report.download.mbps));
    let down_tacho = render_sleek_gauge(
        report.download.mbps,
        down_scale,
        gauge_width,
        &[
            (0.0, CYBER_CYAN),
            (0.5, KIWI_EMERALD),
            (0.85, ELECTRIC_AMBER),
            (1.0, NEON_MAGENTA),
        ],
    );
    out.push_str(&box_row(&format!("     {}", down_tacho), width));
    out.push('\n');

    out.push_str(&box_sep(width));
    out.push('\n');

    // Upload Bandwidth
    let (up_rating, up_rate_color) = rate_throughput(report.upload.mbps);
    let up_badge = pill_badge(&format!("{:.1} Mbps", report.upload.mbps), NEON_MAGENTA);
    let up_peak_badge = format!(
        "{} {}",
        color_fg("Peak:", DIM_GRAY),
        color_fg(
            &format!("{:.1} Mbps", report.upload.peak_mbps),
            BRIGHT_WHITE
        )
    );
    let up_rating_badge = format!("Rating: {}", pill_badge(up_rating, up_rate_color));

    let up_label = color_bold("↑ UPLOAD BANDWIDTH", NEON_MAGENTA);
    out.push_str(&box_row(&format!("  {}", up_label), width));
    out.push('\n');
    if width >= 66 {
        out.push_str(&box_row(
            &format!(
                "     {}   {}   {}",
                up_badge, up_peak_badge, up_rating_badge
            ),
            width,
        ));
    } else {
        out.push_str(&box_row(
            &format!("     {}   {}", up_badge, up_peak_badge),
            width,
        ));
    }
    out.push('\n');

    let up_scale = calculate_gauge_scale(report.upload.peak_mbps.max(report.upload.mbps));
    let up_tacho = render_sleek_gauge(
        report.upload.mbps,
        up_scale,
        gauge_width,
        &[
            (0.0, DEEP_VIOLET),
            (0.5, NEON_MAGENTA),
            (0.85, ELECTRIC_AMBER),
            (1.0, BRIGHT_WHITE),
        ],
    );
    out.push_str(&box_row(&format!("     {}", up_tacho), width));
    out.push('\n');

    out.push_str(&box_bot(width));
    out.push('\n');

    // ─── CARD 3: LATENCY & BUFFERBLOAT DYNAMICS ─────────────────────────────
    let lat_title = format!(
        "◎ {}",
        gradient_text(
            "LATENCY & RESPONSIVENESS DYNAMICS",
            &[(0.0, ELECTRIC_AMBER), (1.0, NEON_MAGENTA)]
        )
    );
    out.push_str(&box_top(&lat_title, width));
    out.push('\n');

    // Idle Latency
    let idle_label = color_bold("◎ UNLOADED IDLE LATENCY", ELECTRIC_AMBER);
    let idle_val = pill_badge(
        &format!("{:.1} ms", report.idle_latency.median_ms),
        ELECTRIC_AMBER,
    );
    let idle_metrics = format!(
        "Jitter: ±{:.1} ms   Packet Loss: {:.1}%",
        report.idle_latency.jitter_ms, report.idle_latency.packet_loss_pct
    );
    out.push_str(&box_row(&format!("  {}", idle_label), width));
    out.push('\n');
    out.push_str(&box_row(
        &format!("     {}   {}", idle_val, color_fg(&idle_metrics, DIM_GRAY)),
        width,
    ));
    out.push('\n');

    // Loaded Working Latency
    let loaded_label = color_bold("◆ LOADED WORKING LATENCY", CYBER_CYAN);
    let loaded_val = pill_badge(
        &format!("{:.1} ms", report.responsiveness.working_rtt_ms),
        CYBER_CYAN,
    );
    let delta_str = format!("+{:.1} ms Delta", report.responsiveness.delta_ms);
    let delta_color = if report.responsiveness.delta_ms < 15.0 {
        KIWI_EMERALD
    } else if report.responsiveness.delta_ms <= 80.0 {
        ELECTRIC_AMBER
    } else {
        NEON_MAGENTA
    };
    let delta_bracket = format!(
        "{}{}{}",
        color_fg("[", DIM_GRAY),
        color_fg(&delta_str, delta_color),
        color_fg("]", DIM_GRAY)
    );
    out.push_str(&box_row(&format!("  {}", loaded_label), width));
    out.push('\n');
    if width >= 66 {
        let down_str = format!("Down: {:.1} ms", report.loaded_down_latency.p90_ms);
        let up_str = format!("Up: {:.1} ms", report.loaded_up_latency.p90_ms);
        out.push_str(&box_row(
            &format!(
                "     {}   {}   {}",
                loaded_val,
                color_fg(&format!("{} · {}", down_str, up_str), DIM_GRAY),
                delta_bracket
            ),
            width,
        ));
    } else {
        out.push_str(&box_row(
            &format!("     {}   {}", loaded_val, delta_bracket),
            width,
        ));
    }
    out.push('\n');

    out.push_str(&box_sep(width));
    out.push('\n');

    // Bufferbloat Responsiveness & Grade Badge
    let bloat_label = color_bold("◆ BUFFERBLOAT RESPONSIVENESS", KIWI_EMERALD);
    let rpm_badge = pill_badge(&format!("{} RPM", report.responsiveness.rpm), KIWI_EMERALD);
    let (grade_color, grade_glow) = match report.responsiveness.grade.as_str() {
        "A+" => (KIWI_EMERALD, "ULTRA RESPONSIVE · ESPORTS GRADE"),
        "A" => (KIWI_EMERALD, "EXCELLENT · LOW LATENCY BUFFER"),
        "B" => (CYBER_CYAN, "GOOD · MINIMAL BUFFER DELAY"),
        "C" => (ELECTRIC_AMBER, "FAIR · MODERATE BLOAT"),
        _ => (NEON_MAGENTA, report.responsiveness.rating_label.as_str()),
    };

    let grade_pill = pill_badge(
        &format!("GRADE {}", report.responsiveness.grade),
        grade_color,
    );
    let grade_label_styled = color_fg(grade_glow, grade_color);

    out.push_str(&box_row(&format!("  {}", bloat_label), width));
    out.push('\n');
    if width >= 66 {
        out.push_str(&box_row(
            &format!(
                "     {}   {} ──► {}",
                rpm_badge, grade_pill, grade_label_styled
            ),
            width,
        ));
    } else {
        out.push_str(&box_row(
            &format!("     {}   {}", rpm_badge, grade_pill),
            width,
        ));
    }
    out.push('\n');

    let mut all_samples: Vec<f64> = report
        .loaded_down_latency
        .samples
        .iter()
        .chain(report.loaded_up_latency.samples.iter())
        .copied()
        .filter(|s| s.is_finite() && *s >= 0.0)
        .collect();
    if !all_samples.is_empty() && width >= 66 {
        all_samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let spark_width = 14;
        let sparkline = crate::ui::braille::render_cdf_sparkline(&all_samples, spark_width);
        let cdf_median = if all_samples.len() % 2 == 1 {
            all_samples[all_samples.len() / 2]
        } else {
            (all_samples[all_samples.len() / 2 - 1] + all_samples[all_samples.len() / 2]) / 2.0
        };
        let p90_idx = ((all_samples.len() as f64 * 0.90).ceil() as usize).saturating_sub(1);
        let cdf_p90 = all_samples[p90_idx.min(all_samples.len() - 1)];

        out.push_str(&box_row(
            &format!(
                "     {} {}  {}",
                color_fg("Latency CDF (min..max) :", DIM_GRAY),
                color_bold(&sparkline, CYBER_CYAN),
                color_fg(
                    &format!("Med: {:.1}ms · P90: {:.1}ms", cdf_median, cdf_p90),
                    DIM_GRAY
                )
            ),
            width,
        ));
        out.push('\n');
    }

    out.push_str(&box_bot(width));
    out.push('\n');

    // ─── CARD 4: EDGE & HARDWARE TELEMETRY ──────────────────────────────────
    let telem_title = format!(
        "◈ {}",
        gradient_text(
            "EDGE & HARDWARE TELEMETRY",
            &[(0.0, DEEP_VIOLET), (1.0, CYBER_CYAN)]
        )
    );
    out.push_str(&box_top(&telem_title, width));
    out.push('\n');

    let cwnd_str = match report.edge.cf_l4_cwnd {
        Some(cwnd) => format!(" · cwnd: {}", cwnd),
        None => String::new(),
    };
    let retrans_str = match report.edge.cf_l4_retrans {
        Some(r) => format!(" · {} Retrans", r),
        None => String::new(),
    };
    let srv_prefix = if !report.edge.colo.is_empty() {
        format!("{} Anycast Edge", report.edge.colo)
    } else {
        "Target Endpoint".to_string()
    };
    let srv_desc = format!("{}{}{}", srv_prefix, cwnd_str, retrans_str);
    out.push_str(&box_row(
        &format!(
            "  {}  {}",
            color_fg("Server Telemetry   ·", DIM_GRAY),
            color_bold(&srv_desc, BRIGHT_WHITE)
        ),
        width,
    ));
    out.push('\n');

    // Real Kernel TCP FFI Row (rendered whenever OS socket introspection succeeded)
    if let Some(ktcp) = report.edge.kernel_tcp {
        let rate_note = ktcp
            .delivery_rate_bps
            .map(|r| format!(" · {:.0} Mbps pace", r as f64 / 1_000_000.0))
            .unwrap_or_default();
        let ktcp_desc = format!(
            "snd_cwnd: {} · rtt: {:.1}ms (min: {:.1}ms) · {} retrans{}",
            ktcp.snd_cwnd,
            ktcp.rtt_us as f64 / 1000.0,
            ktcp.min_rtt_us as f64 / 1000.0,
            ktcp.total_retrans,
            rate_note
        );
        out.push_str(&box_row(
            &format!(
                "  {}  {}",
                color_fg("Kernel TCP FFI     ·", DIM_GRAY),
                color_fg(
                    &truncate_plain_to_width(&ktcp_desc, inner_width.saturating_sub(24)),
                    SOFT_MINT
                )
            ),
            width,
        ));
        out.push('\n');
    }

    // PHY Link Telemetry
    let link_desc = match report.platform.link_speed_mbps {
        Some(s) => format!(
            "{} ({} Mbps {})",
            report.platform.interface_name, s, report.platform.link_type
        ),
        None => format!(
            "{} ({})",
            report.platform.interface_name, report.platform.link_type
        ),
    };
    let warning_note = match &report.platform.bottleneck_warning {
        Some(w) => format!(" — {}", color_fg(w, ELECTRIC_AMBER)),
        None => format!(" — {}", color_fg("Nominal capacity", KIWI_EMERALD)),
    };
    if width >= 66 {
        out.push_str(&box_row(
            &format!(
                "  {}  {}{}",
                color_fg("PHY Link Telemetry ·", DIM_GRAY),
                color_bold(&link_desc, BRIGHT_WHITE),
                warning_note
            ),
            width,
        ));
    } else {
        out.push_str(&box_row(
            &format!(
                "  {}  {}",
                color_fg("PHY Link ·", DIM_GRAY),
                color_bold(&link_desc, BRIGHT_WHITE)
            ),
            width,
        ));
    }
    out.push('\n');

    // Resource Profile
    let res_desc = format!(
        "Connect: {:.1}ms · Peak RSS: {:.1} MB · Duration: {:.1}s",
        report.resources.cold_start_ms,
        report.resources.peak_rss_mb,
        report.resources.duration_secs
    );
    out.push_str(&box_row(
        &format!(
            "  {}  {}",
            color_fg("Resource Profile   ·", DIM_GRAY),
            color_fg(&res_desc, CYBER_CYAN)
        ),
        width,
    ));
    out.push('\n');

    out.push_str(&box_bot(width));
    out.push('\n');

    // ─── CARD 5: ISP SPEEDTEST NEUTRALITY AUDIT (if enabled) ────────────────
    if let Some(ref audit) = report.isp_audit {
        let audit_title = format!(
            "◇ {}",
            gradient_text(
                "ISP SPEEDTEST NEUTRALITY & ROUTING AUDIT",
                &[(0.0, ELECTRIC_AMBER), (1.0, KIWI_EMERALD)]
            )
        );
        out.push_str(&box_top(&audit_title, width));
        out.push('\n');

        let verdict_color = if audit.is_throttled {
            NEON_MAGENTA
        } else if audit.neutrality_ratio >= 0.85 {
            KIWI_EMERALD
        } else {
            ELECTRIC_AMBER
        };

        let verdict_pill = pill_badge(&audit.verdict, verdict_color);
        let ratio_str = format!("Neutrality Ratio: {:.2}", audit.neutrality_ratio);

        out.push_str(&box_row(
            &format!(
                "  {}   {}",
                verdict_pill,
                color_bold(&ratio_str, BRIGHT_WHITE)
            ),
            width,
        ));
        out.push('\n');

        let speeds_str = format!(
            "Comparison: {:.1} Mbps ({}) · Primary: {:.1} Mbps ({})",
            audit.anycast_download_mbps,
            audit.anycast_host,
            audit.on_net_download_mbps,
            audit.on_net_host,
        );
        out.push_str(&box_row(
            &format!(
                "  {}",
                color_fg(
                    &truncate_plain_to_width(&speeds_str, inner_width.saturating_sub(2)),
                    DIM_GRAY
                )
            ),
            width,
        ));
        out.push('\n');

        let analysis_wrapped = format!("Analysis: {}", audit.analysis);
        let display_analysis =
            truncate_plain_to_width(&analysis_wrapped, inner_width.saturating_sub(2));
        out.push_str(&box_row(
            &format!("  {}", color_fg(&display_analysis, BRIGHT_WHITE)),
            width,
        ));
        out.push('\n');

        out.push_str(&box_bot(width));
        out.push('\n');
    }

    out
}

/// Renders a strictly zero-ANSI plain-text receipt for `--plain`, SSH scripts, and log capture.
pub fn render_plain_receipt(report: &BenchmarkReport) -> String {
    let mut out = String::with_capacity(1024);
    let edge_desc = if !report.edge.colo.is_empty() {
        format!("{} Anycast Fleet", report.edge.colo)
    } else {
        "Direct / Custom Target".to_string()
    };
    let client_ip = if report.edge.client_ip.is_empty() {
        "Local Host"
    } else {
        report.edge.client_ip.as_str()
    };
    let asn_str = report
        .edge
        .asn
        .map(|a| format!(" (AS{})", a))
        .unwrap_or_default();

    out.push('\n');
    out.push_str(&format!(
        "=== KIWI BENCHMARK RECEIPT [v{}] ===\n",
        report.version
    ));
    out.push_str(&format!("Timestamp      : {}\n", report.timestamp));
    out.push_str(&format!("Client         : {}{}\n", client_ip, asn_str));
    out.push_str(&format!("Edge Node      : {}\n", edge_desc));
    out.push_str(&format!("Transport      : {}\n", report.protocol));
    out.push_str(&format!("Target Host    : {}\n", report.target_host));
    out.push_str(&format!(
        "Download       : {:.1} Mbps (Peak: {:.1} Mbps, {:.1} MB in {:.2}s)\n",
        report.download.mbps,
        report.download.peak_mbps,
        report.download.total_bytes as f64 / (1024.0 * 1024.0),
        report.download.duration_secs
    ));
    out.push_str(&format!(
        "Upload         : {:.1} Mbps (Peak: {:.1} Mbps, {:.1} MB in {:.2}s)\n",
        report.upload.mbps,
        report.upload.peak_mbps,
        report.upload.total_bytes as f64 / (1024.0 * 1024.0),
        report.upload.duration_secs
    ));
    out.push_str(&format!(
        "Idle Latency   : {:.1} ms (Jitter: ±{:.1} ms, Loss: {:.1}%)\n",
        report.idle_latency.median_ms,
        report.idle_latency.jitter_ms,
        report.idle_latency.packet_loss_pct
    ));
    out.push_str(&format!(
        "Loaded Latency : {:.1} ms (Down P90: {:.1} ms, Up P90: {:.1} ms, +{:.1} ms Delta)\n",
        report.responsiveness.working_rtt_ms,
        report.loaded_down_latency.p90_ms,
        report.loaded_up_latency.p90_ms,
        report.responsiveness.delta_ms
    ));
    out.push_str(&format!(
        "Responsiveness : {} RPM [GRADE {} : {}]\n",
        report.responsiveness.rpm, report.responsiveness.grade, report.responsiveness.rating_label
    ));
    if let Some(ktcp) = report.edge.kernel_tcp {
        out.push_str(&format!(
            "Kernel TCP FFI : cwnd={} rtt={:.1}ms min_rtt={:.1}ms retrans={}\n",
            ktcp.snd_cwnd,
            ktcp.rtt_us as f64 / 1000.0,
            ktcp.min_rtt_us as f64 / 1000.0,
            ktcp.total_retrans
        ));
    }
    out.push_str(&format!(
        "Interface      : {} ({})\n",
        report.platform.interface_name, report.platform.link_type
    ));
    out.push_str(&format!(
        "Resources      : Connect: {:.1}ms | Peak RSS: {:.1} MB | Total: {:.1}s\n",
        report.resources.cold_start_ms,
        report.resources.peak_rss_mb,
        report.resources.duration_secs
    ));
    if let Some(ref audit) = report.isp_audit {
        out.push_str(&format!(
            "ISP Audit      : {} (Ratio: {:.2} | {:.1} vs {:.1} Mbps)\n",
            audit.verdict,
            audit.neutrality_ratio,
            audit.anycast_download_mbps,
            audit.on_net_download_mbps
        ));
    }
    out
}

/// Formats a glowing pill badge: `[ 526.4 Mbps ]` with subtle slate borders
fn pill_badge(content: &str, content_color: (u8, u8, u8)) -> String {
    let bracket_l = color_fg("[ ", BORDER_COLOR);
    let bracket_r = color_fg(" ]", BORDER_COLOR);
    let colored_content = color_bold(content, content_color);
    format!("{}{}{}", bracket_l, colored_content, bracket_r)
}

fn rate_throughput(mbps: f64) -> (&'static str, (u8, u8, u8)) {
    if mbps >= 300.0 {
        ("EXCELLENT", KIWI_EMERALD)
    } else if mbps >= 100.0 {
        ("GOOD", CYBER_CYAN)
    } else if mbps >= 25.0 {
        ("FAIR", ELECTRIC_AMBER)
    } else {
        ("LOW", NEON_MAGENTA)
    }
}
