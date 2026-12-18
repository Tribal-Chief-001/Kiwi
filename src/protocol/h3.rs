use crate::metrics::EdgeTelemetry;
use crate::protocol::dns::DnsCandidates;
use crate::protocol::telemetry::parse_edge_telemetry;
use crate::protocol::{PROBE_TIMEOUT, ProbePendingGuard, USER_AGENT};
use bytes::{Buf, Bytes};
use http::{Method, Request};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

static SHARED_QUIC_CONFIG: LazyLock<Result<quinn::ClientConfig, String>> = LazyLock::new(|| {
    let mut root_store = rustls::RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    let mut tls_config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .expect("ring TLS protocol versions")
    .with_root_certificates(root_store)
    .with_no_client_auth();
    tls_config.alpn_protocols = vec![b"h3".to_vec()];

    let quic_crypto = quinn::crypto::rustls::QuicClientConfig::try_from(tls_config)
        .map_err(|e| format!("{:?}", e))?;
    let mut client_config = quinn::ClientConfig::new(Arc::new(quic_crypto));

    let mut transport = quinn::TransportConfig::default();
    transport.max_idle_timeout(Some(Duration::from_secs(10).try_into().unwrap()));
    transport.initial_rtt(Duration::from_millis(50));
    client_config.transport_config(Arc::new(transport));
    Ok(client_config)
});

/// Represents an established HTTP/3 client multiplexer over Quinn QUIC transport.
#[derive(Clone)]
pub struct H3Client {
    pub send_request: h3::client::SendRequest<h3_quinn::OpenStreams, Bytes>,
    pub host: String,
    pub peer_addr: SocketAddr,
}

impl H3Client {
    /// Connects to host via HTTP/3 QUIC over UDP with IPv6->IPv4 candidate fallback.
    pub async fn connect(host: &str, candidates: &DnsCandidates) -> Result<Self, std::io::Error> {
        Self::connect_with_iface(host, candidates, None).await
    }

