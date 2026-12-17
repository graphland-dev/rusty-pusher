# rustypusher

A free, Pusher-compatible WebSockets server, written in Rust. Laravel Echo, `pusher-js` and the Pusher
server libraries work with it by changing the host and port.

- Public, private, encrypted, presence and cache channels, client events and user authentication
- About 1,000,000 messages per second, and 10,000 connections in 40 MB, [on one Apple M3 Pro](docs/benchmarks.md)
- Apps from the configuration, MySQL, Postgres or DynamoDB
- Several servers connected through Redis or NATS
- Webhooks, rate limits and Prometheus metrics
- A [debugger](docs/advanced-usage/debugger.md) in the browser, with `RUSTYPUSHER_DEBUGGER_ENABLED=true`

## Quick start

With [Docker](https://hub.docker.com/r/graphland/rustypusher):

```bash
docker run -p 6001:6001 graphland/rustypusher
```

Or from source, with Rust:

```bash
cargo build --release
```

```bash
./target/release/rustypusher start
```

It listens on port 6001, with an app whose id, key and secret are `app-id`, `app-key` and `app-secret`.
Set your own with `RUSTYPUSHER_DEFAULT_APP_ID`, `RUSTYPUSHER_DEFAULT_APP_KEY` and
`RUSTYPUSHER_DEFAULT_APP_SECRET` before others can reach the server.

## Documentation

Start with the [introduction](docs/README.md), or go straight to:

- [Installation](docs/getting-started/installation.md) and [configuration](docs/getting-started/configuration.md)
- [Connecting clients](docs/getting-started/client-configuration.md) and [backends](docs/getting-started/backend-configuration.md)
- [Horizontal scaling](docs/advanced-usage/horizontal-scaling.md)
- [All environment variables](docs/environment-variables.md)
- [Known limitations](docs/known-limitations.md)

## Tests

```bash
cargo test
```

The end-to-end tests in `compat/` use the official Pusher libraries. They need Node.js, and Docker for
the databases:

```bash
cd compat && npm install && npm run services && npm test
```

## License

[AGPL-3.0](LICENSE). See [NOTICE](NOTICE).
