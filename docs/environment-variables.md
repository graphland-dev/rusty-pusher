# Environment variables

Every setting, with its key in the [configuration file](getting-started/configuration.md#configuration-file)
and its default. Follow the links for explanations.

## General

See [Configuring the server](getting-started/configuration.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `SOCKCAST_DEBUG` | `debug` | `false` |
| `SOCKCAST_HOST` | `host` | `0.0.0.0` |
| `SOCKCAST_HTTP_ACCEPT_TRAFFIC_MEMORY_THRESHOLD` | `httpApi.acceptTraffic.memoryThreshold` | `85` |
| `SOCKCAST_MODE` | `mode` | `full` |
| `SOCKCAST_PORT` | `port` | `6001` |
| `SOCKCAST_PATH_PREFIX` | `pathPrefix` | |
| `SOCKCAST_SHUTDOWN_GRACE_PERIOD` | `shutdownGracePeriod` | `3000` |
| `SOCKCAST_USER_AUTHENTICATION_TIMEOUT` | `userAuthenticationTimeout` | `30000` |

## SSL

See [SSL configuration](getting-started/ssl-configuration.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `SOCKCAST_SSL_CERT` | `ssl.certPath` | |
| `SOCKCAST_SSL_KEY` | `ssl.keyPath` | |
| `SOCKCAST_SSL_PASS` | `ssl.passphrase` | |
| `SOCKCAST_SSL_CA` | `ssl.caPath` | |

## Default app

See [Array driver](app-management/array-driver.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `SOCKCAST_DEFAULT_APP_ID` | `appManager.array.apps.0.id` | `app-id` |
| `SOCKCAST_DEFAULT_APP_KEY` | `appManager.array.apps.0.key` | `app-key` |
| `SOCKCAST_DEFAULT_APP_SECRET` | `appManager.array.apps.0.secret` | `app-secret` |
| `SOCKCAST_DEFAULT_APP_MAX_CONNS` | `appManager.array.apps.0.maxConnections` | `-1` |
| `SOCKCAST_DEFAULT_APP_ENABLE_CLIENT_MESSAGES` | `appManager.array.apps.0.enableClientMessages` | `false` |
| `SOCKCAST_DEFAULT_APP_ENABLED` | `appManager.array.apps.0.enabled` | `true` |
| `SOCKCAST_DEFAULT_APP_MAX_BACKEND_EVENTS_PER_SEC` | `appManager.array.apps.0.maxBackendEventsPerSecond` | `-1` |
| `SOCKCAST_DEFAULT_APP_MAX_CLIENT_EVENTS_PER_SEC` | `appManager.array.apps.0.maxClientEventsPerSecond` | `-1` |
| `SOCKCAST_DEFAULT_APP_MAX_READ_REQ_PER_SEC` | `appManager.array.apps.0.maxReadRequestsPerSecond` | `-1` |
| `SOCKCAST_DEFAULT_APP_USER_AUTHENTICATION` | `appManager.array.apps.0.enableUserAuthentication` | `false` |
| `SOCKCAST_DEFAULT_APP_WEBHOOKS` | `appManager.array.apps.0.webhooks` | `[]` |

## App management

See [App management](app-management/introduction.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `SOCKCAST_APP_MANAGER_DRIVER` | `appManager.driver` | `array` |
| `SOCKCAST_APP_MANAGER_CACHE_ENABLED` | `appManager.cache.enabled` | `false` |
| `SOCKCAST_APP_MANAGER_CACHE_TTL` | `appManager.cache.ttl` | `-1` |
| `SOCKCAST_APP_MANAGER_DYNAMODB_TABLE` | `appManager.dynamodb.table` | `apps` |
| `SOCKCAST_APP_MANAGER_DYNAMODB_REGION` | `appManager.dynamodb.region` | `us-east-1` |
| `SOCKCAST_APP_MANAGER_DYNAMODB_ENDPOINT` | `appManager.dynamodb.endpoint` | |
| `SOCKCAST_APP_MANAGER_MYSQL_TABLE` | `appManager.mysql.table` | `apps` |
| `SOCKCAST_APP_MANAGER_POSTGRES_TABLE` | `appManager.postgres.table` | `apps` |

## Databases

See [SQL drivers](app-management/sql-drivers.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `SOCKCAST_DB_POOLING_ENABLED` | `databasePooling.enabled` | `false` |
| `SOCKCAST_DB_POOLING_MIN` | `databasePooling.min` | `0` |
| `SOCKCAST_DB_POOLING_MAX` | `databasePooling.max` | `7` |
| `SOCKCAST_DB_MYSQL_HOST` | `database.mysql.host` | `127.0.0.1` |
| `SOCKCAST_DB_MYSQL_PORT` | `database.mysql.port` | `3306` |
| `SOCKCAST_DB_MYSQL_USERNAME` | `database.mysql.user` | `root` |
| `SOCKCAST_DB_MYSQL_PASSWORD` | `database.mysql.password` | `password` |
| `SOCKCAST_DB_MYSQL_DATABASE` | `database.mysql.database` | `main` |
| `SOCKCAST_DB_POSTGRES_HOST` | `database.postgres.host` | `127.0.0.1` |
| `SOCKCAST_DB_POSTGRES_PORT` | `database.postgres.port` | `5432` |
| `SOCKCAST_DB_POSTGRES_USERNAME` | `database.postgres.user` | `postgres` |
| `SOCKCAST_DB_POSTGRES_PASSWORD` | `database.postgres.password` | `password` |
| `SOCKCAST_DB_POSTGRES_DATABASE` | `database.postgres.database` | `main` |

## Redis

See [Redis configuration](getting-started/redis-configuration.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `SOCKCAST_DB_REDIS_HOST` | `database.redis.host` | `127.0.0.1` |
| `SOCKCAST_DB_REDIS_PORT` | `database.redis.port` | `6379` |
| `SOCKCAST_DB_REDIS_DB` | `database.redis.db` | `0` |
| `SOCKCAST_DB_REDIS_USERNAME` | `database.redis.username` | |
| `SOCKCAST_DB_REDIS_PASSWORD` | `database.redis.password` | |
| `SOCKCAST_DB_REDIS_KEY_PREFIX` | `database.redis.keyPrefix` | |
| `SOCKCAST_DB_REDIS_SENTINELS` | `database.redis.sentinels` | |
| `SOCKCAST_DB_REDIS_SENTINEL_PASSWORD` | `database.redis.sentinelPassword` | |
| `SOCKCAST_DB_REDIS_CLUSTER_NODES` | `database.redis.clusterNodes` | `[]` |
| `SOCKCAST_DB_REDIS_INSTANCE_NAME` | `database.redis.name` | `mymaster` |

## Horizontal scaling

See [Horizontal scaling](advanced-usage/horizontal-scaling.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `SOCKCAST_ADAPTER_DRIVER` | `adapter.driver` | `local` |
| `SOCKCAST_ADAPTER_REDIS_PREFIX` | `adapter.redis.prefix` | |
| `SOCKCAST_ADAPTER_REDIS_CLUSTER_MODE` | `adapter.redis.clusterMode` | `false` |
| `SOCKCAST_ADAPTER_REDIS_REQUESTS_TIMEOUT` | `adapter.redis.requestsTimeout` | `5000` |
| `SOCKCAST_ADAPTER_REDIS_SUB_OPTIONS` | `adapter.redis.redisSubOptions` | `{}` |
| `SOCKCAST_ADAPTER_REDIS_PUB_OPTIONS` | `adapter.redis.redisPubOptions` | `{}` |
| `SOCKCAST_ADAPTER_NATS_PREFIX` | `adapter.nats.prefix` | |
| `SOCKCAST_ADAPTER_NATS_SERVERS` | `adapter.nats.servers` | `["127.0.0.1:4222"]` |
| `SOCKCAST_ADAPTER_NATS_USER` | `adapter.nats.user` | |
| `SOCKCAST_ADAPTER_NATS_PASSWORD` | `adapter.nats.pass` | |
| `SOCKCAST_ADAPTER_NATS_TOKEN` | `adapter.nats.token` | |
| `SOCKCAST_ADAPTER_NATS_TIMEOUT` | `adapter.nats.timeout` | `10000` |
| `SOCKCAST_ADAPTER_NATS_REQUESTS_TIMEOUT` | `adapter.nats.requestsTimeout` | `5000` |
| `SOCKCAST_ADAPTER_NATS_NODES_NUMBER` | `adapter.nats.nodesNumber` | |

## Limits

See [Events & channels limits](rate-limiting-and-limits/events-and-channels-limits.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `SOCKCAST_CHANNEL_LIMITS_MAX_NAME_LENGTH` | `channelLimits.maxNameLength` | `200` |
| `SOCKCAST_CHANNEL_CACHE_TTL` | `channelLimits.cacheTtl` | `3600` |
| `SOCKCAST_EVENT_MAX_BATCH_SIZE` | `eventLimits.maxBatchSize` | `10` |
| `SOCKCAST_EVENT_MAX_CHANNELS_AT_ONCE` | `eventLimits.maxChannelsAtOnce` | `100` |
| `SOCKCAST_EVENT_MAX_NAME_LENGTH` | `eventLimits.maxNameLength` | `200` |
| `SOCKCAST_EVENT_MAX_SIZE_IN_KB` | `eventLimits.maxPayloadInKb` | `100` |
| `SOCKCAST_PRESENCE_MAX_MEMBER_SIZE` | `presence.maxMemberSizeInKb` | `2` |
| `SOCKCAST_PRESENCE_MAX_MEMBERS` | `presence.maxMembersPerChannel` | `100` |

## Rate limiter

See [Rate limiting](rate-limiting-and-limits/rate-limiting.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `SOCKCAST_RATE_LIMITER_DRIVER` | `rateLimiter.driver` | `local` |
| `SOCKCAST_RATE_LIMITER_REDIS_OPTIONS` | `rateLimiter.redis.redisOptions` | `{}` |
| `SOCKCAST_RATE_LIMITER_REDIS_CLUSTER_MODE` | `rateLimiter.redis.clusterMode` | `false` |

## Cache

See [Cache channels & caching](advanced-usage/caching.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `SOCKCAST_CACHE_DRIVER` | `cache.driver` | `memory` |
| `SOCKCAST_CACHE_REDIS_CLUSTER_MODE` | `cache.redis.clusterMode` | `false` |
| `SOCKCAST_CACHE_REDIS_OPTIONS` | `cache.redis.redisOptions` | `{}` |

## Webhooks

See [Webhooks](advanced-usage/webhooks.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `SOCKCAST_WEBHOOKS_BATCHING` | `webhooks.batching.enabled` | `false` |
| `SOCKCAST_WEBHOOKS_BATCHING_DURATION` | `webhooks.batching.duration` | `50` |

## Queues

See [Queues](advanced-usage/queues.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `SOCKCAST_QUEUE_DRIVER` | `queue.driver` | `sync` |
| `SOCKCAST_QUEUE_REDIS_CONCURRENCY` | `queue.redis.concurrency` | `1` |
| `SOCKCAST_QUEUE_REDIS_OPTIONS` | `queue.redis.redisOptions` | `{}` |
| `SOCKCAST_QUEUE_REDIS_CLUSTER_MODE` | `queue.redis.clusterMode` | `false` |
| `SOCKCAST_QUEUE_SQS_REGION` | `queue.sqs.region` | `us-east-1` |
| `SOCKCAST_QUEUE_SQS_CLIENT_OPTIONS` | `queue.sqs.clientOptions` | `{}` |
| `SOCKCAST_QUEUE_SQS_URL` | `queue.sqs.queueUrl` | |
| `SOCKCAST_QUEUE_SQS_ENDPOINT` | `queue.sqs.endpoint` | |
| `SOCKCAST_QUEUE_SQS_PROCESS_BATCH` | `queue.sqs.processBatch` | `false` |
| `SOCKCAST_QUEUE_SQS_BATCH_SIZE` | `queue.sqs.batchSize` | `1` |
| `SOCKCAST_QUEUE_SQS_POLLING_WAIT_TIME_MS` | `queue.sqs.pollingWaitTimeMs` | `0` |

## Metrics

See [Prometheus metrics](advanced-usage/prometheus-metrics.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `SOCKCAST_METRICS_ENABLED` | `metrics.enabled` | `false` |
| `SOCKCAST_METRICS_DRIVER` | `metrics.driver` | `prometheus` |
| `SOCKCAST_METRICS_HOST` | `metrics.host` | `0.0.0.0` |
| `SOCKCAST_METRICS_PROMETHEUS_PREFIX` | `metrics.prometheus.prefix` | `sockcast_` |
| `SOCKCAST_METRICS_SERVER_PORT` | `metrics.port` | `9601` |

## Debugger

See [Debugger](advanced-usage/debugger.md).

| Variable | Configuration key | Default |
| --- | --- | --- |
| `SOCKCAST_DEBUGGER_ENABLED` | `debugger.enabled` | `false` |
| `SOCKCAST_DEBUGGER_PASSWORD` | `debugger.password` | |

`SOCKCAST_SSL_PASS` and `SOCKCAST_SSL_CA` are not supported. The server refuses to start with them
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
