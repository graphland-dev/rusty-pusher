# Configuring the server

Settings come from environment variables, a JSON file, or both. When a setting is in both, the
environment variable wins.

## Environment variables

```bash
RUSTYPUSHER_PORT=6002 RUSTYPUSHER_DEBUG=1 rustypusher start
```

A `.env` file in the directory you start the server from, or one above it, is read as well. It does
not replace variables that are already set.

```dotenv
RUSTYPUSHER_PORT=6002
RUSTYPUSHER_DEBUG=1
```

Lists and objects are written as JSON:

```bash
RUSTYPUSHER_ADAPTER_NATS_SERVERS='["10.0.0.1:4222", "10.0.0.2:4222"]' rustypusher start
```

All of them are listed under [environment variables](../environment-variables.md).

## Configuration file

```bash
rustypusher start --config /path/to/config.json
```

Keys can be nested, or written with dots:

```json
{
    "debug": true,
    "port": 6002,
    "cors": {
        "origin": ["https://example.com"]
    },
    "metrics.enabled": true,
    "appManager.array.apps": [
        {
            "id": "some-id",
            "key": "some-key",
            "secret": "some-secret",
            "webhooks": [
                { "url": "https://example.com/webhooks", "event_types": ["channel_occupied"] }
            ]
        }
    ]
}
```

Anything you leave out keeps its default, with one exception: a list, such as that of the apps or
`cors.origin`, replaces the default list as a whole. The
[reference](../environment-variables.md) shows the key that belongs to each variable.

## General settings

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_HOST` | `0.0.0.0` | The address to listen on |
| `RUSTYPUSHER_PORT` | `6001` | The port for WebSockets and the REST API |
| `RUSTYPUSHER_PATH_PREFIX` | | Put every route of both ports below this path, such as `/ws` |
| `RUSTYPUSHER_MODE` | `full` | `full`, `server` or `worker`; see [queues](../advanced-usage/queues.md#running-modes) |
| `RUSTYPUSHER_DEBUG` | `false` | Log more details |

With a path prefix, set `wsPath` in `pusher-js`. The prefix is also part of the path that API requests
are signed for, so check that your backend library includes it there.

### CORS

These can only be set in the configuration file:

| Key | Default |
| --- | --- |
| `cors.origin` | `["*"]` |
| `cors.methods` | `["GET", "POST", "PUT", "DELETE", "OPTIONS"]` |
| `cors.allowedHeaders` | `Origin`, `Content-Type`, `X-Auth-Token`, `X-Requested-With`, `Accept`, `Authorization`, `X-CSRF-TOKEN`, `XSRF-TOKEN`, `X-Socket-Id` |

They are HTTP headers on API responses, and do not restrict which websites can open a WebSocket.

## Logging

Logs go to the standard output. `RUSTYPUSHER_DEBUG=1` adds details on webhooks and failed connections. For
finer control use `RUST_LOG`, for example `RUST_LOG=warn` to only see problems.
