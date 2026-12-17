# Redis configuration

Redis can be used for [scaling](../advanced-usage/horizontal-scaling.md),
[rate limits](../rate-limiting-and-limits/rate-limiting.md), [queues](../advanced-usage/queues.md) and
[caching](../advanced-usage/caching.md). Choose `redis` as the driver of each. They all share this
connection:

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_DB_REDIS_HOST` | `127.0.0.1` | The host |
| `RUSTYPUSHER_DB_REDIS_PORT` | `6379` | The port |
| `RUSTYPUSHER_DB_REDIS_DB` | `0` | The database number |
| `RUSTYPUSHER_DB_REDIS_USERNAME` | | The username |
| `RUSTYPUSHER_DB_REDIS_PASSWORD` | | The password |
| `RUSTYPUSHER_DB_REDIS_KEY_PREFIX` | | Put in front of every key |

The server does not start when it cannot connect. After that, lost connections are restored
automatically.

> [!NOTE]
> The key prefix does not apply to the channels that servers talk to each other on. These have their
> own setting, `RUSTYPUSHER_ADAPTER_REDIS_PREFIX`.

## Redis Sentinel

> [!NOTE]
> This is [not tested yet](../known-limitations.md#not-tested-yet).

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_DB_REDIS_SENTINELS` | | The sentinels, as JSON |
| `RUSTYPUSHER_DB_REDIS_SENTINEL_PASSWORD` | | The password of the sentinels |
| `RUSTYPUSHER_DB_REDIS_INSTANCE_NAME` | `mymaster` | The name of the master |

```bash
RUSTYPUSHER_DB_REDIS_SENTINELS='[{"host": "10.0.0.1", "port": 26379}, {"host": "10.0.0.2", "port": 26379}]'
```

When there are sentinels, the host and port above are not used.

## Redis Cluster

> [!NOTE]
> This is [not tested yet](../known-limitations.md#not-tested-yet).

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_DB_REDIS_CLUSTER_NODES` | `[]` | Some of the nodes, as JSON. The others are found by asking them. |
| `RUSTYPUSHER_ADAPTER_REDIS_CLUSTER_MODE` | `false` | Use the cluster for scaling |
| `RUSTYPUSHER_RATE_LIMITER_REDIS_CLUSTER_MODE` | `false` | Use the cluster for rate limits |
| `RUSTYPUSHER_QUEUE_REDIS_CLUSTER_MODE` | `false` | Use the cluster for queues |
| `RUSTYPUSHER_CACHE_REDIS_CLUSTER_MODE` | `false` | Use the cluster for caching |

```bash
RUSTYPUSHER_DB_REDIS_CLUSTER_NODES='[{"host": "10.0.0.1", "port": 7000}, {"host": "10.0.0.2", "port": 7000}]'
```

Cluster mode is turned on separately for each purpose.

## Different servers for different purposes

Each purpose can replace some of the shared settings with its own, as JSON:

| Name | Default | Purpose |
| --- | --- | --- |
| `RUSTYPUSHER_ADAPTER_REDIS_PUB_OPTIONS` | `{}` | Publishing to the other servers |
| `RUSTYPUSHER_ADAPTER_REDIS_SUB_OPTIONS` | `{}` | Receiving from the other servers |
| `RUSTYPUSHER_RATE_LIMITER_REDIS_OPTIONS` | `{}` | Rate limits |
| `RUSTYPUSHER_QUEUE_REDIS_OPTIONS` | `{}` | Queues |
| `RUSTYPUSHER_CACHE_REDIS_OPTIONS` | `{}` | Caching |

```bash
RUSTYPUSHER_CACHE_REDIS_OPTIONS='{"host": "cache.internal", "password": "secret", "tls": true}'
```

The possible keys are `host`, `port`, `db`, `username`, `password`, `keyPrefix`, `sentinels`,
`sentinelPassword`, `name`, `clusterNodes` and `tls`. Other ioredis options are ignored.

## TLS

Set `tls` to `true` in the options above, or for all purposes at once in the
[configuration file](configuration.md):

```json
{
    "database.redis.host": "redis.example.com",
    "database.redis.tls": true
}
```

The server's certificate has to be signed by an authority that your system trusts.
