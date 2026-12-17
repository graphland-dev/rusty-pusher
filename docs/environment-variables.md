# Environment variables

Every setting, with its key in the [configuration file](getting-started/configuration.md#configuration-file)
and its default. Follow the links for explanations.

## General

See [Configuring the server](getting-started/configuration.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `RUSTYPUSHER_DEBUG` | `debug` | `false` |
| `RUSTYPUSHER_HOST` | `host` | `0.0.0.0` |
| `RUSTYPUSHER_HTTP_ACCEPT_TRAFFIC_MEMORY_THRESHOLD` | `httpApi.acceptTraffic.memoryThreshold` | `85` |
| `RUSTYPUSHER_MODE` | `mode` | `full` |
| `RUSTYPUSHER_PORT` | `port` | `6001` |
| `RUSTYPUSHER_PATH_PREFIX` | `pathPrefix` | |
| `RUSTYPUSHER_SHUTDOWN_GRACE_PERIOD` | `shutdownGracePeriod` | `3000` |
| `RUSTYPUSHER_USER_AUTHENTICATION_TIMEOUT` | `userAuthenticationTimeout` | `30000` |

## SSL

See [SSL configuration](getting-started/ssl-configuration.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `RUSTYPUSHER_SSL_CERT` | `ssl.certPath` | |
| `RUSTYPUSHER_SSL_KEY` | `ssl.keyPath` | |
| `RUSTYPUSHER_SSL_PASS` | `ssl.passphrase` | |
| `RUSTYPUSHER_SSL_CA` | `ssl.caPath` | |

## Default app

See [Array driver](app-management/array-driver.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `RUSTYPUSHER_DEFAULT_APP_ID` | `appManager.array.apps.0.id` | `app-id` |
| `RUSTYPUSHER_DEFAULT_APP_KEY` | `appManager.array.apps.0.key` | `app-key` |
| `RUSTYPUSHER_DEFAULT_APP_SECRET` | `appManager.array.apps.0.secret` | `app-secret` |
| `RUSTYPUSHER_DEFAULT_APP_MAX_CONNS` | `appManager.array.apps.0.maxConnections` | `-1` |
| `RUSTYPUSHER_DEFAULT_APP_ENABLE_CLIENT_MESSAGES` | `appManager.array.apps.0.enableClientMessages` | `false` |
| `RUSTYPUSHER_DEFAULT_APP_ENABLED` | `appManager.array.apps.0.enabled` | `true` |
| `RUSTYPUSHER_DEFAULT_APP_MAX_BACKEND_EVENTS_PER_SEC` | `appManager.array.apps.0.maxBackendEventsPerSecond` | `-1` |
| `RUSTYPUSHER_DEFAULT_APP_MAX_CLIENT_EVENTS_PER_SEC` | `appManager.array.apps.0.maxClientEventsPerSecond` | `-1` |
| `RUSTYPUSHER_DEFAULT_APP_MAX_READ_REQ_PER_SEC` | `appManager.array.apps.0.maxReadRequestsPerSecond` | `-1` |
| `RUSTYPUSHER_DEFAULT_APP_USER_AUTHENTICATION` | `appManager.array.apps.0.enableUserAuthentication` | `false` |
| `RUSTYPUSHER_DEFAULT_APP_WEBHOOKS` | `appManager.array.apps.0.webhooks` | `[]` |

## App management

See [App management](app-management/introduction.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `RUSTYPUSHER_APP_MANAGER_DRIVER` | `appManager.driver` | `array` |
| `RUSTYPUSHER_APP_MANAGER_CACHE_ENABLED` | `appManager.cache.enabled` | `false` |
| `RUSTYPUSHER_APP_MANAGER_CACHE_TTL` | `appManager.cache.ttl` | `-1` |
| `RUSTYPUSHER_APP_MANAGER_DYNAMODB_TABLE` | `appManager.dynamodb.table` | `apps` |
| `RUSTYPUSHER_APP_MANAGER_DYNAMODB_REGION` | `appManager.dynamodb.region` | `us-east-1` |
| `RUSTYPUSHER_APP_MANAGER_DYNAMODB_ENDPOINT` | `appManager.dynamodb.endpoint` | |
| `RUSTYPUSHER_APP_MANAGER_MYSQL_TABLE` | `appManager.mysql.table` | `apps` |
| `RUSTYPUSHER_APP_MANAGER_POSTGRES_TABLE` | `appManager.postgres.table` | `apps` |

## Databases

See [SQL drivers](app-management/sql-drivers.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `RUSTYPUSHER_DB_POOLING_ENABLED` | `databasePooling.enabled` | `false` |
| `RUSTYPUSHER_DB_POOLING_MIN` | `databasePooling.min` | `0` |
| `RUSTYPUSHER_DB_POOLING_MAX` | `databasePooling.max` | `7` |
| `RUSTYPUSHER_DB_MYSQL_HOST` | `database.mysql.host` | `127.0.0.1` |
| `RUSTYPUSHER_DB_MYSQL_PORT` | `database.mysql.port` | `3306` |
| `RUSTYPUSHER_DB_MYSQL_USERNAME` | `database.mysql.user` | `root` |
| `RUSTYPUSHER_DB_MYSQL_PASSWORD` | `database.mysql.password` | `password` |
| `RUSTYPUSHER_DB_MYSQL_DATABASE` | `database.mysql.database` | `main` |
| `RUSTYPUSHER_DB_POSTGRES_HOST` | `database.postgres.host` | `127.0.0.1` |
| `RUSTYPUSHER_DB_POSTGRES_PORT` | `database.postgres.port` | `5432` |
| `RUSTYPUSHER_DB_POSTGRES_USERNAME` | `database.postgres.user` | `postgres` |
| `RUSTYPUSHER_DB_POSTGRES_PASSWORD` | `database.postgres.password` | `password` |
| `RUSTYPUSHER_DB_POSTGRES_DATABASE` | `database.postgres.database` | `main` |

## Redis

See [Redis configuration](getting-started/redis-configuration.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `RUSTYPUSHER_DB_REDIS_HOST` | `database.redis.host` | `127.0.0.1` |
| `RUSTYPUSHER_DB_REDIS_PORT` | `database.redis.port` | `6379` |
| `RUSTYPUSHER_DB_REDIS_DB` | `database.redis.db` | `0` |
| `RUSTYPUSHER_DB_REDIS_USERNAME` | `database.redis.username` | |
| `RUSTYPUSHER_DB_REDIS_PASSWORD` | `database.redis.password` | |
| `RUSTYPUSHER_DB_REDIS_KEY_PREFIX` | `database.redis.keyPrefix` | |
| `RUSTYPUSHER_DB_REDIS_SENTINELS` | `database.redis.sentinels` | |
| `RUSTYPUSHER_DB_REDIS_SENTINEL_PASSWORD` | `database.redis.sentinelPassword` | |
| `RUSTYPUSHER_DB_REDIS_CLUSTER_NODES` | `database.redis.clusterNodes` | `[]` |
| `RUSTYPUSHER_DB_REDIS_INSTANCE_NAME` | `database.redis.name` | `mymaster` |

## Horizontal scaling

See [Horizontal scaling](advanced-usage/horizontal-scaling.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `RUSTYPUSHER_ADAPTER_DRIVER` | `adapter.driver` | `local` |
| `RUSTYPUSHER_ADAPTER_REDIS_PREFIX` | `adapter.redis.prefix` | |
| `RUSTYPUSHER_ADAPTER_REDIS_CLUSTER_MODE` | `adapter.redis.clusterMode` | `false` |
| `RUSTYPUSHER_ADAPTER_REDIS_REQUESTS_TIMEOUT` | `adapter.redis.requestsTimeout` | `5000` |
| `RUSTYPUSHER_ADAPTER_REDIS_SUB_OPTIONS` | `adapter.redis.redisSubOptions` | `{}` |
| `RUSTYPUSHER_ADAPTER_REDIS_PUB_OPTIONS` | `adapter.redis.redisPubOptions` | `{}` |
| `RUSTYPUSHER_ADAPTER_NATS_PREFIX` | `adapter.nats.prefix` | |
| `RUSTYPUSHER_ADAPTER_NATS_SERVERS` | `adapter.nats.servers` | `["127.0.0.1:4222"]` |
| `RUSTYPUSHER_ADAPTER_NATS_USER` | `adapter.nats.user` | |
| `RUSTYPUSHER_ADAPTER_NATS_PASSWORD` | `adapter.nats.pass` | |
| `RUSTYPUSHER_ADAPTER_NATS_TOKEN` | `adapter.nats.token` | |
| `RUSTYPUSHER_ADAPTER_NATS_TIMEOUT` | `adapter.nats.timeout` | `10000` |
| `RUSTYPUSHER_ADAPTER_NATS_REQUESTS_TIMEOUT` | `adapter.nats.requestsTimeout` | `5000` |
| `RUSTYPUSHER_ADAPTER_NATS_NODES_NUMBER` | `adapter.nats.nodesNumber` | |

## Limits

See [Events & channels limits](rate-limiting-and-limits/events-and-channels-limits.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `RUSTYPUSHER_CHANNEL_LIMITS_MAX_NAME_LENGTH` | `channelLimits.maxNameLength` | `200` |
| `RUSTYPUSHER_CHANNEL_CACHE_TTL` | `channelLimits.cacheTtl` | `3600` |
| `RUSTYPUSHER_EVENT_MAX_BATCH_SIZE` | `eventLimits.maxBatchSize` | `10` |
| `RUSTYPUSHER_EVENT_MAX_CHANNELS_AT_ONCE` | `eventLimits.maxChannelsAtOnce` | `100` |
| `RUSTYPUSHER_EVENT_MAX_NAME_LENGTH` | `eventLimits.maxNameLength` | `200` |
| `RUSTYPUSHER_EVENT_MAX_SIZE_IN_KB` | `eventLimits.maxPayloadInKb` | `100` |
| `RUSTYPUSHER_PRESENCE_MAX_MEMBER_SIZE` | `presence.maxMemberSizeInKb` | `2` |
| `RUSTYPUSHER_PRESENCE_MAX_MEMBERS` | `presence.maxMembersPerChannel` | `100` |

## Rate limiter

See [Rate limiting](rate-limiting-and-limits/rate-limiting.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `RUSTYPUSHER_RATE_LIMITER_DRIVER` | `rateLimiter.driver` | `local` |
| `RUSTYPUSHER_RATE_LIMITER_REDIS_OPTIONS` | `rateLimiter.redis.redisOptions` | `{}` |
| `RUSTYPUSHER_RATE_LIMITER_REDIS_CLUSTER_MODE` | `rateLimiter.redis.clusterMode` | `false` |

## Cache

See [Cache channels & caching](advanced-usage/caching.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `RUSTYPUSHER_CACHE_DRIVER` | `cache.driver` | `memory` |
| `RUSTYPUSHER_CACHE_REDIS_CLUSTER_MODE` | `cache.redis.clusterMode` | `false` |
| `RUSTYPUSHER_CACHE_REDIS_OPTIONS` | `cache.redis.redisOptions` | `{}` |

## Webhooks

See [Webhooks](advanced-usage/webhooks.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `RUSTYPUSHER_WEBHOOKS_BATCHING` | `webhooks.batching.enabled` | `false` |
| `RUSTYPUSHER_WEBHOOKS_BATCHING_DURATION` | `webhooks.batching.duration` | `50` |

## Queues

See [Queues](advanced-usage/queues.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `RUSTYPUSHER_QUEUE_DRIVER` | `queue.driver` | `sync` |
| `RUSTYPUSHER_QUEUE_REDIS_CONCURRENCY` | `queue.redis.concurrency` | `1` |
| `RUSTYPUSHER_QUEUE_REDIS_OPTIONS` | `queue.redis.redisOptions` | `{}` |
| `RUSTYPUSHER_QUEUE_REDIS_CLUSTER_MODE` | `queue.redis.clusterMode` | `false` |
| `RUSTYPUSHER_QUEUE_SQS_REGION` | `queue.sqs.region` | `us-east-1` |
| `RUSTYPUSHER_QUEUE_SQS_CLIENT_OPTIONS` | `queue.sqs.clientOptions` | `{}` |
| `RUSTYPUSHER_QUEUE_SQS_URL` | `queue.sqs.queueUrl` | |
| `RUSTYPUSHER_QUEUE_SQS_ENDPOINT` | `queue.sqs.endpoint` | |
| `RUSTYPUSHER_QUEUE_SQS_PROCESS_BATCH` | `queue.sqs.processBatch` | `false` |
| `RUSTYPUSHER_QUEUE_SQS_BATCH_SIZE` | `queue.sqs.batchSize` | `1` |
| `RUSTYPUSHER_QUEUE_SQS_POLLING_WAIT_TIME_MS` | `queue.sqs.pollingWaitTimeMs` | `0` |

## Metrics

See [Prometheus metrics](advanced-usage/prometheus-metrics.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `RUSTYPUSHER_METRICS_ENABLED` | `metrics.enabled` | `false` |
| `RUSTYPUSHER_METRICS_DRIVER` | `metrics.driver` | `prometheus` |
| `RUSTYPUSHER_METRICS_HOST` | `metrics.host` | `0.0.0.0` |
| `RUSTYPUSHER_METRICS_PROMETHEUS_PREFIX` | `metrics.prometheus.prefix` | `rustypusher_` |
| `RUSTYPUSHER_METRICS_SERVER_PORT` | `metrics.port` | `9601` |

## Debugger

See [Debugger](advanced-usage/debugger.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `RUSTYPUSHER_DEBUGGER_ENABLED` | `debugger.enabled` | `false` |
| `RUSTYPUSHER_DEBUGGER_PASSWORD` | `debugger.password` | |

`RUSTYPUSHER_SSL_PASS` and `RUSTYPUSHER_SSL_CA` are not supported. The server refuses to start with them
and explains what to do instead.

## Only in the configuration file

| Configuration key | Default | Description |
| --- | --- | --- |
| `cors.origin`, `cors.methods`, `cors.allowedHeaders` | | See [CORS](getting-started/configuration.md#cors) |
| `httpApi.requestLimitInMb` | `100` | See [requests](rate-limiting-and-limits/events-and-channels-limits.md#requests) |
| `database.redis.tls` | `false` | See [TLS](getting-started/redis-configuration.md#tls) |

## Other variables

`RUST_LOG` controls [logging](getting-started/configuration.md#logging). The usual `AWS_*` variables are
used for [credentials](app-management/dynamodb.md#credentials).
