# Queues

[Webhooks](webhooks.md) go through a queue before they are sent:

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_QUEUE_DRIVER` | `sync` | `sync`, `redis` or `sqs` |

With `sync`, a server sends its own webhooks right away. Those waiting in its memory are lost if it
crashes. The other drivers store them outside of the server, which also allows you to send them from
[other servers](#running-modes).

## Redis

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_QUEUE_REDIS_CONCURRENCY` | `1` | How much each server handles at once; see below |
| `RUSTYPUSHER_QUEUE_REDIS_OPTIONS` | `{}` | See [different servers](../getting-started/redis-configuration.md#different-servers-for-different-purposes) |
| `RUSTYPUSHER_QUEUE_REDIS_CLUSTER_MODE` | `false` | See [Redis Cluster](../getting-started/redis-configuration.md#redis-cluster) |

This uses the [shared Redis connection](../getting-started/redis-configuration.md). A concurrency of
`1` handles six webhooks at once: one for each type of event. `10` handles 60.

A webhook stays in Redis until it has been handled. If a server stops halfway, another one takes over
after about two minutes, so your backend may receive it twice.

Jobs are in a stream called `rustypusher:webhooks`, after the Redis key prefix. To see how many there are:

```bash
redis-cli XLEN rustypusher:webhooks
```

Redis 6.2 or newer is needed. Make sure it does not evict keys (`maxmemory-policy noeviction`), as that
would remove the queue.

## SQS

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_QUEUE_SQS_URL` | | The URL of the queue; required |
| `RUSTYPUSHER_QUEUE_SQS_REGION` | `us-east-1` | The region |
| `RUSTYPUSHER_QUEUE_SQS_ENDPOINT` | | Another endpoint, such as that of LocalStack |
| `RUSTYPUSHER_QUEUE_SQS_BATCH_SIZE` | `1` | Messages to receive and handle at once, up to 10 |
| `RUSTYPUSHER_QUEUE_SQS_POLLING_WAIT_TIME_MS` | `0` | How long to wait for new messages, up to 20000 |
| `RUSTYPUSHER_QUEUE_SQS_CLIENT_OPTIONS` | `{}` | `endpoint`, `region`, `accessKeyId`, `secretAccessKey` and `sessionToken`, as JSON |
| `RUSTYPUSHER_QUEUE_SQS_PROCESS_BATCH` | `false` | Without effect; messages are always handled together |

```dotenv
RUSTYPUSHER_QUEUE_DRIVER=sqs
RUSTYPUSHER_QUEUE_SQS_REGION=eu-west-1
RUSTYPUSHER_QUEUE_SQS_URL=https://sqs.eu-west-1.amazonaws.com/123456789012/webhooks.fifo
RUSTYPUSHER_QUEUE_SQS_BATCH_SIZE=10
RUSTYPUSHER_QUEUE_SQS_POLLING_WAIT_TIME_MS=20000
```

AWS charges for every request, including those that find nothing. A long waiting time keeps their number
low without delaying webhooks.

Both FIFO and standard queues work. For FIFO queues, the URL ends in `.fifo`.
[Credentials](../app-management/dynamodb.md#credentials) are found automatically. They need permission
for `sqs:SendMessage`, `sqs:ReceiveMessage` and `sqs:DeleteMessage`. Set the visibility timeout of the
queue to a minute or more, or slow webhooks are sent twice.

## Running modes

| `RUSTYPUSHER_MODE` | Clients and REST API | Sends webhooks |
| --- | --- | --- |
| `full` | yes | yes |
| `server` | yes | no |
| `worker` | no | yes |

By default a server does everything. With Redis or SQS as the queue, you can separate the two. Slow
webhooks then do not take resources from your clients, and you can scale both as needed:

```bash
RUSTYPUSHER_MODE=server RUSTYPUSHER_QUEUE_DRIVER=redis rustypusher start
```

```bash
RUSTYPUSHER_MODE=worker RUSTYPUSHER_QUEUE_DRIVER=redis rustypusher start
```

Give both the same apps, as workers need them to find out where to send webhooks. A worker still
answers [health checks](graceful-shutdowns.md#health-checks) on `/` and `/ready`. On the same machine it
needs its own `RUSTYPUSHER_PORT` and `RUSTYPUSHER_METRICS_SERVER_PORT`.

With the `sync` queue, a `server` sends no webhooks at all.
