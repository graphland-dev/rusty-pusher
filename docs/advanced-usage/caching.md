# Cache channels & caching

## Cache channels

A cache channel remembers its last event, and sends it to clients when they subscribe. They see
something right away instead of waiting for the next event. This suits channels where the latest event
is all you need, such as a price or a status.

A channel is a cache channel if its name contains `cache-`. It can be combined with other types:
`cache-prices`, `private-cache-prices`, `private-encrypted-cache-prices` and `presence-cache-room`.

```js
const channel = pusher.subscribe('cache-prices');
channel.bind('updated', prices => show(prices));
channel.bind('pusher:cache_miss', () => loadPrices());
```

Clients receive `pusher:cache_miss` if there is no event. Your backend can learn about it through the
`cache_miss` [webhook](webhooks.md), and then send one.

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_CHANNEL_CACHE_TTL` | `3600` | Seconds to remember events for. `0` is forever. |

Only events from the REST API are remembered, not those of clients.

## Cache driver

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_CACHE_DRIVER` | `memory` | `memory` or `redis` |
| `RUSTYPUSHER_CACHE_REDIS_OPTIONS` | `{}` | See [different servers](../getting-started/redis-configuration.md#different-servers-for-different-purposes) |
| `RUSTYPUSHER_CACHE_REDIS_CLUSTER_MODE` | `false` | See [Redis Cluster](../getting-started/redis-configuration.md#redis-cluster) |

It holds the events of cache channels, and [apps](../app-management/introduction.md#caching) when you
turn that on. With `memory`, every server has its own, which is lost when it restarts.

Use `redis` when you run [several servers](horizontal-scaling.md). An event is only remembered by the
server that received it, so without Redis clients of the other servers get a cache miss.

> [!NOTE]
> With app caching on, the secrets of your apps are stored in Redis too.
