//! A single WebSocket connection: its outbox, and the loop that owns the socket.

use crate::{
    frame::{self, Decoder, Message},
    session::Session,
};
use bytes::{Buf, Bytes, BytesMut};
use futures_util::task::AtomicWaker;
use parking_lot::Mutex;
use socket2::SockRef;
use std::{
    future::poll_fn,
    io::{self, IoSlice},
    mem::MaybeUninit,
    net::Shutdown,
    pin::{Pin, pin},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    task::{Context, Poll, ready},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf},
    net::TcpStream,
    time::{Instant, sleep, sleep_until, timeout},
};

/// Largest accepted client message, as in the original.
const MAX_MESSAGE: usize = 100 * 1024 * 1024;
/// Once this much data waits for a slow client, further messages to it are dropped.
const MAX_BACKLOG: usize = 1024 * 1024;
/// Close when no message was sent to the client for this long. The answer to a `pusher:ping` counts,
/// the pings and pongs of the WebSocket protocol do not.
const ACTIVITY_TIMEOUT: Duration = Duration::from_secs(120);
/// Probe a silent peer after this long, and give up on it after `DEAD_AFTER`.
const PROBE_AFTER: Duration = Duration::from_secs(90);
const DEAD_AFTER: Duration = Duration::from_secs(120);
/// How long to wait for the peer to read the last frames and hang up.
const LINGER: Duration = Duration::from_secs(2);
/// Frames passed to the system in one call.
const MAX_SLICES: usize = 64;

#[derive(Default)]
struct Queue {
    frames: Vec<Bytes>,
    /// Bytes queued or being written.
    backlog: usize,
    close: Option<Option<u16>>,
    /// Someone is writing. Only they may touch the socket.
    writing: bool,
    /// The socket is full. The connection task takes over until everything was written.
    full: bool,
}

/// Frames waiting to be written. Producers never wait.
///
/// On a plain TCP connection the producer also writes them, which is far cheaper than waking up the
/// connection task for each message. That task steps in when the socket is full, to close the
/// connection, and for TLS, where nobody else can write.
pub struct Outbox {
    queue: Mutex<Queue>,
    waker: AtomicWaker,
    socket: OnceLock<Arc<TcpStream>>,
    start: Instant,
    /// When a message was last sent, and anything received, in milliseconds since `start`.
    sent: AtomicU64,
    received: AtomicU64,
}

impl Default for Outbox {
    fn default() -> Self {
        Self {
            queue: Mutex::default(),
            waker: AtomicWaker::new(),
            socket: OnceLock::new(),
            start: Instant::now(),
            sent: AtomicU64::new(0),
            received: AtomicU64::new(0),
        }
    }
}

/// What happened to a pushed frame.
#[derive(Clone, Copy, PartialEq)]
pub enum Pushed {
    Dropped,
    /// Whoever is writing will get to it.
    Queued,
    /// The caller has to call [`Outbox::flush`].
    Unflushed,
}

impl Outbox {
    /// Let producers write to the socket themselves.
    pub fn set_socket(&self, socket: Arc<TcpStream>) {
        let _ = self.socket.set(socket);
    }

    fn enqueue(&self, frame: Bytes) -> Pushed {
        if frame::is_message(&frame) {
            self.sent.store(self.now(), Relaxed);
        }
        let mut q = self.queue.lock();
        if q.close.is_some() || q.backlog > MAX_BACKLOG {
            return Pushed::Dropped;
        }
        q.backlog += frame.len();
        q.frames.push(frame);
        // Any frame before this one already has someone to write it.
        if q.writing || q.full || q.frames.len() > 1 { Pushed::Queued } else { Pushed::Unflushed }
    }

    /// Returns false when the frame was dropped.
    fn push(&self, frame: Bytes) -> bool {
        let pushed = self.enqueue(frame);
        if pushed == Pushed::Unflushed {
            self.flush();
        }
        pushed != Pushed::Dropped
    }

    /// Write what is queued as far as that is possible without waiting.
    pub fn flush(&self) {
        let Some(socket) = self.socket.get() else { return self.waker.wake() };
        let mut q = self.queue.lock();
        while !q.writing && !q.full && q.close.is_none() && !q.frames.is_empty() {
            q.writing = true;
            let mut batch = Batch { frames: std::mem::take(&mut q.frames), done: 0 };
            drop(q);

            let size = |frames: &[Bytes]| frames.iter().map(Bytes::len).sum::<usize>();
            let queued = size(&batch.frames);
            // Fails when the socket is full or broken. Either way the task takes over: it waits for
            // space, or finds out about the error by trying again.
            while !batch.is_done() && batch.write(|slices| socket.try_write_vectored(slices)).is_ok() {}

            q = self.queue.lock();
            q.writing = false;
            q.backlog -= queued - size(&batch.frames);
            if !batch.is_done() {
                batch.frames.drain(..batch.done);
                batch.frames.append(&mut q.frames);
                q.frames = batch.frames;
                q.full = true;
            }
        }
        // When `writing` was set above, requests to close have been left for the task.
        let wake = !q.writing && (q.full || q.close.is_some());
        drop(q);
        if wake {
            self.waker.wake();
        }
    }

    fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    /// Send one last message and close.
    pub fn reject(&self, code: u16, message: &str) {
        self.push(frame::text(message));
        self.close(Some(code));
    }

    fn close(&self, code: Option<u16>) {
        self.queue.lock().close.get_or_insert(code);
        self.waker.wake();
    }

    /// For the connection task: wait until it has to write, and claim the socket. Swaps all waiting
    /// frames into `frames` and returns the close request, if any.
    async fn claim(&self, frames: &mut Vec<Bytes>) -> Option<Option<u16>> {
        poll_fn(|cx| {
            self.waker.register(cx.waker());
            let mut q = self.queue.lock();
            let mine = q.full || q.close.is_some() || (self.socket.get().is_none() && !q.frames.is_empty());
            if q.writing || !mine {
                return Poll::Pending;
            }
            q.writing = true;
            std::mem::swap(&mut q.frames, frames);
            Poll::Ready(q.close)
        })
        .await
    }

    /// For the connection task: `written` bytes were written.
    fn release(&self, written: usize) {
        let mut q = self.queue.lock();
        q.backlog -= written;
        q.writing = false;
        // With more waiting, stay responsible for it.
        q.full &= !q.frames.is_empty();
    }
}

/// Frames being written.
#[derive(Default)]
struct Batch {
    frames: Vec<Bytes>,
    /// How many of them were written completely.
    done: usize,
}

impl Batch {
    fn is_done(&self) -> bool {
        self.done == self.frames.len()
    }

    /// Offer the remaining frames to `write`, which returns how many bytes it took.
    fn write(&mut self, write: impl FnOnce(&[IoSlice]) -> io::Result<usize>) -> io::Result<()> {
        let rest = &self.frames[self.done..];
        let mut slices = [IoSlice::new(&[]); MAX_SLICES];
        for (slice, frame) in slices.iter_mut().zip(rest) {
            *slice = IoSlice::new(frame);
        }
        let mut written = write(&slices[..rest.len().min(MAX_SLICES)])?;
        if written == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        while written > 0 {
            let frame = &mut self.frames[self.done];
            let n = written.min(frame.len());
            frame.advance(n);
            written -= n;
            self.done += frame.is_empty() as usize;
        }
        Ok(())
    }

    async fn write_to<W: AsyncWrite + Unpin>(&mut self, w: &mut W) -> io::Result<()> {
        while !self.is_done() {
            poll_fn(|cx| {
                let mut pending = false;
                let result = self.write(|slices| match Pin::new(&mut *w).poll_write_vectored(cx, slices) {
                    Poll::Ready(result) => result,
                    Poll::Pending => {
                        pending = true;
                        Err(io::ErrorKind::WouldBlock.into())
                    }
                });
                if pending { Poll::Pending } else { Poll::Ready(result) }
            })
            .await?;
        }
        Ok(())
    }
}

/// Writing to this many connections takes a thread some 10 ms. Splitting smaller broadcasts costs far
/// more CPU time without making them any faster, as threads sending at once slow each other down.
const FLUSH_CHUNK: usize = 4096;

/// Flush the connections a message was queued for.
pub fn flush_all(mut outboxes: Vec<Arc<Outbox>>) {
    while outboxes.len() > FLUSH_CHUNK {
        let chunk = outboxes.split_off(outboxes.len() - FLUSH_CHUNK);
        tokio::spawn(async move { chunk.iter().for_each(|outbox| outbox.flush()) });
    }
    outboxes.iter().for_each(|outbox| outbox.flush());
}

/// A plain TCP connection that can be written to from anywhere.
pub struct Shared(pub Arc<TcpStream>);

impl AsyncRead for Shared {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        loop {
            ready!(self.0.poll_read_ready(cx))?;
            match self.0.try_read(buf.initialize_unfilled()) {
                Ok(n) => {
                    buf.advance(n);
                    return Poll::Ready(Ok(()));
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) => return Poll::Ready(Err(error)),
            }
        }
    }
}

