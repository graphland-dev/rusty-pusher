# Horizontal scaling

One server uses all the cores of its machine and goes a long way; see the
[benchmarks](../benchmarks.md). Run several to survive the loss of a machine, to update without
downtime, or because one is not enough.

Clients of the same channel can then be connected to different servers, so these have to pass events on
to each other. That is the task of the adapter:

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_ADAPTER_DRIVER` | `local` | `local`, `redis` or `nats` |

Presence channels, channel lists, connection limits and
[terminating users](user-authentication.md#disconnecting-a-user) also work across servers.

## Redis

```dotenv
RUSTYPUSHER_ADAPTER_DRIVER=redis
RUSTYPUSHER_DB_REDIS_HOST=10.0.0.5
```

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_ADAPTER_REDIS_PREFIX` | | Separates groups of servers that share a Redis server |
| `RUSTYPUSHER_ADAPTER_REDIS_REQUESTS_TIMEOUT` | `5000` | Milliseconds to wait for answers of other servers |
| `RUSTYPUSHER_ADAPTER_REDIS_CLUSTER_MODE` | `false` | See [Redis Cluster](../getting-started/redis-configuration.md#redis-cluster) |
| `RUSTYPUSHER_ADAPTER_REDIS_PUB_OPTIONS` | `{}` | See [different servers](../getting-started/redis-configuration.md#different-servers-for-different-purposes) |
| `RUSTYPUSHER_ADAPTER_REDIS_SUB_OPTIONS` | `{}` | See [different servers](../getting-started/redis-configuration.md#different-servers-for-different-purposes) |

Only Redis pub/sub is used for this, so nothing is stored. Database numbers do not separate pub/sub
messages. If two environments share a Redis server, give each its own prefix.

## NATS

```dotenv
RUSTYPUSHER_ADAPTER_DRIVER=nats
RUSTYPUSHER_ADAPTER_NATS_SERVERS=["10.0.0.5:4222"]
```

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_ADAPTER_NATS_SERVERS` | `["127.0.0.1:4222"]` | The NATS servers, as JSON or separated by commas |
| `RUSTYPUSHER_ADAPTER_NATS_USER` | | The username |
| `RUSTYPUSHER_ADAPTER_NATS_PASSWORD` | | The password |
| `RUSTYPUSHER_ADAPTER_NATS_TOKEN` | | A token, instead of a username and password |
| `RUSTYPUSHER_ADAPTER_NATS_PREFIX` | | Separates groups of servers that share NATS |
| `RUSTYPUSHER_ADAPTER_NATS_TIMEOUT` | `10000` | Milliseconds to wait for a connection |
| `RUSTYPUSHER_ADAPTER_NATS_REQUESTS_TIMEOUT` | `5000` | Milliseconds to wait for answers of other servers |
| `RUSTYPUSHER_ADAPTER_NATS_NODES_NUMBER` | | The fixed number of servers; see below |

Servers find each other by themselves, and notice within seconds when one is gone. You normally leave
`RUSTYPUSHER_ADAPTER_NATS_NODES_NUMBER` unset. If you do set it, it must be the exact number of servers, or
requests between them have to wait for the timeout.

JetStream is not needed.

## Which one to choose

Choose the one you already run. If you have neither, take Redis: it can also be used for
[rate limits](../rate-limiting-and-limits/rate-limiting.md), [queues](queues.md) and
[caching](caching.md).

Either way it handles every event of every app, so keep it close to the servers. While it is
unavailable, clients stay connected but only receive events that were sent to their own server.

## What else to share

By default these belong to a single server. Move them to Redis when you run several:

| Setting | Why |
| --- | --- |
| `RUSTYPUSHER_RATE_LIMITER_DRIVER=redis` | Otherwise limits apply per server |
| `RUSTYPUSHER_CACHE_DRIVER=redis` | Otherwise [cache channels](caching.md) only know events sent to the same server |
| `RUSTYPUSHER_QUEUE_DRIVER=redis` | Optional; keeps [webhooks](queues.md) when a server stops |

## Load balancing

Any load balancer that supports WebSockets will do. Sticky sessions are not needed, as a client only has
one connection. Balance by the number of connections rather than in turns, since connections last long.
Use `/ready` as the [health check](graceful-shutdowns.md#health-checks).
