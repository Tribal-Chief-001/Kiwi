use crate::metrics::BenchmarkReport;
use crate::ui::art::truncate_plain_to_width;
use std::fs::File;
use std::io::Write;

/// Strictly escape XML/SVG special characters to guarantee well-formed output and prevent injection.
pub fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// Render an SVG smooth area + line path over `w` × `h` at origin `(ox, oy)` from throughput history.
fn render_history_sparkline_paths(
    history: &[f64],
    ox: f64,
    oy: f64,
    w: f64,
    h: f64,
) -> (String, String) {
    let pts: Vec<f64> = history
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v >= 0.0)
        .collect();
    if pts.len() < 2 {
        let y_mid = oy + h * 0.7;
        let line = format!("M {:.1} {:.1} L {:.1} {:.1}", ox, y_mid, ox + w, y_mid);
        let area = format!(
            "{} L {:.1} {:.1} L {:.1} {:.1} Z",
            line,
            ox + w,
            oy + h,
            ox,
            oy + h
        );
        return (line, area);
    }

    let max_v = pts.iter().copied().fold(1.0f64, f64::max);
    let mut line = String::with_capacity(pts.len() * 16);
    for (i, val) in pts.iter().enumerate() {
        let x = ox + (i as f64 / (pts.len() - 1) as f64) * w;
        let norm = (*val / max_v).clamp(0.0, 1.0);
        let y = oy + h - norm * h;
        if i == 0 {
            line.push_str(&format!("M {:.1} {:.1}", x, y));
        } else {
            line.push_str(&format!(" L {:.1} {:.1}", x, y));
        }
    }
    let area = format!(
        "{} L {:.1} {:.1} L {:.1} {:.1} Z",
        line,
        ox + w,
        oy + h,
        ox,
        oy + h
    );
    (line, area)
}

/// Exports the benchmark receipt as an avant-garde Dark-Glass Vector SVG card.
pub fn export_svg(report: &BenchmarkReport, path: &str) -> Result<(), std::io::Error> {
    let svg_content = render_svg_card(report);
    let mut file = File::create(path)?;
    file.write_all(svg_content.as_bytes())?;
    Ok(())
}

