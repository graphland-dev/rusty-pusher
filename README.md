<h1><img src="docs/images/logo-wordmark.svg" alt="sockcast" height="80"></h1>

A free, Pusher-compatible WebSockets server, written in Rust. Laravel Echo, `pusher-js` and the Pusher
server libraries work with it by changing the host and port.

- Public, private, encrypted, presence and cache channels, client events and user authentication
- About 1,000,000 messages per second, and 10,000 connections in 40 MB, [on one Apple M3 Pro](docs/benchmarks.md)
- Apps from the configuration, MySQL, Postgres or DynamoDB
- Several servers connected through Redis or NATS
- Webhooks, rate limits and Prometheus metrics
- A [debugger](docs/advanced-usage/debugger.md) in the browser, with `SOCKCAST_DEBUGGER_ENABLED=true`

## Quick start

With [Docker](https://hub.docker.com/r/graphland/sockcast):

```bash
docker run -p 6001:6001 graphland/sockcast
```

Or from source, with Rust:

```bash
cargo build --release
```

```bash
./target/release/sockcast start
```

It listens on port 6001, with an app whose id, key and secret are `app-id`, `app-key` and `app-secret`.
Set your own with `SOCKCAST_DEFAULT_APP_ID`, `SOCKCAST_DEFAULT_APP_KEY` and
`SOCKCAST_DEFAULT_APP_SECRET` before others can reach the server.

## Environment variables

Pass them to Docker with `-e`, or set them before starting the server. These are the ones most people need:

```bash
docker run -p 6001:6001 \
    -e SOCKCAST_DEFAULT_APP_ID=my-app \
    -e SOCKCAST_DEFAULT_APP_KEY=my-key \
    -e SOCKCAST_DEFAULT_APP_SECRET=my-secret \
    -e SOCKCAST_DEFAULT_APP_ENABLE_CLIENT_MESSAGES=true \
    -e SOCKCAST_DEBUGGER_ENABLED=true \
    -e SOCKCAST_DEBUGGER_PASSWORD=a-long-password \
    graphland/sockcast
```

All available variables and their defaults:

<details>
<summary>General</summary>

See [the documentation](docs/getting-started/configuration.md).

| Variable | Default |
| --- | --- |
| `SOCKCAST_DEBUG` | `false` |
| `SOCKCAST_HOST` | `0.0.0.0` |
| `SOCKCAST_HTTP_ACCEPT_TRAFFIC_MEMORY_THRESHOLD` | `85` |
| `SOCKCAST_MODE` | `full` |
| `SOCKCAST_PORT` | `6001` |
| `SOCKCAST_PATH_PREFIX` | |
| `SOCKCAST_SHUTDOWN_GRACE_PERIOD` | `3000` |
| `SOCKCAST_USER_AUTHENTICATION_TIMEOUT` | `30000` |

</details>

<details>
<summary>SSL</summary>

See [the documentation](docs/getting-started/ssl-configuration.md).

| Variable | Default |
| --- | --- |
| `SOCKCAST_SSL_CERT` | |
| `SOCKCAST_SSL_KEY` | |

</details>

<details>
<summary>Default app</summary>

See [the documentation](docs/app-management/array-driver.md).

| Variable | Default |
| --- | --- |
| `SOCKCAST_DEFAULT_APP_ID` | `app-id` |
| `SOCKCAST_DEFAULT_APP_KEY` | `app-key` |
| `SOCKCAST_DEFAULT_APP_SECRET` | `app-secret` |
| `SOCKCAST_DEFAULT_APP_MAX_CONNS` | `-1` |
| `SOCKCAST_DEFAULT_APP_ENABLE_CLIENT_MESSAGES` | `false` |
| `SOCKCAST_DEFAULT_APP_ENABLED` | `true` |
| `SOCKCAST_DEFAULT_APP_MAX_BACKEND_EVENTS_PER_SEC` | `-1` |
| `SOCKCAST_DEFAULT_APP_MAX_CLIENT_EVENTS_PER_SEC` | `-1` |
| `SOCKCAST_DEFAULT_APP_MAX_READ_REQ_PER_SEC` | `-1` |
| `SOCKCAST_DEFAULT_APP_USER_AUTHENTICATION` | `false` |
| `SOCKCAST_DEFAULT_APP_WEBHOOKS` | `[]` |

</details>

<details>
<summary>App management</summary>

See [the documentation](docs/app-management/introduction.md).

| Variable | Default |
| --- | --- |
| `SOCKCAST_APP_MANAGER_DRIVER` | `array` |
| `SOCKCAST_APP_MANAGER_CACHE_ENABLED` | `false` |
| `SOCKCAST_APP_MANAGER_CACHE_TTL` | `-1` |
| `SOCKCAST_APP_MANAGER_DYNAMODB_TABLE` | `apps` |
| `SOCKCAST_APP_MANAGER_DYNAMODB_REGION` | `us-east-1` |
| `SOCKCAST_APP_MANAGER_DYNAMODB_ENDPOINT` | |
| `SOCKCAST_APP_MANAGER_MYSQL_TABLE` | `apps` |
| `SOCKCAST_APP_MANAGER_POSTGRES_TABLE` | `apps` |

</details>

<details>
<summary>Databases</summary>

See [the documentation](docs/app-management/sql-drivers.md).

| Variable | Default |
| --- | --- |
| `SOCKCAST_DB_POOLING_ENABLED` | `false` |
| `SOCKCAST_DB_POOLING_MIN` | `0` |
| `SOCKCAST_DB_POOLING_MAX` | `7` |
| `SOCKCAST_DB_MYSQL_HOST` | `127.0.0.1` |
| `SOCKCAST_DB_MYSQL_PORT` | `3306` |
| `SOCKCAST_DB_MYSQL_USERNAME` | `root` |
| `SOCKCAST_DB_MYSQL_PASSWORD` | `password` |
| `SOCKCAST_DB_MYSQL_DATABASE` | `main` |
| `SOCKCAST_DB_POSTGRES_HOST` | `127.0.0.1` |
| `SOCKCAST_DB_POSTGRES_PORT` | `5432` |
| `SOCKCAST_DB_POSTGRES_USERNAME` | `postgres` |
| `SOCKCAST_DB_POSTGRES_PASSWORD` | `password` |
| `SOCKCAST_DB_POSTGRES_DATABASE` | `main` |

</details>

<details>
<summary>Redis</summary>

See [the documentation](docs/getting-started/redis-configuration.md).

| Variable | Default |
| --- | --- |
| `SOCKCAST_DB_REDIS_HOST` | `127.0.0.1` |
| `SOCKCAST_DB_REDIS_PORT` | `6379` |
| `SOCKCAST_DB_REDIS_DB` | `0` |
| `SOCKCAST_DB_REDIS_USERNAME` | |
| `SOCKCAST_DB_REDIS_PASSWORD` | |
| `SOCKCAST_DB_REDIS_KEY_PREFIX` | |
| `SOCKCAST_DB_REDIS_SENTINELS` | |
| `SOCKCAST_DB_REDIS_SENTINEL_PASSWORD` | |
| `SOCKCAST_DB_REDIS_CLUSTER_NODES` | `[]` |
| `SOCKCAST_DB_REDIS_INSTANCE_NAME` | `mymaster` |

</details>

<details>
<summary>Horizontal scaling</summary>

See [the documentation](docs/advanced-usage/horizontal-scaling.md).

| Variable | Default |
| --- | --- |
| `SOCKCAST_ADAPTER_DRIVER` | `local` |
| `SOCKCAST_ADAPTER_REDIS_PREFIX` | |
| `SOCKCAST_ADAPTER_REDIS_CLUSTER_MODE` | `false` |
| `SOCKCAST_ADAPTER_REDIS_REQUESTS_TIMEOUT` | `5000` |
| `SOCKCAST_ADAPTER_REDIS_SUB_OPTIONS` | `{}` |
| `SOCKCAST_ADAPTER_REDIS_PUB_OPTIONS` | `{}` |
| `SOCKCAST_ADAPTER_NATS_PREFIX` | |
| `SOCKCAST_ADAPTER_NATS_SERVERS` | `["127.0.0.1:4222"]` |
| `SOCKCAST_ADAPTER_NATS_USER` | |
| `SOCKCAST_ADAPTER_NATS_PASSWORD` | |
| `SOCKCAST_ADAPTER_NATS_TOKEN` | |
| `SOCKCAST_ADAPTER_NATS_TIMEOUT` | `10000` |
| `SOCKCAST_ADAPTER_NATS_REQUESTS_TIMEOUT` | `5000` |
| `SOCKCAST_ADAPTER_NATS_NODES_NUMBER` | |

</details>

<details>
<summary>Limits</summary>

See [the documentation](docs/rate-limiting-and-limits/events-and-channels-limits.md).

| Variable | Default |
| --- | --- |
| `SOCKCAST_CHANNEL_LIMITS_MAX_NAME_LENGTH` | `200` |
| `SOCKCAST_CHANNEL_CACHE_TTL` | `3600` |
| `SOCKCAST_EVENT_MAX_BATCH_SIZE` | `10` |
| `SOCKCAST_EVENT_MAX_CHANNELS_AT_ONCE` | `100` |
| `SOCKCAST_EVENT_MAX_NAME_LENGTH` | `200` |
| `SOCKCAST_EVENT_MAX_SIZE_IN_KB` | `100` |
| `SOCKCAST_PRESENCE_MAX_MEMBER_SIZE` | `2` |
| `SOCKCAST_PRESENCE_MAX_MEMBERS` | `100` |

</details>

<details>
<summary>Rate limiter</summary>

See [the documentation](docs/rate-limiting-and-limits/rate-limiting.md).

| Variable | Default |
| --- | --- |
| `SOCKCAST_RATE_LIMITER_DRIVER` | `local` |
| `SOCKCAST_RATE_LIMITER_REDIS_OPTIONS` | `{}` |
| `SOCKCAST_RATE_LIMITER_REDIS_CLUSTER_MODE` | `false` |

</details>

<details>
<summary>Cache</summary>

See [the documentation](docs/advanced-usage/caching.md).

| Variable | Default |
| --- | --- |
| `SOCKCAST_CACHE_DRIVER` | `memory` |
| `SOCKCAST_CACHE_REDIS_CLUSTER_MODE` | `false` |
| `SOCKCAST_CACHE_REDIS_OPTIONS` | `{}` |

</details>

<details>
<summary>Webhooks</summary>

See [the documentation](docs/advanced-usage/webhooks.md).

| Variable | Default |
| --- | --- |
| `SOCKCAST_WEBHOOKS_BATCHING` | `false` |
| `SOCKCAST_WEBHOOKS_BATCHING_DURATION` | `50` |

</details>

<details>
<summary>Queues</summary>

See [the documentation](docs/advanced-usage/queues.md).

| Variable | Default |
| --- | --- |
| `SOCKCAST_QUEUE_DRIVER` | `sync` |
| `SOCKCAST_QUEUE_REDIS_CONCURRENCY` | `1` |
| `SOCKCAST_QUEUE_REDIS_OPTIONS` | `{}` |
| `SOCKCAST_QUEUE_REDIS_CLUSTER_MODE` | `false` |
| `SOCKCAST_QUEUE_SQS_REGION` | `us-east-1` |
| `SOCKCAST_QUEUE_SQS_CLIENT_OPTIONS` | `{}` |
| `SOCKCAST_QUEUE_SQS_URL` | |
| `SOCKCAST_QUEUE_SQS_ENDPOINT` | |
| `SOCKCAST_QUEUE_SQS_PROCESS_BATCH` | `false` |
| `SOCKCAST_QUEUE_SQS_BATCH_SIZE` | `1` |
| `SOCKCAST_QUEUE_SQS_POLLING_WAIT_TIME_MS` | `0` |

</details>

<details>
<summary>Metrics</summary>

See [the documentation](docs/advanced-usage/prometheus-metrics.md).

| Variable | Default |
| --- | --- |
| `SOCKCAST_METRICS_ENABLED` | `false` |
| `SOCKCAST_METRICS_DRIVER` | `prometheus` |
| `SOCKCAST_METRICS_HOST` | `0.0.0.0` |
| `SOCKCAST_METRICS_PROMETHEUS_PREFIX` | `sockcast_` |
| `SOCKCAST_METRICS_SERVER_PORT` | `9601` |

</details>

<details>
<summary>Debugger</summary>

See [the documentation](docs/advanced-usage/debugger.md).

| Variable | Default |
| --- | --- |
| `SOCKCAST_DEBUGGER_ENABLED` | `false` |
| `SOCKCAST_DEBUGGER_PASSWORD` | |

</details>

## Debugger

See connections, subscriptions, events, webhooks and errors as they happen, and send events yourself. Start
the server with `SOCKCAST_DEBUGGER_ENABLED=true` and open `http://localhost:6001/debugger`.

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
