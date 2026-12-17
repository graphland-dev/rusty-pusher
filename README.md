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

## Environment variables

Pass them to Docker with `-e`, or set them before starting the server. These are the ones most people need:

```bash
docker run -p 6001:6001 \
    -e RUSTYPUSHER_DEFAULT_APP_ID=my-app \
    -e RUSTYPUSHER_DEFAULT_APP_KEY=my-key \
    -e RUSTYPUSHER_DEFAULT_APP_SECRET=my-secret \
    -e RUSTYPUSHER_DEFAULT_APP_ENABLE_CLIENT_MESSAGES=true \
    -e RUSTYPUSHER_DEBUGGER_ENABLED=true \
    -e RUSTYPUSHER_DEBUGGER_PASSWORD=a-long-password \
    graphland/rustypusher
```

All available variables and their defaults:

<details>
<summary>General</summary>

See [the documentation](docs/getting-started/configuration.md).

| Variable | Default |
| --- | --- |
| `RUSTYPUSHER_DEBUG` | `false` |
| `RUSTYPUSHER_HOST` | `0.0.0.0` |
| `RUSTYPUSHER_HTTP_ACCEPT_TRAFFIC_MEMORY_THRESHOLD` | `85` |
| `RUSTYPUSHER_MODE` | `full` |
| `RUSTYPUSHER_PORT` | `6001` |
| `RUSTYPUSHER_PATH_PREFIX` | |
| `RUSTYPUSHER_SHUTDOWN_GRACE_PERIOD` | `3000` |
| `RUSTYPUSHER_USER_AUTHENTICATION_TIMEOUT` | `30000` |

</details>

<details>
<summary>SSL</summary>

See [the documentation](docs/getting-started/ssl-configuration.md).

| Variable | Default |
| --- | --- |
| `RUSTYPUSHER_SSL_CERT` | |
| `RUSTYPUSHER_SSL_KEY` | |

</details>

<details>
<summary>Default app</summary>

See [the documentation](docs/app-management/array-driver.md).

| Variable | Default |
| --- | --- |
| `RUSTYPUSHER_DEFAULT_APP_ID` | `app-id` |
| `RUSTYPUSHER_DEFAULT_APP_KEY` | `app-key` |
| `RUSTYPUSHER_DEFAULT_APP_SECRET` | `app-secret` |
| `RUSTYPUSHER_DEFAULT_APP_MAX_CONNS` | `-1` |
| `RUSTYPUSHER_DEFAULT_APP_ENABLE_CLIENT_MESSAGES` | `false` |
| `RUSTYPUSHER_DEFAULT_APP_ENABLED` | `true` |
| `RUSTYPUSHER_DEFAULT_APP_MAX_BACKEND_EVENTS_PER_SEC` | `-1` |
| `RUSTYPUSHER_DEFAULT_APP_MAX_CLIENT_EVENTS_PER_SEC` | `-1` |
| `RUSTYPUSHER_DEFAULT_APP_MAX_READ_REQ_PER_SEC` | `-1` |
| `RUSTYPUSHER_DEFAULT_APP_USER_AUTHENTICATION` | `false` |
| `RUSTYPUSHER_DEFAULT_APP_WEBHOOKS` | `[]` |

</details>

<details>
<summary>App management</summary>

See [the documentation](docs/app-management/introduction.md).

| Variable | Default |
| --- | --- |
| `RUSTYPUSHER_APP_MANAGER_DRIVER` | `array` |
| `RUSTYPUSHER_APP_MANAGER_CACHE_ENABLED` | `false` |
| `RUSTYPUSHER_APP_MANAGER_CACHE_TTL` | `-1` |
| `RUSTYPUSHER_APP_MANAGER_DYNAMODB_TABLE` | `apps` |
| `RUSTYPUSHER_APP_MANAGER_DYNAMODB_REGION` | `us-east-1` |
| `RUSTYPUSHER_APP_MANAGER_DYNAMODB_ENDPOINT` | |
| `RUSTYPUSHER_APP_MANAGER_MYSQL_TABLE` | `apps` |
| `RUSTYPUSHER_APP_MANAGER_POSTGRES_TABLE` | `apps` |

</details>

<details>
<summary>Databases</summary>

See [the documentation](docs/app-management/sql-drivers.md).

