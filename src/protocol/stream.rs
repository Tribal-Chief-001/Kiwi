use crate::metrics::KernelTcpInfo;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;

#[cfg(unix)]
use std::os::unix::io::AsRawFd;

/// Thread-safe, lifetime-tracked file descriptor handle.
/// Cleared synchronously on stream Drop before the OS closes the descriptor,
/// preventing use-after-close / FD-reuse races in getsockopt telemetry readers.
pub type SharedFd = Arc<Mutex<Option<i32>>>;

/// Read live kernel TCP metrics while holding the SharedFd lock so the underlying
/// descriptor cannot be closed or reassigned mid-syscall.
pub fn read_tcp_info_from_shared(slot: &SharedFd) -> Option<KernelTcpInfo> {
    #[cfg(unix)]
    {
        let guard = slot.lock().ok()?;
        let fd = (*guard)?;
        crate::platform::read_tcp_info(fd)
    }
    #[cfg(not(unix))]
    {
        let _ = slot;
        None
    }
}

pub enum AnyStream {
    Plain(TcpStream),
    Tls(Box<TlsStream<TcpStream>>),
}

impl AnyStream {
    pub fn is_tls(&self) -> bool {
        matches!(self, AnyStream::Tls(_))
    }

    pub fn raw_fd(&self) -> Option<i32> {
        #[cfg(unix)]
        match self {
            AnyStream::Plain(s) => Some(s.as_raw_fd()),
            AnyStream::Tls(s) => Some(s.get_ref().0.as_raw_fd()),
        }
        #[cfg(not(unix))]
        None
    }
}

/// Stream wrapper that invalidates its SharedFd slot before dropping the inner socket.
pub struct TrackedStream {
    inner: Option<AnyStream>,
    fd_slot: SharedFd,
}

impl TrackedStream {
    pub fn new(stream: AnyStream) -> Self {
        let fd_slot = Arc::new(Mutex::new(stream.raw_fd()));
        Self {
            inner: Some(stream),
            fd_slot,
        }
    }

    pub fn fd_slot(&self) -> SharedFd {
        self.fd_slot.clone()
    }
}

impl Drop for TrackedStream {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.fd_slot.lock() {
            *guard = None;
        }
        // Explicitly drop the socket while/after clearing fd_slot
        drop(self.inner.take());
    }
}

impl AsyncRead for AnyStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            AnyStream::Plain(s) => Pin::new(s).poll_read(cx, buf),
            AnyStream::Tls(s) => Pin::new(s).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for AnyStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            AnyStream::Plain(s) => Pin::new(s).poll_write(cx, buf),
            AnyStream::Tls(s) => Pin::new(s).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            AnyStream::Plain(s) => Pin::new(s).poll_flush(cx),
            AnyStream::Tls(s) => Pin::new(s).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            AnyStream::Plain(s) => Pin::new(s).poll_shutdown(cx),
            AnyStream::Tls(s) => Pin::new(s).poll_shutdown(cx),
        }
    }
}

impl AsyncRead for TrackedStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.get_mut().inner.as_mut() {
            Some(s) => Pin::new(s).poll_read(cx, buf),
            None => Poll::Ready(Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "Stream closed",
            ))),
        }
    }
}

impl AsyncWrite for TrackedStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match self.get_mut().inner.as_mut() {
            Some(s) => Pin::new(s).poll_write(cx, buf),
            None => Poll::Ready(Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "Stream closed",
            ))),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut().inner.as_mut() {
            Some(s) => Pin::new(s).poll_flush(cx),
            None => Poll::Ready(Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "Stream closed",
            ))),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut().inner.as_mut() {
            Some(s) => Pin::new(s).poll_shutdown(cx),
            None => Poll::Ready(Ok(())),
        }
    }
}