impl AsyncWrite for Shared {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<io::Result<usize>> {
        self.poll_write_vectored(cx, &[IoSlice::new(data)])
    }
    fn poll_write_vectored(self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[IoSlice]) -> Poll<io::Result<usize>> {
        loop {
            ready!(self.0.poll_write_ready(cx))?;
            match self.0.try_write_vectored(data) {
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                result => return Poll::Ready(result),
            }
        }
    }
    fn is_write_vectored(&self) -> bool {
        true
    }
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(SockRef::from(&*self.0).shutdown(Shutdown::Write))
    }
}

/// The shareable handle of a connection, stored in the channels it joined.
pub struct Conn {
    pub key: u64,
    pub socket_id: String,
    pub outbox: Arc<Outbox>,
}

impl Conn {
    pub fn send(&self, frame: Bytes) -> bool {
        self.outbox.push(frame)
    }

    /// Like `send`, but leaves the writing to the caller, for use while holding a lock.
    pub fn enqueue(&self, frame: Bytes) -> Pushed {
        self.outbox.enqueue(frame)
    }

    pub fn send_text(&self, payload: &str) -> bool {
        self.send(frame::text(payload))
    }

    /// Flush what is queued, then close with `code`.
    pub fn close(&self, code: u16) {
        self.outbox.close(Some(code));
    }
}

/// Drive a connection until it is closed by either side. `buffered` holds bytes that were read
/// together with the upgrade request.
pub async fn run<R, W>(mut r: R, mut w: W, buffered: Bytes, mut session: Session)
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let outbox = session.outbox().clone();

    {
        let mut reader = pin!(read_loop(&mut r, buffered, &mut session, &outbox));
        let mut writer = pin!(write_loop(&mut w, &outbox));
        let mut timer = pin!(watch(&outbox));

        tokio::select! {
            close = &mut reader => {
                if let Some(code) = close {
                    outbox.close(code);
                    let _ = timeout(LINGER, &mut writer).await;
                }
            }
            _ = &mut writer => {}
            _ = &mut timer => {}
        }
        // Dropping the reader may interrupt a message being handled. The session records every
        // local change before it awaits anything, so the cleanup below always sees all of it.
    }

    // Leave the channels right away instead of waiting for the peer to hang up.
    outbox.close(None);
    tokio::join!(Box::pin(session.cleanup()), Box::pin(linger(&mut r)));
}

/// Returns `Some(close code)` when a closing handshake should follow, `None` when the peer is gone.
async fn read_loop<R: AsyncRead + Unpin>(
    r: &mut R,
    buffered: Bytes,
    session: &mut Session,
    outbox: &Outbox,
) -> Option<Option<u16>> {
    // Boxed, as are other rare steps: the space they need would otherwise be reserved for as long as
    // the connection exists.
    if !Box::pin(session.open()).await {
        // The rejection and close frame are queued; let the write loop finish them.
        return std::future::pending().await;
    }

    let mut decoder = Decoder::new(MAX_MESSAGE);
    let mut buf = BytesMut::from(&buffered[..]);
    drop(buffered); // Refers to the whole buffer of the HTTP connection.

    loop {
        loop {
            match decoder.next(&mut buf) {
                Ok(Some(Message::Data(data))) => Box::pin(session.on_message(&data)).await,
                Ok(Some(Message::Ping(data))) => {
                    outbox.push(frame::pong(&data));
                }
                Ok(Some(Message::Pong)) => {}
                Ok(Some(Message::Close(code))) => return Some(code),
                Ok(None) => break,
                Err(code) => return Some(Some(code)),
            }
        }

        let read = if buf.is_empty() {
            // Most connections are idle most of the time, so do not keep a buffer for them.
            buf = BytesMut::new();
            read_into_empty(r, &mut buf).await
        } else {
            // Grow with what was actually received, never with the length a client announces.
            buf.reserve(buf.len().max(1024));
            r.read_buf(&mut buf).await
        };
        match read {
            Ok(0) | Err(_) => return None,
            Ok(_) => outbox.received.store(outbox.now(), Relaxed),
        }
    }
}

/// Allocates only once there is something to read.
async fn read_into_empty<R: AsyncRead + Unpin>(r: &mut R, buf: &mut BytesMut) -> io::Result<usize> {
    poll_fn(|cx| {
        let mut stack = [MaybeUninit::uninit(); 4096];
        let mut read = ReadBuf::uninit(&mut stack);
        ready!(Pin::new(&mut *r).poll_read(cx, &mut read))?;
        buf.extend_from_slice(read.filled());
        Poll::Ready(Ok(read.filled().len()))
    })
    .await
}

