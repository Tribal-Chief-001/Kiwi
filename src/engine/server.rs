use std::net::{Ipv6Addr, SocketAddr, SocketAddrV6};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;

const MAX_REQUEST_HEADER_BYTES: usize = 16384;
const MAX_CONCURRENT_CLIENTS: usize = 256;

/// Runs a high-performance hardened embedded speedtest daemon for private LAN / air-gapped benchmarking.
pub async fn run_server(port: u16) -> Result<(), Box<dyn std::error::Error>> {
    // Prefer dual-stack [::]:port if supported by OS, otherwise fall back to 0.0.0.0:port
    let (listener, bind_display) = {
        let v6_addr = SocketAddr::V6(SocketAddrV6::new(Ipv6Addr::UNSPECIFIED, port, 0, 0));
        match bind_dual_stack_or_v4(v6_addr, port).await {
            Ok((l, addr)) => (l, addr),
            Err(e) => return Err(Box::new(e)),
        }
    };

    println!(
        "🥝 KIWI DAEMON: Embedded speedtest engine running on http://{}",
        bind_display
    );
    println!("   Parity: iPerf3 / LibreSpeed private benchmark server");
    println!("   Endpoints: GET /down?bytes=N, POST /up, GET /health");
    println!("   To test: kiwi --host <this-ip> --port {} --http", port);
    println!("   (Press Ctrl+C to stop)");

    let payload = Arc::new(vec![0xAAu8; 65536]); // Pre-allocated 64KB chunk buffer
    let semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT_CLIENTS));

    loop {
        let (socket, peer_addr) = listener.accept().await?;
        let Ok(permit) = semaphore.clone().try_acquire_owned() else {
            drop(socket);
            continue;
        };
        let payload_ref = payload.clone();
        tokio::spawn(async move {
            let _permit = permit;
            let _ = handle_client(socket, peer_addr, payload_ref).await;
        });
    }
}

async fn bind_dual_stack_or_v4(
    v6_addr: SocketAddr,
    port: u16,
) -> Result<(TcpListener, SocketAddr), std::io::Error> {
    if let Ok(sock) = socket2::Socket::new(
        socket2::Domain::IPV6,
        socket2::Type::STREAM,
        Some(socket2::Protocol::TCP),
    ) {
        let _ = sock.set_only_v6(false);
        let _ = sock.set_reuse_address(true);
        if sock.set_nonblocking(true).is_ok()
            && sock.bind(&socket2::SockAddr::from(v6_addr)).is_ok()
            && sock.listen(1024).is_ok()
        {
            let std_listener: std::net::TcpListener = sock.into();
            if let Ok(listener) = TcpListener::from_std(std_listener) {
                return Ok((listener, v6_addr));
            }
        }
    }

    let v4_addr: SocketAddr = format!("0.0.0.0:{}", port).parse().unwrap();
    let listener = TcpListener::bind(v4_addr).await?;
    Ok((listener, v4_addr))
}