| Variable | Default |
| --- | --- |
| `RUSTYPUSHER_DB_POOLING_ENABLED` | `false` |
| `RUSTYPUSHER_DB_POOLING_MIN` | `0` |
| `RUSTYPUSHER_DB_POOLING_MAX` | `7` |
| `RUSTYPUSHER_DB_MYSQL_HOST` | `127.0.0.1` |
| `RUSTYPUSHER_DB_MYSQL_PORT` | `3306` |
| `RUSTYPUSHER_DB_MYSQL_USERNAME` | `root` |
| `RUSTYPUSHER_DB_MYSQL_PASSWORD` | `password` |
| `RUSTYPUSHER_DB_MYSQL_DATABASE` | `main` |
| `RUSTYPUSHER_DB_POSTGRES_HOST` | `127.0.0.1` |
| `RUSTYPUSHER_DB_POSTGRES_PORT` | `5432` |
| `RUSTYPUSHER_DB_POSTGRES_USERNAME` | `postgres` |
| `RUSTYPUSHER_DB_POSTGRES_PASSWORD` | `password` |
| `RUSTYPUSHER_DB_POSTGRES_DATABASE` | `main` |

</details>

<details>
<summary>Redis</summary>

See [the documentation](docs/getting-started/redis-configuration.md).

| Variable | Default |
| --- | --- |
| `RUSTYPUSHER_DB_REDIS_HOST` | `127.0.0.1` |
| `RUSTYPUSHER_DB_REDIS_PORT` | `6379` |
| `RUSTYPUSHER_DB_REDIS_DB` | `0` |
| `RUSTYPUSHER_DB_REDIS_USERNAME` | |
| `RUSTYPUSHER_DB_REDIS_PASSWORD` | |
| `RUSTYPUSHER_DB_REDIS_KEY_PREFIX` | |
| `RUSTYPUSHER_DB_REDIS_SENTINELS` | |
| `RUSTYPUSHER_DB_REDIS_SENTINEL_PASSWORD` | |
| `RUSTYPUSHER_DB_REDIS_CLUSTER_NODES` | `[]` |
| `RUSTYPUSHER_DB_REDIS_INSTANCE_NAME` | `mymaster` |

</details>

<details>
<summary>Horizontal scaling</summary>

See [the documentation](docs/advanced-usage/horizontal-scaling.md).

| Variable | Default |
| --- | --- |
| `RUSTYPUSHER_ADAPTER_DRIVER` | `local` |
| `RUSTYPUSHER_ADAPTER_REDIS_PREFIX` | |
| `RUSTYPUSHER_ADAPTER_REDIS_CLUSTER_MODE` | `false` |
| `RUSTYPUSHER_ADAPTER_REDIS_REQUESTS_TIMEOUT` | `5000` |
| `RUSTYPUSHER_ADAPTER_REDIS_SUB_OPTIONS` | `{}` |
| `RUSTYPUSHER_ADAPTER_REDIS_PUB_OPTIONS` | `{}` |
| `RUSTYPUSHER_ADAPTER_NATS_PREFIX` | |
| `RUSTYPUSHER_ADAPTER_NATS_SERVERS` | `["127.0.0.1:4222"]` |
| `RUSTYPUSHER_ADAPTER_NATS_USER` | |
| `RUSTYPUSHER_ADAPTER_NATS_PASSWORD` | |
| `RUSTYPUSHER_ADAPTER_NATS_TOKEN` | |
| `RUSTYPUSHER_ADAPTER_NATS_TIMEOUT` | `10000` |
| `RUSTYPUSHER_ADAPTER_NATS_REQUESTS_TIMEOUT` | `5000` |
| `RUSTYPUSHER_ADAPTER_NATS_NODES_NUMBER` | |

</details>

<details>
<summary>Limits</summary>

See [the documentation](docs/rate-limiting-and-limits/events-and-channels-limits.md).

