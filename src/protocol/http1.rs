use crate::metrics::EdgeTelemetry;
use crate::protocol::telemetry::parse_edge_telemetry;
use crate::protocol::{PROBE_TIMEOUT, ProbePendingGuard, USER_AGENT};
use http::HeaderMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::protocol::AnyStream;
use crate::protocol::stream::{SharedFd, TrackedStream};

const MAX_HEADER_BYTES: usize = 65536;
const MAX_LINE_BYTES: usize = 8192;

#[derive(Debug, Clone)]
pub struct HttpResponseMeta {
    pub status_code: u16,
    pub headers: HeaderMap,
    pub content_length: Option<u64>,
    pub is_chunked: bool,
    pub connection_close: bool,
}

pub struct Http1Client {
    pub stream: TrackedStream,
    pub host: String,
    pub read_buf: Vec<u8>,
    pub raw_fd: Option<i32>,
    pub fd_slot: SharedFd,
}

impl Http1Client {
    pub fn new(stream: AnyStream, host: String) -> Self {
        let raw_fd = stream.raw_fd();
        let tracked = TrackedStream::new(stream);
        let fd_slot = tracked.fd_slot();
        Http1Client {
            stream: tracked,
            host,
            read_buf: Vec::with_capacity(4096),
            raw_fd,
            fd_slot,
        }
    }

    /// Dispatch a single probe to measure RTT over HTTP/1.1 keep-alive connection
    pub async fn dispatch_probe(
        &mut self,
        probe_pending: &AtomicBool,
    ) -> Result<(f64, Option<EdgeTelemetry>), std::io::Error> {
        tokio::time::timeout(PROBE_TIMEOUT, self.dispatch_probe_inner(probe_pending))
            .await
            .map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "HTTP/1.1 probe request timed out under severe network latency/loss",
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
        let req = format!(
            "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: {}\r\nAccept: */*\r\nConnection: keep-alive\r\n\r\n",
            path, self.host, USER_AGENT
        );

        let start = Instant::now();
        self.stream.write_all(req.as_bytes()).await?;
        self.stream.flush().await?;

        // Probe placed on wire; release yield
        drop(guard);

        let meta = self.read_response_headers().await?;
        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;

        let telemetry = parse_edge_telemetry(&meta.headers);

        // Always drain response body cleanly to preserve keep-alive framing
        self.drain_body(meta.is_chunked, meta.content_length)
            .await?;

        if meta.status_code < 200 || meta.status_code >= 300 {
            return Err(std::io::Error::other(format!(
                "HTTP/1.1 probe failed with HTTP status {}",
                meta.status_code
            )));
        }

        Ok((elapsed_ms, Some(telemetry)))
    }

