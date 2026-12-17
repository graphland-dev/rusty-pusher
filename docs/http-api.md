# HTTP API

This is the [Channels HTTP API](https://pusher.com/docs/channels/library_auth_reference/rest-api/) of
Pusher. You normally use it through a [server library](getting-started/backend-configuration.md).

| Request | Description |
| --- | --- |
| `POST /apps/{app_id}/events` | [Send an event](#send-an-event) |
| `POST /apps/{app_id}/batch_events` | [Send several events](#send-several-events) |
| `GET /apps/{app_id}/channels` | [List channels](#list-channels) |
| `GET /apps/{app_id}/channels/{channel}` | [Show a channel](#show-a-channel) |
| `GET /apps/{app_id}/channels/{channel}/users` | [List users of a presence channel](#list-users-of-a-presence-channel) |
| `POST /apps/{app_id}/users/{user_id}/terminate_connections` | [Disconnect a user](advanced-usage/user-authentication.md#disconnecting-a-user) |

## Send an event

```json
{
    "name": "message",
    "channels": ["chat-room"],
    "data": "{\"text\":\"Hello!\"}",
    "socket_id": "123.456"
}
```

| Key | Description |
| --- | --- |
| `name` | The name of the event |
| `data` | The data. Clients expect a string, which usually contains JSON. |
| `channels` | The channels to send it to. With `channel` you can give a single one. |
| `socket_id` | Optional. This connection does not receive the event. |

The answer is `{"ok":true}`. It is sent when the event has been passed on, not when clients have
received it.

## Send several events

```json
{
    "batch": [
        { "name": "message", "channel": "chat-1", "data": "{\"text\":\"Hello!\"}" },
        { "name": "message", "channel": "chat-2", "data": "{\"text\":\"Hi!\"}" }
    ]
}
```

If one event is invalid, none are sent.

## List channels

Returns channels with at least one subscriber. Add `filter_by_prefix` to only get some of them, such as
`?filter_by_prefix=presence-`.

```json
{ "channels": { "chat-room": { "subscription_count": 3, "occupied": true } } }
```

## Show a channel

```json
{ "subscription_count": 3, "user_count": 2, "occupied": true }
```

`user_count` is only there for presence channels.

## List users of a presence channel

```json
{ "users": [{ "id": "42" }, { "id": "43" }] }
```

Add `with_user_info=1` to also get the `user_info` of each user. Pusher does not have this option.

## Signing requests

Each request has these query parameters:

| Parameter | Content |
| --- | --- |
| `auth_key` | The key of the app |
| `auth_timestamp` | The current time, in seconds |
| `auth_version` | `1.0` |
| `body_md5` | The MD5 of the body, in hexadecimal. Only for requests with a body. |
| `auth_signature` | The HMAC SHA-256 of the text below with the secret, in hexadecimal |

The text to sign is the method, the path and all other query parameters in alphabetical order, separated
by newlines. This shell script sends an event:

```bash
#!/usr/bin/env bash
host=http://127.0.0.1:6001 app_id=app-id key=app-key secret=app-secret

body='{"name":"message","channels":["chat-room"],"data":"{\"text\":\"Hello!\"}"}'
path="/apps/$app_id/events"
md5=$(printf '%s' "$body" | openssl md5 | awk '{print $NF}')
query="auth_key=$key&auth_timestamp=$(date +%s)&auth_version=1.0&body_md5=$md5"
signature=$(printf 'POST\n%s\n%s' "$path" "$query" | openssl sha256 -hmac "$secret" | awk '{print $NF}')

curl -X POST -H 'Content-Type: application/json' -d "$body" "$host$path?$query&auth_signature=$signature"
```

## Errors

```json
{ "error": "The secret authentication failed", "code": 401 }
```

| Status | Reason |
| --- | --- |
| `400` | The request is incomplete, or over one of the [limits](rate-limiting-and-limits/events-and-channels-limits.md) |
| `401` | The signature is wrong |
| `404` | The app or the address does not exist |
| `413` | The event or the request is too large |
| `429` | The [rate limit](rate-limiting-and-limits/rate-limiting.md) has been reached |
| `500` | The app could not be loaded; see the logs |

## WebSocket codes

Connections are closed with the codes of the
[Pusher protocol](https://pusher.com/docs/channels/library_auth_reference/pusher-websockets-protocol/):

| Code | Reason | Client reconnects |
| --- | --- | --- |
| `4001` | There is no app with this key | no |
| `4003` | The app is disabled | no |
| `4009` | Not signed in, in time or correctly, or disconnected by your backend | no |
| `4100` | Too many connections, or the app could not be loaded | after a moment |
| `4200` | The server is shutting down | right away |
| `4201` | The client was silent for two minutes | right away |
