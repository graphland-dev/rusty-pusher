//! Load generator for anything that speaks the Pusher protocol.
//!
//! Connects clients to one channel, publishes through the REST API at a fixed rate, and reports how
//! long events take from the publisher to each subscriber:
//!
//!     cargo run --release --example bench -- <host:port> <clients> <events per second> <seconds>
//!
//! Events are sent on schedule even when the server falls behind, so queueing shows up as latency.

use bytes::{Buf, BytesMut};
use hmac::{Hmac, KeyInit, Mac};
use md5::{Digest, Md5};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::Semaphore,
};

const PUBLISHERS: usize = 8;
const MARKER: &[u8] = b"t=";

/// Latencies in microseconds, rounded to three significant digits.
struct Histogram(Vec<AtomicU64>);

impl Histogram {
    fn new() -> Self {
        Self((0..40_000).map(|_| AtomicU64::new(0)).collect())
    }
    fn add(&self, micros: u64) {
        let shift = (64 - micros.leading_zeros()).saturating_sub(10) as u64;
        self.0[(shift * 1024 + (micros >> shift)) as usize].fetch_add(1, Relaxed);
    }
    fn count(&self) -> u64 {
        self.0.iter().map(|n| n.load(Relaxed)).sum()
    }
    fn quantile(&self, q: f64) -> f64 {
        let wanted = (self.count() as f64 * q).ceil() as u64;
        let mut seen = 0;
        for (i, n) in self.0.iter().enumerate() {
            seen += n.load(Relaxed);
            if seen >= wanted {
                return ((i as u64 % 1024) << (i as u64 / 1024)) as f64 / 1000.0;
            }
        }
        0.0
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [address, clients, rate, seconds] = &args[..] else {
        panic!("usage: bench <host:port> <clients> <events per second> <seconds>");
    };
    let (clients, rate, seconds): (usize, f64, f64) =
        (clients.parse().unwrap(), rate.parse().unwrap(), seconds.parse().unwrap());
    let _ = rlimit::increase_nofile_limit(1 << 20);

    let start = Instant::now();
    let latencies = Arc::new(Histogram::new());
    let connecting = Arc::new(Semaphore::new(64));
    let ready = Arc::new(Semaphore::new(0));
    for _ in 0..clients {
        let (address, latencies) = (address.clone(), latencies.clone());
        let (connecting, ready) = (connecting.clone(), ready.clone());
        tokio::spawn(async move {
            let permit = connecting.acquire_owned().await.unwrap();
            subscriber(&address, start, &latencies, || {
                drop(permit);
                ready.add_permits(1);
            })
            .await;
            // Nothing measured from here on would be comparable.
            eprintln!("a client could not connect or was disconnected");
            std::process::exit(1);
        });
    }
    let _ = ready.acquire_many(clients as u32).await.unwrap();
    println!("clients    {clients} connected and subscribed in {:.2} s", start.elapsed().as_secs_f64());
    tokio::time::sleep(Duration::from_secs(1)).await;

    let events = (rate * seconds) as usize;
    let failed = Arc::new(AtomicU64::new(0));
    let publishing = Instant::now();
    let publishers: Vec<_> = (0..PUBLISHERS)
        .map(|n| {
            let (address, failed) = (address.clone(), failed.clone());
            tokio::spawn(async move {
                for i in (n..events).step_by(PUBLISHERS) {
                    let due = publishing + Duration::from_secs_f64(i as f64 / rate);
                    tokio::time::sleep_until(due.into()).await;
                    // Latency counts from when the event was due.
                    if publish(&address, (due - start).as_micros()).await != Some(true) {
                        failed.fetch_add(1, Relaxed);
                    }
                }
            })
        })
        .collect();
    for publisher in publishers {
        publisher.await.unwrap();
    }
    let published = publishing.elapsed().as_secs_f64();

    let expected = (events * clients) as u64;
    let mut last = (latencies.count(), Instant::now());
    while last.0 < expected && last.1.elapsed() < Duration::from_secs(5) {
        tokio::time::sleep(Duration::from_millis(10)).await;
        let count = latencies.count();
        if count != last.0 {
            last = (count, Instant::now());
        }
    }
    let took = (last.1 - publishing).as_secs_f64();
    println!("published  {events} events in {published:.2} s, {} failed", failed.load(Relaxed));
    println!("delivered  {} of {expected} messages, {:.0} per second", last.0, last.0 as f64 / took);
    let q = |q| latencies.quantile(q);
    println!("latency    p50 {:.2} ms, p90 {:.2} ms, p99 {:.2} ms, max {:.2} ms", q(0.5), q(0.9), q(0.99), q(1.0));
}

async fn subscriber(address: &str, start: Instant, latencies: &Histogram, ready: impl FnOnce()) {
    let mut stream = match TcpStream::connect(address).await {
        Ok(stream) => stream,
        Err(error) => return eprintln!("{error}"),
    };
    stream.set_nodelay(true).unwrap();
    // Do not leave the port in TIME_WAIT, or they run out after a few runs.
    socket2::SockRef::from(&stream).set_linger(Some(Duration::ZERO)).unwrap();
    let request = format!(
        "GET /app/app-key?protocol=7 HTTP/1.1\r\nHost: {address}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
         Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).await.unwrap();

    let mut buffer = BytesMut::with_capacity(16 * 1024);
    let mut handshaken = false;
    let mut ready = Some(ready);
    loop {
        match stream.read_buf(&mut buffer).await {
            Ok(1..) => {}
            result => return eprintln!("{result:?} after {}", if handshaken { "connecting" } else { "nothing" }),
        }
        if !handshaken {
            let Some(end) = buffer.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
            assert!(buffer.starts_with(b"HTTP/1.1 101"), "{}", String::from_utf8_lossy(&buffer));
            buffer.advance(end + 4);
            handshaken = true;
        }
        while buffer.len() >= 2 {
            let (head, size) = match buffer[1] {
                126 if buffer.len() < 4 => break,
                126 => (4, u16::from_be_bytes([buffer[2], buffer[3]]) as usize),
                127 => panic!("unexpectedly large message"),
                n => (2, n as usize),
            };
            if buffer.len() < head + size {
                break;
            }
            buffer.advance(head);
            let message = buffer.split_to(size);
            if let Some(at) = message.windows(2).position(|w| w == MARKER) {
                let digits = message[at + 2..].iter().take_while(|b| b.is_ascii_digit());
                let sent = digits.fold(0, |n, d| n * 10 + (d - b'0') as u64);
                latencies.add((start.elapsed().as_micros() as u64).saturating_sub(sent));
            } else if message.windows(22).any(|w| w == b"connection_established") {
                let body = br#"{"event":"pusher:subscribe","data":{"channel":"bench"}}"#;
                // Masked with zeros, which leaves the text as it is.
                let mut frame = vec![0x81, 0x80 | body.len() as u8, 0, 0, 0, 0];
                frame.extend_from_slice(body);
                stream.write_all(&frame).await.unwrap();
            } else if message.windows(22).any(|w| w == b"subscription_succeeded")
                && let Some(ready) = ready.take()
            {
                ready();
            }
        }
    }
}

/// Uses a new connection each time, like most backends do.
async fn publish(address: &str, sent: u128) -> Option<bool> {
    let body = format!(r#"{{"name":"event","channel":"bench","data":"t={sent};{}"}}"#, "x".repeat(200));
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let query = format!(
        "auth_key=app-key&auth_timestamp={timestamp}&auth_version=1.0&body_md5={}",
        hex::encode(Md5::digest(&body))
    );
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(b"app-secret").unwrap();
    mac.update(format!("POST\n/apps/app-id/events\n{query}").as_bytes());
    let signature = hex::encode(mac.finalize().into_bytes());
    let request = format!(
        "POST /apps/app-id/events?{query}&auth_signature={signature} HTTP/1.1\r\nHost: {address}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let mut stream = TcpStream::connect(address).await.ok()?;
    stream.set_nodelay(true).ok()?;
    socket2::SockRef::from(&stream).set_linger(Some(Duration::ZERO)).ok()?;
    stream.write_all(request.as_bytes()).await.ok()?;
    let mut reply = BytesMut::new();
    while !reply.ends_with(b"}") {
        if stream.read_buf(&mut reply).await.ok()? == 0 {
            return None;
        }
    }
    Some(reply.ends_with(br#"{"ok":true}"#))
}
