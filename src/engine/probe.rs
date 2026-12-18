use crate::metrics::{EdgeTelemetry, KernelTcpInfo, LatencyStats};
use crate::protocol::dns::DnsCandidates;
use crate::protocol::h2::H2Client;
use crate::protocol::h3::H3Client;
use crate::protocol::happy_eyeballs::connect_happy_eyeballs_ext;
use crate::protocol::http1::Http1Client;
use crate::protocol::stream::{SharedFd, read_tcp_info_from_shared};
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use tokio::time::sleep;

pub enum ClientHandle {
    H2(H2Client),
    Http1(Box<Http1Client>),
    H3(H3Client),
}

impl ClientHandle {
    pub async fn dispatch_probe(
        &mut self,
        probe_pending: &AtomicBool,
    ) -> Result<(f64, Option<EdgeTelemetry>), std::io::Error> {
        match self {
            ClientHandle::H2(h2) => h2.dispatch_probe(probe_pending).await,
            ClientHandle::Http1(h1) => h1.dispatch_probe(probe_pending).await,
            ClientHandle::H3(h3) => h3.dispatch_probe(probe_pending).await,
        }
    }

    pub fn raw_fd(&self) -> Option<i32> {
        match self {
            ClientHandle::H2(h2) => h2.fd_slot.lock().ok().and_then(|g| *g),
            ClientHandle::Http1(h1) => h1.fd_slot.lock().ok().and_then(|g| *g),
            ClientHandle::H3(_) => None,
        }
    }

    pub fn fd_slot(&self) -> Option<SharedFd> {
        match self {
            ClientHandle::H2(h2) => Some(h2.fd_slot.clone()),
            ClientHandle::Http1(h1) => Some(h1.fd_slot.clone()),
            ClientHandle::H3(_) => None,
        }
    }

    pub fn read_kernel_tcp_info(&self) -> Option<KernelTcpInfo> {
        self.fd_slot()
            .and_then(|slot| read_tcp_info_from_shared(&slot))
    }
}

/// Run baseline unloaded idle latency test via sequential micro-queries.
pub async fn run_idle_latency_test(
    client: &mut ClientHandle,
    probe_count: usize,
    probe_pending: &AtomicBool,
    host: &str,
    candidates: &DnsCandidates,
    specified_iface: Option<&str>,
) -> (LatencyStats, Option<EdgeTelemetry>) {
    let port = candidates
        .ipv4
        .first()
        .or_else(|| candidates.ipv6.first())
        .map(|s| s.port())
        .unwrap_or(443);
    let plain_http = port != 443 && port != 8443;
    run_idle_latency_test_with_progress_ext(
        client,
        probe_count,
        probe_pending,
        host,
        candidates,
        specified_iface,
        plain_http,
        |_, _, _| (),
    )
    .await
}

/// Run baseline unloaded idle latency test with live per-probe progress updates.
pub async fn run_idle_latency_test_with_progress(
    client: &mut ClientHandle,
    probe_count: usize,
    probe_pending: &AtomicBool,
    host: &str,
    candidates: &DnsCandidates,
    specified_iface: Option<&str>,
    on_probe: impl FnMut(usize, f64, &Option<EdgeTelemetry>),
) -> (LatencyStats, Option<EdgeTelemetry>) {
    let port = candidates
        .ipv4
        .first()
        .or_else(|| candidates.ipv6.first())
        .map(|s| s.port())
        .unwrap_or(443);
    let plain_http = port != 443 && port != 8443;
    run_idle_latency_test_with_progress_ext(
        client,
        probe_count,
        probe_pending,
        host,
        candidates,
        specified_iface,
        plain_http,
        on_probe,
    )
    .await
}

/// Extended idle latency test accepting explicit `plain_http` flag.
#[allow(clippy::too_many_arguments)]
pub async fn run_idle_latency_test_with_progress_ext(
    client: &mut ClientHandle,
    probe_count: usize,
    probe_pending: &AtomicBool,
    host: &str,
    candidates: &DnsCandidates,
    specified_iface: Option<&str>,
    plain_http: bool,
    mut on_probe: impl FnMut(usize, f64, &Option<EdgeTelemetry>),
) -> (LatencyStats, Option<EdgeTelemetry>) {
    let mut samples = Vec::with_capacity(probe_count);
    let mut edge_telemetry: Option<EdgeTelemetry> = None;

    for i in 0..probe_count {
        match client.dispatch_probe(probe_pending).await {
            Ok((rtt_ms, telemetry)) => {
                samples.push(rtt_ms);
                if let Some(new_t) = telemetry {
                    if let Some(ref mut existing) = edge_telemetry {
                        // Enrich existing edge telemetry if a subsequent probe yields richer server-timing values
                        if existing.colo.is_empty() && !new_t.colo.is_empty() {
                            existing.colo = new_t.colo;
                        }
                        if existing.asn.is_none() && new_t.asn.is_some() {
                            existing.asn = new_t.asn;
                        }
                        if existing.city.is_empty() && !new_t.city.is_empty() {
                            existing.city = new_t.city;
                        }
                        if existing.country.is_empty() && !new_t.country.is_empty() {
                            existing.country = new_t.country;
                        }
                        if existing.client_ip.is_empty() && !new_t.client_ip.is_empty() {
                            existing.client_ip = new_t.client_ip;
                        }
                        if new_t.cf_l4_cwnd.is_some_and(|v| v > 0) {
                            existing.cf_l4_cwnd = new_t.cf_l4_cwnd;
                        }
                        if new_t.cf_l4_rtt_us.is_some_and(|v| v > 0) {
                            existing.cf_l4_rtt_us = new_t.cf_l4_rtt_us;
                        }
                        if new_t.cf_l4_min_rtt_us.is_some_and(|v| v > 0) {
                            existing.cf_l4_min_rtt_us = new_t.cf_l4_min_rtt_us;
                        }
                        if new_t.cf_l4_retrans.is_some() {
                            existing.cf_l4_retrans = new_t.cf_l4_retrans;
                        }
                    } else {
                        edge_telemetry = Some(new_t);
                    }
                }
                if let Some(kinfo) = client.read_kernel_tcp_info() {
                    let telem = edge_telemetry.get_or_insert_with(EdgeTelemetry::default);
                    telem.kernel_tcp = Some(kinfo);
                }
                on_probe(i + 1, rtt_ms, &edge_telemetry);
            }
            Err(_) => {
                // Re-establish connection so subsequent idle probes have a fresh socket.
                match client {
                    ClientHandle::H3(_) => {
                        if let Ok(h3) =
                            H3Client::connect_with_iface(host, candidates, specified_iface).await
                        {
                            *client = ClientHandle::H3(h3);
                        }
                    }
                    _ => {
                        if let Ok(conn) = connect_happy_eyeballs_ext(
                            host,
                            candidates,
                            specified_iface,
                            plain_http,
                        )
                        .await
                        {
                            let is_h2 = conn.alpn.as_deref().map(|p| p == b"h2").unwrap_or(false);
                            if is_h2 {
                                if let Ok(h2) = H2Client::new(conn.stream, host.to_string()).await {
                                    *client = ClientHandle::H2(h2);
                                }
                            } else {
                                *client = ClientHandle::Http1(Box::new(Http1Client::new(
                                    conn.stream,
                                    host.to_string(),
                                )));
                            }
                        }
                    }
                }
            }
        }
        // Micro pacing between idle probes
        sleep(Duration::from_millis(50)).await;
    }

    let stats = LatencyStats::calculate(samples, probe_count);
    (stats, edge_telemetry)
}
