# Rate limiting

You can limit how much each [app](../app-management/introduction.md) does per second. Nothing is limited
by default.

| App setting | Variable for the default app | What it limits |
| --- | --- | --- |
| `maxBackendEventsPerSecond` | `RUSTYPUSHER_DEFAULT_APP_MAX_BACKEND_EVENTS_PER_SEC` | Events sent through the REST API |
| `maxClientEventsPerSecond` | `RUSTYPUSHER_DEFAULT_APP_MAX_CLIENT_EVENTS_PER_SEC` | Client events, for each connection |
| `maxReadRequestsPerSecond` | `RUSTYPUSHER_DEFAULT_APP_MAX_READ_REQ_PER_SEC` | API requests for channels and users |

`-1` means unlimited, and `0` blocks everything.

An event that is sent to several channels counts once for each of them. All events in a batch are
counted, and a batch that does not fit is refused as a whole.

## When a limit is reached

API requests fail with status `429`. Successful ones have these headers when there is a limit:

| Header | Meaning |
| --- | --- |
| `X-RateLimit-Limit` | What is allowed per second |
| `X-RateLimit-Remaining` | What is left of it |
| `Retry-After` | Seconds until the count starts again, such as `0.25` |

Clients that send too many events receive a `pusher:error` event with code `4301`. They stay connected,
and the event is not delivered.

## Drivers

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_RATE_LIMITER_DRIVER` | `local` | `local` or `redis` |

With `local`, every server counts for itself, so three servers together allow three times as much. Use
`redis` to count for all of them, with the [shared Redis connection](../getting-started/redis-configuration.md).
Every limited request then waits for Redis. When Redis is unavailable, limited requests are refused.