    /// Run bulk download stream supporting both Content-Length and Chunked Transfer Encoding
    pub async fn run_download_stream(
        mut self,
        bytes_per_req: u64,
        total_counter: Arc<AtomicU64>,
        stop_signal: Arc<AtomicBool>,
        probe_pending: Arc<AtomicBool>,
    ) -> Result<Option<EdgeTelemetry>, std::io::Error> {
        let mut telemetry = None;
        let mut sink = [0u8; 16384];

        // Adaptive chunk sizing: start with 1MB to prevent pipe-stall on lossy/high-RTT links,
        // ramp up smoothly to bytes_per_req on high-bandwidth links.
        let mut current_chunk_bytes = bytes_per_req.min(1_000_000);

        while !stop_signal.load(Ordering::Relaxed) {
            let path = crate::protocol::download_path(&self.host, current_chunk_bytes);
            let req_start = Instant::now();
            let req = format!(
                "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: {}\r\nAccept: */*\r\nConnection: keep-alive\r\n\r\n",
                path, self.host, USER_AGENT
            );

            if self.stream.write_all(req.as_bytes()).await.is_err() {
                break;
            }
            if self.stream.flush().await.is_err() {
                break;
            }

            let meta = match self.read_response_headers().await {
                Ok(res) => res,
                Err(_) => break,
            };

            let is_success = meta.status_code >= 200 && meta.status_code < 300;

            if meta.status_code == 429 {
                // Rate limited: back off and reduce chunk size
                current_chunk_bytes = (current_chunk_bytes / 2).max(250_000);
                if self
                    .drain_body(meta.is_chunked, meta.content_length)
                    .await
                    .is_err()
                {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                if meta.connection_close {
                    break;
                }
                continue;
            }

            if !is_success {
                // Server error / unexpected status: back off slightly and drain body
                if self
                    .drain_body(meta.is_chunked, meta.content_length)
                    .await
                    .is_err()
                {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                if meta.connection_close {
                    break;
                }
                continue;
            }

            if telemetry.is_none() {
                telemetry = Some(parse_edge_telemetry(&meta.headers));
            }

            let mut local_batch: u64 = 0;

            if meta.is_chunked {
                // Decode Chunked Transfer Encoding
                let mut stream_broken = false;
                loop {
                    if stop_signal.load(Ordering::Relaxed) {
                        stream_broken = true;
                        break;
                    }
                    let chunk_size = match self.read_chunk_size().await {
                        Ok(sz) => sz,
                        Err(_) => {
                            stream_broken = true;
                            break;
                        }
                    };
                    if chunk_size == 0 {
                        // Read trailing CRLF and optional trailers
                        if self.drain_chunked_trailers().await.is_err() {
                            stream_broken = true;
                        }
                        break;
                    }

                    let mut remaining = chunk_size as u64;
                    // Drain chunk payload
                    if !self.read_buf.is_empty() {
                        let buffered = self.read_buf.len() as u64;
                        let take = buffered.min(remaining);
                        remaining -= take;
                        local_batch += take;
                        self.read_buf.drain(..take as usize);
                    }

                    while remaining > 0 && !stop_signal.load(Ordering::Relaxed) {
                        let to_read = remaining.min(sink.len() as u64) as usize;
                        let n = match self.stream.read(&mut sink[..to_read]).await {
                            Ok(0) | Err(_) => {
                                stream_broken = true;
                                break;
                            }
                            Ok(n) => n,
                        };
                        remaining -= n as u64;
                        local_batch += n as u64;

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

                    if local_batch > 0 {
                        total_counter.fetch_add(local_batch, Ordering::Relaxed);
                        local_batch = 0;
                    }

                    if remaining > 0 || stream_broken {
                        stream_broken = true;
                        break;
                    }

                    // Read chunk trailing CRLF
                    if self.read_exact_bytes(2).await.is_err() {
                        stream_broken = true;
                        break;
                    }
                }

                if local_batch > 0 {
                    total_counter.fetch_add(local_batch, Ordering::Relaxed);
                    local_batch = 0;
                }

                if stream_broken || meta.connection_close {
                    break;
                }
            } else if let Some(mut remaining) = meta.content_length {
                // Fixed Content-Length
                if !self.read_buf.is_empty() {
                    let buffered = self.read_buf.len() as u64;
                    let take = buffered.min(remaining);
                    remaining -= take;
                    local_batch += take;
                    self.read_buf.drain(..take as usize);
                }

                while remaining > 0 && !stop_signal.load(Ordering::Relaxed) {
                    let to_read = remaining.min(sink.len() as u64) as usize;
                    let n = match self.stream.read(&mut sink[..to_read]).await {
                        Ok(0) => break, // EOF
                        Ok(n) => n,
                        Err(_) => break,
                    };

                    remaining -= n as u64;
                    local_batch += n as u64;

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

                if local_batch > 0 {
                    total_counter.fetch_add(local_batch, Ordering::Relaxed);
                    local_batch = 0;
                }

                if remaining > 0 || meta.connection_close {
                    // Stopped before consuming whole body, break keep-alive
                    break;
                }
            } else {
                // Undefined Content-Length and not chunked: read until EOF or stop
                while !stop_signal.load(Ordering::Relaxed) {
                    let n = match self.stream.read(&mut sink).await {
                        Ok(0) => break,
                        Ok(n) => n,
                        Err(_) => break,
                    };
                    local_batch += n as u64;
                    if local_batch >= 16384 {
                        total_counter.fetch_add(local_batch, Ordering::Relaxed);
                        local_batch = 0;
                    }
                }
                if local_batch > 0 {
                    total_counter.fetch_add(local_batch, Ordering::Relaxed);
                }
                break;
            }

            if local_batch > 0 {
                total_counter.fetch_add(local_batch, Ordering::Relaxed);
            }

            // Rapid ramp up for high capacity connections
            let elapsed_chunk = req_start.elapsed();
            if is_success && elapsed_chunk < Duration::from_millis(300) {
                current_chunk_bytes = (current_chunk_bytes * 2).min(bytes_per_req);
            }
        }

        Ok(telemetry)
    }

    /// Run bulk upload stream posting pre-seeded static slices with adaptive sizing and server-ACK byte accounting.
    pub async fn run_upload_stream(
        mut self,
        total_counter: Arc<AtomicU64>,
        stop_signal: Arc<AtomicBool>,
        probe_pending: Arc<AtomicBool>,
    ) -> Result<Option<EdgeTelemetry>, std::io::Error> {
        let mut telemetry = None;
        let upload_data = &crate::protocol::h2::UPLOAD_BUFFER;
        // Adaptive upload chunk: start at 128 KB for lossy links, scale up to 2 MB on fast pipes
        // so high-BDP HTTP/1.1 keep-alive uploads are not RTT stop-and-wait bottlenecked.
        let mut req_size: usize = 131_072;
        let write_slice_size = 32768;

        let path = crate::protocol::upload_path(&self.host);
        while !stop_signal.load(Ordering::Relaxed) {
            let req_start = Instant::now();
            let req_header = format!(
                "POST {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: {}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
                path, self.host, USER_AGENT, req_size
            );

            if self.stream.write_all(req_header.as_bytes()).await.is_err() {
                break;
            }

            let mut sent = 0usize;
            while sent < req_size && !stop_signal.load(Ordering::Relaxed) {
                let buf_offset = sent % upload_data.len();
                let to_write = (req_size - sent)
                    .min(upload_data.len() - buf_offset)
                    .min(write_slice_size);
                let slice = &upload_data[buf_offset..buf_offset + to_write];

                if self.stream.write_all(slice).await.is_err() {
                    break;
                }
                sent += to_write;

                if probe_pending.load(Ordering::Relaxed) {
                    tokio::task::yield_now().await;
                }
            }

            let _ = self.stream.flush().await;

            if sent < req_size {
                // Cancelled before completing Content-Length: drop socket cleanly without falsely counting buffered bytes
                break;
            }

            let meta = match self.read_response_headers().await {
                Ok(res) => res,
                Err(_) => break,
            };

            let is_success = meta.status_code >= 200 && meta.status_code < 300;

            if meta.status_code == 429 {
                req_size = (req_size / 2).max(65_536);
                let _ = self.drain_body(meta.is_chunked, meta.content_length).await;
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                if meta.connection_close {
                    break;
                }
                continue;
            }

            if !is_success {
                let _ = self.drain_body(meta.is_chunked, meta.content_length).await;
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                if meta.connection_close {
                    break;
                }
                continue;
            }

            // Server confirmed 2xx receipt of full POST payload — commit bytes accurately
            total_counter.fetch_add(req_size as u64, Ordering::Relaxed);

            if telemetry.is_none() {
                telemetry = Some(parse_edge_telemetry(&meta.headers));
            }

            // Drain upload response body
            if self
                .drain_body(meta.is_chunked, meta.content_length)
                .await
                .is_err()
                || meta.connection_close
            {
                break;
            }

            // Ramp up POST size on fast links to saturate pipe
            if req_start.elapsed() < Duration::from_millis(250) {
                req_size = (req_size * 2).min(2_097_152);
            }
        }

        Ok(telemetry)
    }

    /// Read HTTP/1.1 response header block until \r\n\r\n with size cap and strict status validation
    pub async fn read_response_headers(&mut self) -> Result<HttpResponseMeta, std::io::Error> {
        let mut buf = [0u8; 1024];
        let mut header_bytes = Vec::with_capacity(2048);

        // If leftover in read_buf, drain it
        if !self.read_buf.is_empty() {
            header_bytes.extend_from_slice(&self.read_buf);
            self.read_buf.clear();
        }

        let delimiter = b"\r\n\r\n";
        let mut split_pos = None;
        let mut scan_from = 0usize;

        while split_pos.is_none() {
            let search_slice = &header_bytes[scan_from..];
            if let Some(rel_pos) = search_slice.windows(4).position(|w| w == delimiter) {
                split_pos = Some(scan_from + rel_pos);
                break;
            }
            if header_bytes.len() > MAX_HEADER_BYTES {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "HTTP response header block exceeded 64KB cap",
                ));
            }
            scan_from = header_bytes.len().saturating_sub(3);

            let n = self.stream.read(&mut buf).await?;
            if n == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "EOF while reading HTTP response headers",
                ));
            }
            header_bytes.extend_from_slice(&buf[..n]);
        }