pub fn render_svg_card(report: &BenchmarkReport) -> String {
    let (grade_color, grade_bg) = match report.responsiveness.grade.as_str() {
        "A+" => ("#10b981", "#064e3b"),
        "A" => ("#34d399", "#064e3b"),
        "B" => ("#06b6d4", "#164e63"),
        "C" => ("#f59e0b", "#78350f"),
        _ => ("#f43f5e", "#881337"),
    };

    let client_ip = escape_xml(if report.edge.client_ip.is_empty() {
        "Local Host"
    } else {
        &report.edge.client_ip
    });

    let location_raw = if !report.edge.city.is_empty() {
        format!("{}, {}", report.edge.city, report.edge.country)
    } else if report.edge.colo.is_empty() {
        "Local Network".to_string()
    } else {
        "Global Edge".to_string()
    };
    let location = escape_xml(&location_raw);

    let colo_raw = if !report.edge.colo.is_empty() {
        format!("{} Anycast Fleet", report.edge.colo)
    } else {
        "Direct / Custom Target".to_string()
    };
    let colo_label = escape_xml(&colo_raw);

    let mode_str = escape_xml(if report.is_bidirectional {
        "Full-Duplex Simultaneous Saturation"
    } else {
        "Sequential Saturated Run"
    });

    let version = escape_xml(&report.version);
    let iface = escape_xml(&report.platform.interface_name);
    let iface_type = escape_xml(&report.platform.link_type);
    let target_host = escape_xml(&report.target_host);
    let rating_label = escape_xml(&report.responsiveness.rating_label);
    let grade = escape_xml(&report.responsiveness.grade);

    let (down_line, down_area) =
        render_history_sparkline_paths(&report.download.history, 200.0, 52.0, 125.0, 32.0);
    let (up_line, up_area) =
        render_history_sparkline_paths(&report.upload.history, 200.0, 52.0, 125.0, 32.0);

    let ktcp_snippet = if let Some(ktcp) = report.edge.kernel_tcp {
        format!(
            " · cwnd: {} ({:.1}ms)",
            ktcp.snd_cwnd,
            ktcp.rtt_us as f64 / 1000.0
        )
    } else {
        String::new()
    };

    let audit_section = if let Some(ref audit) = report.isp_audit {
        let (verdict_color, verdict_bg) = if audit.is_throttled {
            ("#f43f5e", "#881337")
        } else if audit.neutrality_ratio >= 0.85 {
            ("#10b981", "#064e3b")
        } else {
            ("#f59e0b", "#78350f")
        };
        let analysis_short = escape_xml(&truncate_plain_to_width(&audit.analysis, 92));
        let verdict = escape_xml(&audit.verdict);
        format!(
            r###"
  <!-- ISP Neutrality Audit Card -->
  <g transform="translate(40, 488)">
    <rect width="720" height="88" rx="10" fill="#0f172a" fill-opacity="0.88" stroke="#334155" stroke-width="1"/>
    <text x="20" y="28" font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="11" font-weight="700" fill="#94a3b8" letter-spacing="1.2">ISP SPEEDTEST NEUTRALITY AUDIT</text>
    <rect x="490" y="13" width="210" height="22" rx="5" fill="{verdict_bg}"/>
    <text x="595" y="28" font-family="monospace" font-size="10" font-weight="700" fill="{verdict_color}" text-anchor="middle">{verdict}</text>

    <text x="20" y="55" font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="12" fill="#cbd5e1">Neutrality Ratio: <tspan font-family="monospace" font-weight="700" fill="#38bdf8">{ratio:.2}</tspan> · Comparison: <tspan font-family="monospace" font-weight="700" fill="#10b981">{anycast:.1} Mbps</tspan> · Primary: <tspan font-family="monospace" font-weight="700" fill="#f43f5e">{on_net:.1} Mbps</tspan></text>
    <text x="20" y="75" font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="11" fill="#94a3b8">{analysis_short}</text>
  </g>
"###,
            verdict_bg = verdict_bg,
            verdict = verdict,
            verdict_color = verdict_color,
            ratio = audit.neutrality_ratio,
            anycast = audit.anycast_download_mbps,
            on_net = audit.on_net_download_mbps,
            analysis_short = analysis_short,
        )
    } else {
        String::new()
    };

    let total_height = if report.isp_audit.is_some() { 604 } else { 496 };

    format!(
        r###"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 {total_height}" width="100%" height="100%">
  <defs>
    <linearGradient id="bgGrad" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#050811"/>
      <stop offset="100%" stop-color="#0f172a"/>
    </linearGradient>
    <linearGradient id="downGrad" x1="0%" y1="0%" x2="100%" y2="0%">
      <stop offset="0%" stop-color="#00d9f5"/>
      <stop offset="100%" stop-color="#00f5a0"/>
    </linearGradient>
    <linearGradient id="upGrad" x1="0%" y1="0%" x2="100%" y2="0%">
      <stop offset="0%" stop-color="#7928ca"/>
      <stop offset="100%" stop-color="#f72585"/>
    </linearGradient>
    <radialGradient id="glowCyan" cx="20%" cy="15%" r="45%">
      <stop offset="0%" stop-color="#00d9f5" stop-opacity="0.14"/>
      <stop offset="100%" stop-color="#00d9f5" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="glowMagenta" cx="85%" cy="80%" r="45%">
      <stop offset="0%" stop-color="#f72585" stop-opacity="0.12"/>
      <stop offset="100%" stop-color="#f72585" stop-opacity="0"/>
    </radialGradient>
    <pattern id="dotGrid" width="20" height="20" patternUnits="userSpaceOnUse">
      <circle cx="2" cy="2" r="0.9" fill="#334155" fill-opacity="0.45"/>
    </pattern>
  </defs>

  <!-- Ambient Obsidian-Glass Canvas -->
  <rect width="800" height="{total_height}" rx="16" fill="url(#bgGrad)" stroke="#1e293b" stroke-width="1.5"/>
  <rect width="800" height="{total_height}" rx="16" fill="url(#dotGrid)"/>
  <rect width="800" height="{total_height}" rx="16" fill="url(#glowCyan)"/>
  <rect width="800" height="{total_height}" rx="16" fill="url(#glowMagenta)"/>

  <!-- Header Section -->
  <g transform="translate(40, 44)">
    <text x="0" y="0" font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="21" font-weight="800" fill="#00f5a0">🥝 KIWI NETWORK RECEIPT</text>
    <rect x="296" y="-17" width="60" height="22" rx="5" fill="#064e3b" stroke="#10b981" stroke-opacity="0.35"/>
    <text x="326" y="-2" font-family="monospace" font-size="11" font-weight="700" fill="#34d399" text-anchor="middle">v{version}</text>
    <text x="720" y="-2" font-family="monospace" font-size="11" fill="#94a3b8" text-anchor="end">{mode} · {target_host}</text>
  </g>

  <line x1="40" y1="64" x2="760" y2="64" stroke="#1e293b" stroke-width="1"/>

  <!-- Grid Row 1: Bandwidth Speed Cards with Real Sparklines -->
  <g transform="translate(40, 84)">
    <rect width="345" height="142" rx="12" fill="#0f172a" fill-opacity="0.86" stroke="#1e293b" stroke-width="1"/>
    <text x="20" y="27" font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="11" font-weight="700" fill="#00d9f5" letter-spacing="1.2">↓ DOWNLOAD VELOCITY</text>
    <text x="20" y="76" font-family="monospace" font-size="34" font-weight="800" fill="url(#downGrad)">{down_mbps:.1}<tspan font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="14" font-weight="600" fill="#94a3b8" dx="6">Mbps</tspan></text>
    <path d="{down_area}" fill="#00f5a0" fill-opacity="0.14"/>
    <path d="{down_line}" fill="none" stroke="url(#downGrad)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>
    <rect x="20" y="102" width="305" height="6" rx="3" fill="#1e293b"/>
    <rect x="20" y="102" width="{down_bar_width:.1}" height="6" rx="3" fill="url(#downGrad)"/>
    <text x="20" y="126" font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="11" fill="#94a3b8">Peak: {down_peak:.1} Mbps · Total: {down_mb:.1} MB</text>

    <g transform="translate(375, 0)">
      <rect width="345" height="142" rx="12" fill="#0f172a" fill-opacity="0.86" stroke="#1e293b" stroke-width="1"/>
      <text x="20" y="27" font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="11" font-weight="700" fill="#f72585" letter-spacing="1.2">↑ UPLOAD VELOCITY</text>
      <text x="20" y="76" font-family="monospace" font-size="34" font-weight="800" fill="url(#upGrad)">{up_mbps:.1}<tspan font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="14" font-weight="600" fill="#94a3b8" dx="6">Mbps</tspan></text>
      <path d="{up_area}" fill="#f72585" fill-opacity="0.14"/>
      <path d="{up_line}" fill="none" stroke="url(#upGrad)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>
      <rect x="20" y="102" width="305" height="6" rx="3" fill="#1e293b"/>
      <rect x="20" y="102" width="{up_bar_width:.1}" height="6" rx="3" fill="url(#upGrad)"/>
      <text x="20" y="126" font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="11" fill="#94a3b8">Peak: {up_peak:.1} Mbps · Total: {up_mb:.1} MB</text>
    </g>
  </g>

  <!-- Grid Row 2: Latency & Bufferbloat Responsiveness -->
  <g transform="translate(40, 244)">
    <rect width="345" height="122" rx="12" fill="#0f172a" fill-opacity="0.86" stroke="#1e293b" stroke-width="1"/>
    <text x="20" y="27" font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="11" font-weight="700" fill="#ffb703" letter-spacing="1.2">◎ LATENCY DYNAMICS</text>

    <text x="20" y="60" font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="13" fill="#94a3b8">Idle Ping:</text>
    <text x="115" y="60" font-family="monospace" font-size="15" font-weight="700" fill="#fbbf24">{idle_ms:.1} ms<tspan font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="11" font-weight="400" fill="#64748b" dx="8">(±{jitter:.1} ms)</tspan></text>

    <text x="20" y="92" font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="13" fill="#94a3b8">Loaded Ping:</text>
    <text x="115" y="92" font-family="monospace" font-size="15" font-weight="700" fill="#38bdf8">{working_ms:.1} ms<tspan font-size="11" font-weight="700" fill="{grade_color}" dx="8">+{delta_ms:.1} ms</tspan></text>

    <g transform="translate(375, 0)">
      <rect width="345" height="122" rx="12" fill="#0f172a" fill-opacity="0.86" stroke="#1e293b" stroke-width="1"/>
      <text x="20" y="27" font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="11" font-weight="700" fill="#00f5a0" letter-spacing="1.2">◆ BUFFERBLOAT RESPONSIVENESS</text>

      <text x="20" y="75" font-family="monospace" font-size="30" font-weight="800" fill="#00f5a0">{rpm}<tspan font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="13" font-weight="600" fill="#94a3b8" dx="6">RPM</tspan></text>

      <rect x="205" y="45" width="120" height="32" rx="6" fill="{grade_bg}"/>
      <text x="265" y="66" font-family="monospace" font-size="15" font-weight="800" fill="{grade_color}" text-anchor="middle">GRADE {grade}</text>
      <text x="20" y="104" font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="11" font-weight="600" fill="{grade_color}">{rating_label}</text>
    </g>
  </g>

  <!-- Topology & Kernel Footer -->
  <g transform="translate(40, 386)">
    <rect width="720" height="78" rx="10" fill="#0f172a" fill-opacity="0.86" stroke="#1e293b" stroke-width="1"/>
    <text x="20" y="28" font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="12" fill="#94a3b8">Client: <tspan font-family="monospace" font-weight="700" fill="#f1f5f9">{client_ip}</tspan> ({location})</text>
    <text x="20" y="52" font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif" font-size="12" fill="#94a3b8">Edge: <tspan font-family="monospace" font-weight="700" fill="#00f5a0">{colo_label}</tspan> · Interface: <tspan font-family="monospace" fill="#f1f5f9">{iface}</tspan> ({iface_type}){ktcp_snippet}</text>
    <text x="700" y="28" font-family="monospace" font-size="11" fill="#64748b" text-anchor="end">Connect: {cold_ms:.1}ms · Peak RSS: {rss_mb:.1}MB</text>
  </g>

  {audit_section}
</svg>
"###,
        total_height = total_height,
        version = version,
        mode = mode_str,
        target_host = target_host,
        down_mbps = report.download.mbps,
        down_peak = report.download.peak_mbps,
        down_mb = report.download.total_bytes as f64 / (1024.0 * 1024.0),
        down_line = down_line,
        down_area = down_area,
        down_bar_width = ((report.download.mbps
            / report.download.peak_mbps.max(report.download.mbps).max(1.0))
            * 305.0)
            .clamp(5.0, 305.0),
        up_mbps = report.upload.mbps,
        up_peak = report.upload.peak_mbps,
        up_mb = report.upload.total_bytes as f64 / (1024.0 * 1024.0),
        up_line = up_line,
        up_area = up_area,
        up_bar_width = ((report.upload.mbps
            / report.upload.peak_mbps.max(report.upload.mbps).max(1.0))
            * 305.0)
            .clamp(5.0, 305.0),
        idle_ms = report.idle_latency.median_ms,
        jitter = report.idle_latency.jitter_ms,
        working_ms = report.responsiveness.working_rtt_ms,
        delta_ms = report.responsiveness.delta_ms,
        rpm = report.responsiveness.rpm,
        grade = grade,
        grade_color = grade_color,
        grade_bg = grade_bg,
        rating_label = rating_label,
        client_ip = client_ip,
        location = location,
        colo_label = colo_label,
        iface = iface,
        iface_type = iface_type,
        ktcp_snippet = escape_xml(&ktcp_snippet),
        cold_ms = report.resources.cold_start_ms,
        rss_mb = report.resources.peak_rss_mb,
        audit_section = audit_section,
    )
}