async fn handle_client(
    mut stream: TcpStream,
    _peer: SocketAddr,
    chunk_buffer: Arc<Vec<u8>>,
) -> Result<(), std::io::Error> {
    let _ = stream.set_nodelay(true);
    let mut read_buf = Vec::with_capacity(8192);
    let mut temp = [0u8; 4096];

    loop {
        // Accumulate HTTP headers across arbitrary TCP segments with 30s idle timeout & 16KB cap
        let (header_end, delim_len) = loop {
            if let Some(pos) = read_buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break (pos, 4usize);
            }
            if let Some(pos) = read_buf.windows(2).position(|w| w == b"\n\n") {
                break (pos, 2usize);
            }
            if read_buf.len() > MAX_REQUEST_HEADER_BYTES {
                return Ok(());
            }
            let n =
                match tokio::time::timeout(Duration::from_secs(30), stream.read(&mut temp)).await {
                    Ok(Ok(n)) if n > 0 => n,
                    _ => return Ok(()),
                };
            read_buf.extend_from_slice(&temp[..n]);
        };

        let header_str = String::from_utf8_lossy(&read_buf[..header_end]).into_owned();
        // Consume headers and delimiter while preserving any trailing body or pipelined request bytes
        read_buf.drain(..header_end + delim_len);

        let first_line = header_str.lines().next().unwrap_or("");
        let lower_headers = header_str.to_lowercase();
        let is_conn_close = lower_headers.contains("connection: close");

        if first_line.starts_with("GET /down") || first_line.starts_with("GET /__down") {
            let bytes_to_send: u64 = if let Some(query_start) = first_line.find("bytes=") {
                let rest = &first_line[query_start + 6..];
                let num_str = rest
                    .split(|c: char| !c.is_ascii_digit())
                    .next()
                    .unwrap_or("0");
                num_str
                    .parse::<u64>()
                    .unwrap_or(10_000_000)
                    .min(1_000_000_000)
            } else {
                10_000_000
            };

            let conn_hdr = if is_conn_close { "close" } else { "keep-alive" };
            let resp_header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: {}\r\nAccess-Control-Allow-Origin: *\r\n\r\n",
                bytes_to_send, conn_hdr
            );
            if stream.write_all(resp_header.as_bytes()).await.is_err() {
                break;
            }

            let mut remaining = bytes_to_send;
            let mut write_failed = false;
            while remaining > 0 {
                let to_write = (remaining as usize).min(chunk_buffer.len());
                if stream.write_all(&chunk_buffer[..to_write]).await.is_err() {
                    write_failed = true;
                    break;
                }
                remaining -= to_write as u64;
            }
            if write_failed || stream.flush().await.is_err() {
                break;
            }

            if is_conn_close {
                break;
            }
        } else if first_line.starts_with("POST /up") || first_line.starts_with("POST /__up") {
            let is_chunked = lower_headers
                .lines()
                .any(|l| l.starts_with("transfer-encoding:") && l.contains("chunked"));

            let upload_ok = if is_chunked {
                drain_chunked_request(&mut stream, &mut read_buf).await
            } else {
                let content_length: u64 = lower_headers
                    .lines()
                    .find(|l| l.starts_with("content-length:"))
                    .and_then(|l| l.split(':').nth(1))
                    .and_then(|s| s.trim().parse().ok())
                    .unwrap_or(0);
                drain_fixed_request(&mut stream, &mut read_buf, content_length).await
            };

            if !upload_ok {
                // Incomplete or aborted POST body: close socket without returning a false 200 OK
                break;
            }

            let conn_hdr = if is_conn_close { "close" } else { "keep-alive" };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: {}\r\nAccess-Control-Allow-Origin: *\r\n\r\nOK",
                conn_hdr
            );
            if stream.write_all(resp.as_bytes()).await.is_err() {
                break;
            }
            if stream.flush().await.is_err() {
                break;
            }

            if is_conn_close {
                break;
            }
        } else {
            let body = format!("🥝 Kiwi Server Running {}\n", env!("CARGO_PKG_VERSION"));
            let conn_hdr = if is_conn_close { "close" } else { "keep-alive" };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: {}\r\nAccess-Control-Allow-Origin: *\r\n\r\n{}",
                body.len(),
                conn_hdr,
                body
            );
            if stream.write_all(resp.as_bytes()).await.is_err() {
                break;
            }
            let _ = stream.flush().await;
            if is_conn_close {
                break;
            }
        }
    }
    Ok(())
}

async fn drain_fixed_request(
    stream: &mut TcpStream,
    read_buf: &mut Vec<u8>,
    content_length: u64,
) -> bool {
    let buffered_take = (read_buf.len() as u64).min(content_length);
    read_buf.drain(..buffered_take as usize);
    let mut drained = buffered_take;

    let mut drain_buf = [0u8; 16384];
    while drained < content_length {
        let to_read = (content_length - drained).min(drain_buf.len() as u64) as usize;
        let bytes_read = match tokio::time::timeout(
            Duration::from_secs(15),
            stream.read(&mut drain_buf[..to_read]),
        )
        .await
        {
            Ok(Ok(b)) if b > 0 => b,
            _ => return false,
        };
        drained += bytes_read as u64;
    }
    true
}

async fn drain_chunked_request(stream: &mut TcpStream, read_buf: &mut Vec<u8>) -> bool {
    loop {
        let pos = loop {
            if let Some(p) = read_buf.windows(2).position(|w| w == b"\r\n") {
                break p;
            }
            if read_buf.len() > 8192 {
                return false;
            }
            let mut temp = [0u8; 1024];
            let n =
                match tokio::time::timeout(Duration::from_secs(15), stream.read(&mut temp)).await {
                    Ok(Ok(n)) if n > 0 => n,
                    _ => return false,
                };
            read_buf.extend_from_slice(&temp[..n]);
        };

        let line = String::from_utf8_lossy(&read_buf[..pos]).into_owned();
        read_buf.drain(..pos + 2);
        let hex_part = line.split(';').next().unwrap_or("").trim();
        let Ok(chunk_size) = usize::from_str_radix(hex_part, 16) else {
            return false;
        };

        if chunk_size == 0 {
            // Drain trailing empty CRLF (plus optional trailers)
            loop {
                let tpos = loop {
                    if let Some(p) = read_buf.windows(2).position(|w| w == b"\r\n") {
                        break p;
                    }
                    if read_buf.len() > 8192 {
                        return false;
                    }
                    let mut temp = [0u8; 512];
                    let n =
                        match tokio::time::timeout(Duration::from_secs(15), stream.read(&mut temp))
                            .await
                        {
                            Ok(Ok(n)) if n > 0 => n,
                            _ => return false,
                        };
                    read_buf.extend_from_slice(&temp[..n]);
                };
                read_buf.drain(..tpos + 2);
                if tpos == 0 {
                    return true;
                }
            }
        }

        // Drain chunk payload + trailing 2-byte CRLF
        if !drain_fixed_request(stream, read_buf, (chunk_size as u64) + 2).await {
            return false;
        }
    }
}
