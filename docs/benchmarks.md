# Benchmarks

Events of about 200 bytes were published through the REST API to a single channel. Each row is the
median of three runs.

| Subscribers | Events/s | Messages delivered/s | Median delay | 99th percentile | CPU time |
| --- | --- | --- | --- | --- | --- |
| 1,000 | 250 | 250,000 | 2.4 ms | 15 ms | 3.5 s |
| 1,000 | 500 | 500,000 | 2.6 ms | 34 ms | 6.6 s |
| 100 | 4,000 | 400,000 | 1.7 ms | 11 ms | 4.2 s |

The limit was about 1,000,000 messages per second. With 10,000 connected clients, the server used 40 MB
of memory.

> [!NOTE]
> The server and the load generator ran on one Apple M3 Pro with macOS, which was also used for other
> work. Expect different numbers on a Linux server, over a real network, or with TLS.

## Run it yourself

```bash
cargo run --release --example bench -- 127.0.0.1:6001 1000 250 10
```

The arguments are the address of the server, the number of clients, the events per second and the
number of seconds. The default app credentials are used, so start the server without any others.

Run the load generator on another machine than the server when you can. Each client is an open
connection, so both sides need a high enough limit for open files.
