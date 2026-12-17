# rustypusher

rustypusher is a free, Pusher-compatible WebSockets server, written in Rust. Host it yourself, without
limits on connections or messages other than those of your machine.

**Works with what you have.** Laravel Echo, `pusher-js` and the Pusher server libraries connect to it
by changing the host and port. It supports public, private, encrypted, presence and cache channels,
client events, user authentication, webhooks and the REST API.

**Fast.** In our [benchmarks](benchmarks.md) a single process delivers about a million messages per
second, and holds 10,000 connections in 40 MB of memory.

**Simple to run.** It is a single binary without a runtime to install. Apps can be defined in
environment variables, a JSON file, MySQL, Postgres or DynamoDB.

**Ready to grow.** Connect several servers through [Redis or NATS](advanced-usage/horizontal-scaling.md),
and watch them with [Prometheus](advanced-usage/prometheus-metrics.md).

**Easy to debug.** A [built-in page](advanced-usage/debugger.md) shows every connection, subscription and
event as it happens.

## Quick start

```bash
cargo build --release
./target/release/rustypusher start
```

The server now listens on port 6001, with an app whose id, key and secret are `app-id`, `app-key` and
`app-secret`. Connect to it from a browser:

```js
import Pusher from 'pusher-js';

const pusher = new Pusher('app-key', {
    cluster: 'mt1',
    wsHost: '127.0.0.1',
    wsPort: 6001,
    forceTLS: false,
    enabledTransports: ['ws', 'wss'],
});

pusher.subscribe('chat-room').bind('message', data => console.log(data));
```

> [!WARNING]
> Everyone knows the default credentials. [Set your own](app-management/array-driver.md) before the
> server can be reached by others.

## What to read next

- [Install the server](getting-started/installation.md) and [configure it](getting-started/configuration.md)
- [Connect your frontend](getting-started/client-configuration.md)
- [Send events from your backend](getting-started/backend-configuration.md)
- [Known limitations](known-limitations.md)
