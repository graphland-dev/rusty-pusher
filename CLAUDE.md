# rustypusher

A free, Pusher-compatible WebSockets server in Rust. Single crate, AGPL-3.0. User docs are in `docs/`.

## Commands

```bash
cargo test                                   # unit tests, a few seconds
cargo clippy --all-targets
cargo build --no-default-features            # without AWS; must keep compiling
cargo run --release --example bench -- 127.0.0.1:6001 1000 250 10   # clients, events/s, seconds
```

End-to-end tests use pusher-js and the official server library against `target/debug/rustypusher`, so run
`cargo build` first:

```bash
cd compat && npm install
node --test --test-concurrency=1 protocol.test.js wire.test.js debugger.test.js   # no Docker needed
node --test idle.test.js                                         # takes two minutes
npm run services && node --test drivers.test.js                  # databases, in Docker
```

`TARGET=soketi` runs the same tests against soketi's Docker image. Set `BINARY` to test another build.

## Where things are

| File | Contents |
| --- | --- |
| `main.rs`, `server.rs` | Startup, signals; listeners, shared state, shutdown |
| `config.rs` | The `ENV` table, `defaults()`, and validation into `Options` |
| `app.rs`, `app_manager.rs` | App settings and webhook definitions; loading them from config or databases |
| `http.rs` | Routing, WebSocket handshake, REST API, health checks |
| `conn.rs`, `frame.rs` | Reading and writing sockets; WebSocket framing |
| `session.rs` | What a client asks for: subscribe, sign in, client events |
| `namespace.rs` | Connections, channels, members and users of one app on this server |
| `cluster.rs` | Talking to other servers over Redis or NATS |
| `webhooks.rs`, `aws.rs` | Queues and delivery; DynamoDB, SQS and Lambda |
| `debugger.rs`, `debugger/` | The log behind the debugger and its API; the page, embedded in the binary |
| `cache.rs`, `limiter.rs`, `metrics.rs`, `redis.rs`, `util.rs` | What they say |

## Performance: do not undo these

Measure with the bench example before and after touching the path of a broadcast.

- A broadcast encodes its frame once. Frames are queued in each connection's `Outbox` under the channel
  lock, which keeps their order. The broadcasting thread then writes to the sockets itself, without
  waking a task per connection. The connection's task only takes over when the socket is full or
  closing, or for TLS.
- Idle connections hold no read buffer, and large futures are boxed. About 4 KB per connection.
- Never hold two `DashMap` guards at once, or one across an `.await`.

Reference (Apple M3 Pro): about 1,000,000 messages/s, p50 2.4 ms at 250,000/s, 10,000 clients in 40 MB.

## Compatibility

Existing projects move here from soketi, so some behaviour is fixed even where it looks odd.

Must stay as it is:

- `SOKETI_*` variables work when the `RUSTYPUSHER_*` one is not set. JSON keys and database columns have
  soketi's names.
- Messages between servers have soketi's format, so both can share Redis or NATS. With NATS, mixed groups
  need `RUSTYPUSHER_ADAPTER_NATS_NODES_NUMBER`. SQS jobs, rate limit keys and cached apps are shared too.
- `private-`, `presence-`, `cache-` and `client-` match anywhere in a name. Anchoring them would make
  some protected channels public.
- Client events work on public channels, and the age of API requests is not checked.

Different on purpose, and what to check when moving a project:

- Failed API calls have a real status (400, 401, 404, 413, 429, 500). soketi always answers 200, so
  backends may now see exceptions that were hidden.
- Startup fails on a broken config file, on apps without credentials, and on settings that are not
  supported: the `cluster` drivers, `ssl.passphrase` and `ssl.caPath`.
- The Redis webhook queue is a stream, not BullMQ. Let the old queue drain before switching.
- Metrics start with `rustypusher_`, not `soketi_`. `RUSTYPUSHER_METRICS_PROMETHEUS_PREFIX` changes that.
- With batching, a webhook only gets the events it asked for. Batches do not mix apps.
- A presence member counts once, also across servers.
- If the app database is down, clients get 4100 (retry) instead of 4001 (give up).

## Releasing

1. Set `version` in `Cargo.toml`, run `cargo build` so that `Cargo.lock` follows, commit and push.
2. Publish a GitHub release with the tag `v` + that version, such as `v0.2.0`.

`.github/workflows/docker.yml` then builds the image for amd64 and arm64, runs the end-to-end tests against
it, and publishes it as `graphland/rustypusher`. It stops if the tag and `Cargo.toml` differ. It needs the
repository secret `DOCKERHUB_TOKEN`. Starting the workflow by hand only builds and tests.

## Not tested yet

Redis Cluster, Redis Sentinel, the Docker image, and running on Linux. `drivers.test.js` has not run
since the write path was rewritten. Remove things from this list, and from `docs/known-limitations.md`,
once they have been tested.

## Debugger

- When it is off, it must cost no more than checking an `Option`. Do not build an `Entry` with formatted
  text before that check on the path of a broadcast.
- Its page shows data from strangers. Insert it with `textContent`, never as HTML, and keep the
  Content-Security-Policy without `unsafe-inline`. No external files.
- Everything below `/debugger/api` needs the password, in a header that other websites cannot send.
- The look is an admin panel from the 2000s, on purpose: bevels, title bars, ruled tables.

## Conventions

- Changing a setting means changing `ENV` and `defaults()` in `config.rs`, its page in `docs/`, and
  `docs/environment-variables.md`.
- New pages also go in `docs/SUMMARY.md`. Document what the code does, with an example that works.
- The public docs and README do not mention soketi. Keep `LICENSE` and `NOTICE`, which the AGPL requires.
