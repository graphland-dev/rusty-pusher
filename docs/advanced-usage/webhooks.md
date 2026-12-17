# Webhooks

rustypusher can tell your backend what happens in channels. Webhooks are part of an
[app](../app-management/introduction.md):

```json
[
    {
        "url": "https://example.com/webhooks",
        "event_types": ["channel_occupied", "channel_vacated"]
    }
]
```

For the default app, set this with `RUSTYPUSHER_DEFAULT_APP_WEBHOOKS`:

```bash
RUSTYPUSHER_DEFAULT_APP_WEBHOOKS='[{"url": "https://example.com/webhooks", "event_types": ["channel_occupied"]}]'
```

## Events

| Event | Sent when |
| --- | --- |
| `channel_occupied` | the first client subscribes to a channel |
| `channel_vacated` | the last one leaves |
| `member_added` | a user joins a presence channel |
| `member_removed` | a user leaves a presence channel |
| `client_event` | a client sends an event |
| `cache_miss` | a client joins a [cache channel](caching.md) that has no event |

With several servers these are about all of them together. A user with several connections joins and
leaves only once.

## Requests

Webhooks are sent as a `POST` request with JSON:

```json
{
    "time_ms": 1766000000000,
    "events": [
        { "name": "member_added", "channel": "presence-chat", "user_id": "42" }
    ]
}
```

A `client_event` contains more:

```json
{
    "name": "client_event",
    "channel": "presence-chat",
    "event": "client-typing",
    "data": { "typing": true },
    "socket_id": "123.456",
    "user_id": "42"
}
```

`user_id` is only there for presence channels.

### Verify them

Anyone can send a request to your URL, so check the signature before you trust one:

| Header | Content |
| --- | --- |
| `X-Pusher-Key` | The key of the app |
| `X-Pusher-Signature` | The HMAC SHA-256 of the body with the secret of the app, in hexadecimal |

```js
import { createHmac, timingSafeEqual } from 'node:crypto';

app.post('/webhooks', express.raw({ type: 'application/json' }), (req, res) => {
    const expected = createHmac('sha256', process.env.PUSHER_APP_SECRET).update(req.body).digest();
    const received = Buffer.from(req.get('X-Pusher-Signature') ?? '', 'hex');
    if (received.length !== expected.length || !timingSafeEqual(received, expected)) {
        return res.sendStatus(401);
    }
    for (const event of JSON.parse(req.body).events) {
        console.log(event.name, event.channel);
    }
    res.sendStatus(200);
});
```

Use the body exactly as it was received, not after parsing it. The `webhook()` function of the Pusher
server libraries does the same.

## Delivery

Answer within 30 seconds. A webhook is tried up to three more times if no connection could be made. It
is not sent again when your backend answers with an error or not in time, so do not rely on receiving
every event.

Webhooks can arrive in a different order than they happened. When it matters, compare `time_ms` or ask
the [HTTP API](../http-api.md) for the current state.

Up to 50 webhooks are sent at once for each app, and the others wait. They are kept in memory, unless
you use a [queue](queues.md).

## Filters

Receive events of some channels only:

```json
[
    {
        "url": "https://example.com/webhooks",
        "event_types": ["channel_occupied"],
        "filter": {
            "channel_name_starts_with": "beta-",
            "channel_name_ends_with": "-app"
        }
    }
]
```

If you use both, both have to match: `beta-chat-app` does, `beta-chat` does not.

## Headers

Add your own to each request:

```json
[
    {
        "url": "https://example.com/webhooks",
        "event_types": ["channel_occupied"],
        "headers": { "X-Environment": "production" }
    }
]
```

## Batching

Busy channels cause a lot of webhooks. With batching, events are collected for a moment and sent in one
request:

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_WEBHOOKS_BATCHING` | `false` | Send events together |
| `RUSTYPUSHER_WEBHOOKS_BATCHING_DURATION` | `50` | Milliseconds to collect events for |

Events that are still being collected are lost if the server crashes.

## AWS Lambda

Call a Lambda function instead of a URL:

```json
[
    {
        "lambda_function": "my-function",
        "event_types": ["client_event"],
        "lambda": {
            "region": "eu-west-1",
            "async": true
        }
    }
]
```

| Key | Default | Description |
| --- | --- | --- |
| `lambda_function` | | The name or ARN of the function |
| `lambda.region` | `us-east-1` | The region |
| `lambda.async` | `false` | Do not wait for the function to finish |
| `lambda.client_options` | `{}` | `endpoint`, `region`, `accessKeyId`, `secretAccessKey` and `sessionToken` |

Without credentials in `client_options`, they are [found automatically](../app-management/dynamodb.md#credentials).
They need permission for `lambda:InvokeFunction`.

The function receives the body as `payload` and the headers, including the signature:

```js
export const handler = async ({ payload, headers }) => {
    for (const event of payload.events) {
        console.log(event.name, event.channel);
    }
};
```