/// Runs until a close frame was sent or the socket failed.
async fn write_loop<W: AsyncWrite + Unpin>(w: &mut W, outbox: &Outbox) -> io::Result<()> {
    loop {
        let mut batch = Batch::default();
        let close = outbox.claim(&mut batch.frames).await;
        let size = batch.frames.iter().map(Bytes::len).sum();
        batch.write_to(w).await?;
        if let Some(code) = close {
            w.write_all(&frame::close(code)).await?;
            return w.shutdown().await;
        }
        w.flush().await?;
        outbox.release(size);
    }
}

/// Returns when the peer must be considered dead.
async fn watch(outbox: &Outbox) {
    let mut probed_at = None;
    loop {
        let at = |stamp: &AtomicU64| outbox.start + Duration::from_millis(stamp.load(Relaxed));
        let idle = at(&outbox.sent) + ACTIVITY_TIMEOUT;
        let probe = at(&outbox.received) + PROBE_AFTER;
        let dead = at(&outbox.received) + DEAD_AFTER;
        let now = Instant::now();

        if now >= dead {
            return;
        }
        if now >= idle {
            outbox.close(Some(4201));
            return sleep(LINGER).await;
        }
        if now >= probe && probed_at != Some(probe) {
            probed_at = Some(probe);
            outbox.push(frame::ping());
        }
        let next = if probed_at == Some(probe) { dead } else { probe };
        sleep_until(next.min(idle)).await;
    }
}

/// Keep reading until the peer closes. Dropping a socket with unread data resets the connection,
/// which could destroy the close frame before the client sees it.
async fn linger<R: AsyncRead + Unpin>(r: &mut R) {
    let drain = async {
        let mut sink = [0; 1024];
        while matches!(r.read(&mut sink).await, Ok(n) if n > 0) {}
    };
    let _ = timeout(LINGER, drain).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Many threads send to a client that stops reading now and then, so that writing moves back
    /// and forth between the senders and the connection task.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn concurrent_senders_never_mix_lose_or_reorder_frames() {
        const SENDERS: u32 = 8;
        const FRAMES: u32 = 5_000;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).await.unwrap();
        let socket = Arc::new(listener.accept().await.unwrap().0);
        let outbox = Arc::new(Outbox::default());
        outbox.set_socket(socket.clone());

        let writer = tokio::spawn({
            let outbox = outbox.clone();
            async move { write_loop(&mut Shared(socket), &outbox).await }
        });
        let senders: Vec<_> = (0..SENDERS)
            .map(|id| {
                let outbox = outbox.clone();
                tokio::spawn(async move {
                    for n in 0..FRAMES {
                        let frame = frame::text(&format!("{id:04}{n:08}{}", "x".repeat(1000)));
                        while !outbox.push(frame.clone()) {
                            sleep(Duration::from_millis(1)).await; // Too much is waiting.
                        }
                    }
                })
            })
            .collect();

        let mut next = [0; SENDERS as usize];
        let mut frame = [0; 4 + 1012];
        for i in 0..SENDERS * FRAMES {
            if i % 4_000 == 0 {
                sleep(Duration::from_millis(30)).await;
            }
            client.read_exact(&mut frame).await.unwrap();
            let number = |range| std::str::from_utf8(&frame[range]).unwrap().parse::<u32>().unwrap();
            let sender = &mut next[number(4..8) as usize];
            assert_eq!(number(8..16), *sender);
            *sender += 1;
        }
        for sender in senders {
            sender.await.unwrap();
        }
        assert_eq!(outbox.queue.lock().backlog, 0);
        outbox.close(Some(1000));
        writer.await.unwrap().unwrap();
        assert_eq!(client.read(&mut frame).await.unwrap(), 4);
    }

    #[tokio::test]
    async fn writes_batches_in_order_then_closes() {
        let outbox = Outbox::default();
        let mut expected = Vec::new();
        for i in 0..200 {
            let frame = frame::text(&i.to_string());
            expected.extend_from_slice(&frame);
            assert!(outbox.push(frame));
        }
        outbox.close(Some(4200));
        assert!(!outbox.push(frame::text("late")));
        expected.extend_from_slice(&frame::close(Some(4200)));

        // The pipe is far smaller than the data, forcing partial vectored writes.
        let (mut a, mut b) = tokio::io::duplex(7);
        let mut got = Vec::new();
        let (res, _) = tokio::join!(write_loop(&mut a, &outbox), b.read_to_end(&mut got));
        res.unwrap();
        assert_eq!(got, expected);
    }

    #[test]
    fn slow_clients_do_not_grow_without_bound() {
        let outbox = Outbox::default();
        let frame = frame::text(&"a".repeat(100_000));
        let accepted = (0..100).filter(|_| outbox.push(frame.clone())).count();
        assert_eq!(accepted, 11);
    }
}