    /// Connects to host via HTTP/3 QUIC with optional interface binding and Happy Eyeballs IPv6->IPv4 fallback.
    pub async fn connect_with_iface(
        host: &str,
        candidates: &DnsCandidates,
        specified_iface: Option<&str>,
    ) -> Result<Self, std::io::Error> {
        let client_config = match &*SHARED_QUIC_CONFIG {
            Ok(cfg) => cfg.clone(),
            Err(e) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("QUIC TLS config error: {}", e),
                ));
            }
        };

        let mut ordered_addrs: Vec<SocketAddr> = Vec::new();
        ordered_addrs.extend(candidates.ipv6.iter().copied());
        ordered_addrs.extend(candidates.ipv4.iter().copied());

        if ordered_addrs.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "No IP address candidates found for QUIC connection",
            ));
        }

        let has_both = !candidates.ipv6.is_empty() && !candidates.ipv4.is_empty();
        let mut last_err: Option<std::io::Error> = None;

        for peer_addr in ordered_addrs {
            // If both v6 and v4 exist, give IPv6 2.0s before failing over to IPv4 QUIC
            let attempt_timeout = if has_both && peer_addr.is_ipv6() {
                Duration::from_secs(2)
            } else {
                Duration::from_secs(4)
            };

            match Self::connect_single_addr(
                host,
                peer_addr,
                client_config.clone(),
                specified_iface,
                attempt_timeout,
            )
            .await
            {
                Ok(client) => return Ok(client),
                Err(e) => last_err = Some(e),
            }
        }

        Err(last_err.unwrap_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::ConnectionRefused,
                "All HTTP/3 QUIC address candidates failed",
            )
        }))
    }

    async fn connect_single_addr(
        host: &str,
        peer_addr: SocketAddr,
        client_config: quinn::ClientConfig,
        specified_iface: Option<&str>,
        handshake_timeout: Duration,
    ) -> Result<Self, std::io::Error> {
        let bind_addr: SocketAddr = if peer_addr.is_ipv6() {
            "[::]:0".parse().unwrap()
        } else {
            "0.0.0.0:0".parse().unwrap()
        };

        let mut endpoint = if let Some(iface) = specified_iface {
            let domain = if peer_addr.is_ipv6() {
                socket2::Domain::IPV6
            } else {
                socket2::Domain::IPV4
            };
            let udp_sock =
                socket2::Socket::new(domain, socket2::Type::DGRAM, Some(socket2::Protocol::UDP))?;
            crate::platform::bind_socket_to_interface(&udp_sock, iface, peer_addr.is_ipv6())?;
            udp_sock.set_nonblocking(true)?;
            udp_sock.bind(&socket2::SockAddr::from(bind_addr))?;
            let std_udp: std::net::UdpSocket = udp_sock.into();
            quinn::Endpoint::new(
                quinn::EndpointConfig::default(),
                None,
                std_udp,
                Arc::new(quinn::TokioRuntime),
            )?
        } else {
            quinn::Endpoint::client(bind_addr)?
        };
        endpoint.set_default_client_config(client_config);

        let connecting = endpoint.connect(peer_addr, host).map_err(|e| {
            std::io::Error::new(
                std::io::ErrorKind::ConnectionRefused,
                format!("QUIC connection dispatch error: {:?}", e),
            )
        })?;

        let quinn_conn = tokio::time::timeout(handshake_timeout, connecting)
            .await
            .map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    format!(
                        "QUIC handshake timed out after {}ms",
                        handshake_timeout.as_millis()
                    ),
                )
            })?
            .map_err(|e| {
                std::io::Error::new(
                    std::io::ErrorKind::ConnectionRefused,
                    format!("QUIC handshake failed: {:?}", e),
                )
            })?;

        let h3_conn = h3_quinn::Connection::new(quinn_conn);
        let (mut driver, send_request) = h3::client::new(h3_conn).await.map_err(|e| {
            std::io::Error::new(
                std::io::ErrorKind::ConnectionAborted,
                format!("HTTP/3 setup failed: {:?}", e),
            )
        })?;

        tokio::spawn(async move {
            let _ = driver.wait_idle().await;
        });

        Ok(H3Client {
            send_request,
            host: host.to_string(),
            peer_addr,
        })
    }

    /// Dispatch a single in-band latency probe to measure RTT over HTTP/3
    pub async fn dispatch_probe(
        &mut self,
        probe_pending: &AtomicBool,
    ) -> Result<(f64, Option<EdgeTelemetry>), std::io::Error> {
        tokio::time::timeout(PROBE_TIMEOUT, self.dispatch_probe_inner(probe_pending))
            .await
            .map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "HTTP/3 probe request timed out under severe network latency/loss",
                )
            })?
    }

    async fn dispatch_probe_inner(
        &mut self,
        probe_pending: &AtomicBool,
    ) -> Result<(f64, Option<EdgeTelemetry>), std::io::Error> {
        let guard = ProbePendingGuard::activate(probe_pending);
        tokio::task::yield_now().await;

        let path = crate::protocol::download_path(&self.host, 0);
        let req = Request::builder()
            .method(Method::GET)
            .uri(format!("https://{}{}", self.host, path))
            .header("User-Agent", USER_AGENT)
            .header("Accept", "*/*")
            .body(())
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;

        let start = Instant::now();
        let mut stream = self.send_request.send_request(req).await.map_err(|e| {
            std::io::Error::new(std::io::ErrorKind::ConnectionReset, format!("{:?}", e))
        })?;
        let _ = stream.finish().await;

        drop(guard);

        let resp = stream
            .recv_response()
            .await
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::TimedOut, format!("{:?}", e)))?;

        let status = resp.status();
        let telemetry = parse_edge_telemetry(resp.headers());

        while let Ok(Some(mut chunk)) = stream.recv_data().await {
            let _ = chunk.remaining();
            chunk.advance(chunk.remaining());
        }

        if !status.is_success() {
            return Err(std::io::Error::other(format!(
                "HTTP/3 probe failed with HTTP status {}",
                status
            )));
        }

        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
        Ok((elapsed_ms, Some(telemetry)))
    }

    /// Run bulk download stream over HTTP/3 QUIC
    pub async fn run_download_stream(
        mut send_request: h3::client::SendRequest<h3_quinn::OpenStreams, Bytes>,
        host: String,
        bytes_to_fetch: u64,
        total_counter: Arc<AtomicU64>,
        stop_signal: Arc<AtomicBool>,
        probe_pending: Arc<AtomicBool>,
    ) -> Result<Option<EdgeTelemetry>, std::io::Error> {
        let mut telemetry = None;
        let mut current_chunk_bytes = bytes_to_fetch.min(1_000_000);

        while !stop_signal.load(Ordering::Relaxed) {
            let req_start = Instant::now();
            let path = crate::protocol::download_path(&host, current_chunk_bytes);
            let req = Request::builder()
                .method(Method::GET)
                .uri(format!("https://{}{}", host, path))
                .header("User-Agent", USER_AGENT)
                .header("Accept", "*/*")
                .body(())
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;

            let mut stream = match send_request.send_request(req).await {
                Ok(s) => s,
                Err(_) => break,
            };
            let _ = stream.finish().await;

            let resp = match stream.recv_response().await {
                Ok(r) => r,
                Err(_) => break,
            };

            let status = resp.status();
            let is_success = status.is_success();

            if status == http::StatusCode::TOO_MANY_REQUESTS {
                current_chunk_bytes = (current_chunk_bytes / 2).max(250_000);
                tokio::time::sleep(Duration::from_millis(100)).await;
            } else if !is_success {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }

            if telemetry.is_none() && is_success {
                telemetry = Some(parse_edge_telemetry(resp.headers()));
            }

            let mut local_batch: u64 = 0;

            while let Ok(Some(mut chunk)) = stream.recv_data().await {
                if stop_signal.load(Ordering::Relaxed) {
                    break;
                }
                let len = chunk.remaining();
                chunk.advance(len);

                if is_success {
                    local_batch += len as u64;
                    if local_batch >= 16384 {
                        total_counter.fetch_add(local_batch, Ordering::Relaxed);
                        local_batch = 0;
                    }

                    if probe_pending.load(Ordering::Relaxed) {
                        if local_batch > 0 {
                            total_counter.fetch_add(local_batch, Ordering::Relaxed);
                            local_batch = 0;
                        }
                        tokio::task::yield_now().await;
                    }
                }
            }

            if local_batch > 0 {
                total_counter.fetch_add(local_batch, Ordering::Relaxed);
            }

            // Rapid ramp up for high capacity pipes
            let elapsed_chunk = req_start.elapsed();
            if is_success && elapsed_chunk < Duration::from_millis(300) {
                current_chunk_bytes = (current_chunk_bytes * 2).min(bytes_to_fetch);
            }
        }

        Ok(telemetry)
    }

    /// Run bulk upload stream over HTTP/3 QUIC with adaptive sizing and server-ACK byte accounting
    pub async fn run_upload_stream(
        mut send_request: h3::client::SendRequest<h3_quinn::OpenStreams, Bytes>,
        host: String,
        total_counter: Arc<AtomicU64>,
        stop_signal: Arc<AtomicBool>,
        probe_pending: Arc<AtomicBool>,
    ) -> Result<Option<EdgeTelemetry>, std::io::Error> {
        let mut telemetry = None;
        let upload_chunk_slice = crate::protocol::h2::UPLOAD_BUFFER.clone();
        let chunk_size = 65536;
        let mut req_size: usize = 262_144;

        while !stop_signal.load(Ordering::Relaxed) {
            let req_start = Instant::now();
            let path = crate::protocol::upload_path(&host);
            let req = Request::builder()
                .method(Method::POST)
                .uri(format!("https://{}{}", host, path))
                .header("User-Agent", USER_AGENT)
                .header("Content-Type", "application/octet-stream")
                .body(())
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;

            let mut stream = match send_request.send_request(req).await {
                Ok(s) => s,
                Err(_) => break,
            };

            let mut sent = 0usize;

            while !stop_signal.load(Ordering::Relaxed) && sent < req_size {
                let buf_offset = sent % upload_chunk_slice.len();
                let to_send = (req_size - sent)
                    .min(upload_chunk_slice.len() - buf_offset)
                    .min(chunk_size);
                let sub_slice = upload_chunk_slice.slice(buf_offset..buf_offset + to_send);
                if stream.send_data(sub_slice).await.is_err() {
                    break;
                }
                sent += to_send;

                if probe_pending.load(Ordering::Relaxed) {
                    tokio::task::yield_now().await;
                }
            }

            let _ = stream.finish().await;

            if sent < req_size {
                break;
            }

            if let Ok(resp) = stream.recv_response().await {
                let status = resp.status();
                if status == http::StatusCode::TOO_MANY_REQUESTS {
                    req_size = (req_size / 2).max(65_536);
                    tokio::time::sleep(Duration::from_millis(100)).await;
                } else if status.is_success() {
                    total_counter.fetch_add(req_size as u64, Ordering::Relaxed);
                    if telemetry.is_none() {
                        telemetry = Some(parse_edge_telemetry(resp.headers()));
                    }
                    if req_start.elapsed() < Duration::from_millis(250) {
                        req_size = (req_size * 2).min(2_097_152);
                    }
                } else {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                while let Ok(Some(mut chunk)) = stream.recv_data().await {
                    let rem = chunk.remaining();
                    chunk.advance(rem);
                }
            } else {
                break;
            }
        }

        Ok(telemetry)
    }
}
