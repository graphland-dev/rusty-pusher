# Events & channels limits

These limits apply to all apps. An app can replace most of them with
[its own](../app-management/introduction.md#settings-of-an-app).

> [!NOTE]
> Unlike with rate limits, `-1` does not mean unlimited here. It would refuse everything.

## Events

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_EVENT_MAX_CHANNELS_AT_ONCE` | `100` | Channels an event can be sent to at once |
| `RUSTYPUSHER_EVENT_MAX_NAME_LENGTH` | `200` | Characters in the name of an event |
| `RUSTYPUSHER_EVENT_MAX_SIZE_IN_KB` | `100` | Size of the data of an event |
| `RUSTYPUSHER_EVENT_MAX_BATCH_SIZE` | `10` | Events in a batch |

API requests over the limit fail with status `400`, or `413` if the data is too large. The limits for
name and size apply to client events as well, where exceeding them results in a `pusher:error` with code
`4301`.

Pusher itself allows 10 KB per event. Large events are sent to every subscriber, so it is often better
to send an id and let clients load the rest.

## Channels

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_CHANNEL_LIMITS_MAX_NAME_LENGTH` | `200` | Characters in the name of a channel |
| `RUSTYPUSHER_CHANNEL_CACHE_TTL` | `3600` | Seconds that [cache channels](../advanced-usage/caching.md) remember their last event |

## Presence channels

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_PRESENCE_MAX_MEMBERS` | `100` | Users in a presence channel |
| `RUSTYPUSHER_PRESENCE_MAX_MEMBER_SIZE` | `2` | Size of the information about a user, in KB |

Users are counted, not connections: someone with three tabs open is one member, and can open another
one when the channel is full.

When a subscription is refused, the client receives `pusher:subscription_error` with type
`LimitReached`.

## Requests

The body of an API request can be 100 MB. This can only be changed in the
[configuration file](../getting-started/configuration.md#configuration-file):

```json
{ "httpApi.requestLimitInMb": 10 }
```