        let pos = split_pos.unwrap();
        let header_slice = &header_bytes[..pos];
        let body_start = pos + 4;

        // Save any leftover body bytes into read_buf
        if body_start < header_bytes.len() {
            self.read_buf.extend_from_slice(&header_bytes[body_start..]);
        }

        let header_text = std::str::from_utf8(header_slice)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

        let status_line = header_text
            .lines()
            .find(|l| !l.trim().is_empty())
            .ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "Empty HTTP response status line",
                )
            })?;

        let mut parts = status_line.split_whitespace();
        let version = parts.next().unwrap_or("");
        let status_str = parts.next().unwrap_or("");
        let status_code: u16 = if version.starts_with("HTTP/") && status_str.len() == 3 {
            status_str.parse().map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("Malformed HTTP status code in line: {}", status_line),
                )
            })?
        } else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Malformed HTTP status line: {}", status_line),
            ));
        };

        let mut headers = HeaderMap::new();
        let mut content_length = None;
        let mut is_chunked = false;
        let mut connection_close = false;

        let after_status = header_text
            .lines()
            .skip_while(|l| l.trim().is_empty())
            .skip(1);

        for line in after_status {
            if let Some((k, v)) = line.split_once(':') {
                let key = k.trim();
                let val = v.trim();

                if key.eq_ignore_ascii_case("content-length") {
                    content_length = val.parse().ok();
                } else if key.eq_ignore_ascii_case("transfer-encoding")
                    && val.to_lowercase().contains("chunked")
                {
                    is_chunked = true;
                } else if key.eq_ignore_ascii_case("connection")
                    && val.to_lowercase().contains("close")
                {
                    connection_close = true;
                }

                if let (Ok(h_key), Ok(h_val)) = (
                    http::header::HeaderName::from_bytes(key.as_bytes()),
                    http::HeaderValue::from_str(val),
                ) {
                    headers.append(h_key, h_val);
                }
            }
        }

        Ok(HttpResponseMeta {
            status_code,
            headers,
            content_length,
            is_chunked,
            connection_close,
        })
    }

    async fn fill_buf_until_crlf(&mut self) -> Result<usize, std::io::Error> {
        let mut temp = [0u8; 512];
        let mut scan_from = 0usize;
        loop {
            let slice = &self.read_buf[scan_from..];
            if let Some(rel) = slice.windows(2).position(|w| w == b"\r\n") {
                return Ok(scan_from + rel);
            }
            if self.read_buf.len() > MAX_LINE_BYTES {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "Chunked header line exceeded 8KB cap",
                ));
            }
            scan_from = self.read_buf.len().saturating_sub(1);
            let n = self.stream.read(&mut temp).await?;
            if n == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "EOF while searching for CRLF in chunked stream",
                ));
            }
            self.read_buf.extend_from_slice(&temp[..n]);
        }
    }

    async fn read_chunk_size(&mut self) -> Result<usize, std::io::Error> {
        let pos = self.fill_buf_until_crlf().await?;
        let line_bytes: Vec<u8> = self.read_buf.drain(..pos + 2).collect();
        let line_str = std::str::from_utf8(&line_bytes[..pos])
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let hex_part = line_str.split(';').next().unwrap_or("").trim();
        usize::from_str_radix(hex_part, 16)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }

    async fn read_exact_bytes(&mut self, mut count: usize) -> Result<Vec<u8>, std::io::Error> {
        let mut out = Vec::with_capacity(count);
        if !self.read_buf.is_empty() {
            let take = self.read_buf.len().min(count);
            out.extend(self.read_buf.drain(..take));
            count -= take;
        }
        let mut temp = [0u8; 512];
        while count > 0 {
            let to_read = count.min(temp.len());
            let n = self.stream.read(&mut temp[..to_read]).await?;
            if n == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "EOF while reading exact bytes",
                ));
            }
            out.extend_from_slice(&temp[..n]);
            count -= n;
        }
        Ok(out)
    }

    async fn drain_exact_to_sink(&mut self, mut count: u64) -> Result<(), std::io::Error> {
        if !self.read_buf.is_empty() {
            let take = (self.read_buf.len() as u64).min(count);
            count -= take;
            self.read_buf.drain(..take as usize);
        }
        let mut sink = [0u8; 4096];
        while count > 0 {
            let to_read = count.min(sink.len() as u64) as usize;
            let n = self.stream.read(&mut sink[..to_read]).await?;
            if n == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "EOF while draining exact bytes",
                ));
            }
            count -= n as u64;
        }
        Ok(())
    }

    async fn drain_chunked_trailers(&mut self) -> Result<(), std::io::Error> {
        loop {
            let pos = self.fill_buf_until_crlf().await?;
            self.read_buf.drain(..pos + 2);
            if pos == 0 {
                // Empty CRLF line marks the end of trailer-section
                break;
            }
        }
        Ok(())
    }

    async fn drain_body(
        &mut self,
        is_chunked: bool,
        content_length: Option<u64>,
    ) -> Result<(), std::io::Error> {
        if is_chunked {
            loop {
                let sz = self.read_chunk_size().await?;
                if sz == 0 {
                    self.drain_chunked_trailers().await?;
                    break;
                }
                self.drain_exact_to_sink(sz as u64).await?;
                self.drain_exact_to_sink(2).await?; // Trailing CRLF
            }
        } else if let Some(remaining) = content_length {
            self.drain_exact_to_sink(remaining).await?;
        }
        Ok(())
    }
}