| Variable | Default |
| --- | --- |
| `RUSTYPUSHER_CHANNEL_LIMITS_MAX_NAME_LENGTH` | `200` |
| `RUSTYPUSHER_CHANNEL_CACHE_TTL` | `3600` |
| `RUSTYPUSHER_EVENT_MAX_BATCH_SIZE` | `10` |
| `RUSTYPUSHER_EVENT_MAX_CHANNELS_AT_ONCE` | `100` |
| `RUSTYPUSHER_EVENT_MAX_NAME_LENGTH` | `200` |
| `RUSTYPUSHER_EVENT_MAX_SIZE_IN_KB` | `100` |
| `RUSTYPUSHER_PRESENCE_MAX_MEMBER_SIZE` | `2` |
| `RUSTYPUSHER_PRESENCE_MAX_MEMBERS` | `100` |

</details>

<details>
<summary>Rate limiter</summary>

See [the documentation](docs/rate-limiting-and-limits/rate-limiting.md).

| Variable | Default |
| --- | --- |
| `RUSTYPUSHER_RATE_LIMITER_DRIVER` | `local` |
| `RUSTYPUSHER_RATE_LIMITER_REDIS_OPTIONS` | `{}` |
| `RUSTYPUSHER_RATE_LIMITER_REDIS_CLUSTER_MODE` | `false` |

</details>

<details>
<summary>Cache</summary>

See [the documentation](docs/advanced-usage/caching.md).

| Variable | Default |
| --- | --- |
| `RUSTYPUSHER_CACHE_DRIVER` | `memory` |
| `RUSTYPUSHER_CACHE_REDIS_CLUSTER_MODE` | `false` |
| `RUSTYPUSHER_CACHE_REDIS_OPTIONS` | `{}` |

</details>

<details>
<summary>Webhooks</summary>

See [the documentation](docs/advanced-usage/webhooks.md).

| Variable | Default |
| --- | --- |
| `RUSTYPUSHER_WEBHOOKS_BATCHING` | `false` |
| `RUSTYPUSHER_WEBHOOKS_BATCHING_DURATION` | `50` |

</details>

<details>
<summary>Queues</summary>

See [the documentation](docs/advanced-usage/queues.md).

| Variable | Default |
| --- | --- |
| `RUSTYPUSHER_QUEUE_DRIVER` | `sync` |
| `RUSTYPUSHER_QUEUE_REDIS_CONCURRENCY` | `1` |
| `RUSTYPUSHER_QUEUE_REDIS_OPTIONS` | `{}` |
| `RUSTYPUSHER_QUEUE_REDIS_CLUSTER_MODE` | `false` |
| `RUSTYPUSHER_QUEUE_SQS_REGION` | `us-east-1` |
| `RUSTYPUSHER_QUEUE_SQS_CLIENT_OPTIONS` | `{}` |
| `RUSTYPUSHER_QUEUE_SQS_URL` | |
| `RUSTYPUSHER_QUEUE_SQS_ENDPOINT` | |
| `RUSTYPUSHER_QUEUE_SQS_PROCESS_BATCH` | `false` |
| `RUSTYPUSHER_QUEUE_SQS_BATCH_SIZE` | `1` |
| `RUSTYPUSHER_QUEUE_SQS_POLLING_WAIT_TIME_MS` | `0` |

</details>

<details>
<summary>Metrics</summary>

See [the documentation](docs/advanced-usage/prometheus-metrics.md).

| Variable | Default |
| --- | --- |
| `RUSTYPUSHER_METRICS_ENABLED` | `false` |
| `RUSTYPUSHER_METRICS_DRIVER` | `prometheus` |
| `RUSTYPUSHER_METRICS_HOST` | `0.0.0.0` |
| `RUSTYPUSHER_METRICS_PROMETHEUS_PREFIX` | `rustypusher_` |
| `RUSTYPUSHER_METRICS_SERVER_PORT` | `9601` |

</details>

<details>
<summary>Debugger</summary>

See [the documentation](docs/advanced-usage/debugger.md).

| Variable | Default |
| --- | --- |
| `RUSTYPUSHER_DEBUGGER_ENABLED` | `false` |
| `RUSTYPUSHER_DEBUGGER_PASSWORD` | |

</details>

## Debugger

See connections, subscriptions, events, webhooks and errors as they happen, and send events yourself. Start
the server with `RUSTYPUSHER_DEBUGGER_ENABLED=true` and open `http://localhost:6001/debugger`.

[![The debugger, with a list of recent activity, a form to send an event and a table of channels](docs/images/debugger.png)](docs/advanced-usage/debugger.md)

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
