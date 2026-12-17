# App management

An app is what you would create in the dashboard at Pusher: an id, a key and a secret, with some
settings. Clients connect with the key, and your backend signs its requests with the secret. Apps are
isolated from each other, so one server can serve many projects or customers.

## Drivers

The driver decides where apps are stored:

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_APP_MANAGER_DRIVER` | `array` | `array`, `mysql`, `postgres` or `dynamodb` |

- [Array](array-driver.md): in the configuration. Good for a few apps that rarely change.
- [MySQL and Postgres](sql-drivers.md): in a table, so you can change apps while the server runs.
- [DynamoDB](dynamodb.md): the same, in DynamoDB.

## Settings of an app

| Setting | SQL column | Default | Description |
| --- | --- | --- | --- |
| `id` | `id` | required | Identifies the app in API requests |
| `key` | `key` | required | Public; used by clients to connect |
| `secret` | `secret` | required | Signs requests. Keep it on your backend. |
| `enabled` | `enabled` | `true` | Whether clients can connect |
| `maxConnections` | `max_connections` | `-1` | Concurrent connections, on all servers together |
| `enableClientMessages` | `enable_client_messages` | `false` | Allow [client events](../getting-started/client-configuration.md#client-events) |
| `enableUserAuthentication` | `enable_user_authentication` | `false` | Require [user authentication](../advanced-usage/user-authentication.md) |
| `maxBackendEventsPerSecond` | `max_backend_events_per_sec` | `-1` | See [rate limiting](../rate-limiting-and-limits/rate-limiting.md) |
| `maxClientEventsPerSecond` | `max_client_events_per_sec` | `-1` | See [rate limiting](../rate-limiting-and-limits/rate-limiting.md) |
| `maxReadRequestsPerSecond` | `max_read_req_per_sec` | `-1` | See [rate limiting](../rate-limiting-and-limits/rate-limiting.md) |
| `webhooks` | `webhooks` | `[]` | See [webhooks](../advanced-usage/webhooks.md) |

`-1` means unlimited. These can be set to replace the [limits of the server](../rate-limiting-and-limits/events-and-channels-limits.md)
for one app:

| Setting | SQL column |
| --- | --- |
| `maxPresenceMembersPerChannel` | `max_presence_members_per_channel` |
| `maxPresenceMemberSizeInKb` | `max_presence_member_size_in_kb` |
| `maxChannelNameLength` | `max_channel_name_length` |
| `maxEventChannelsAtOnce` | `max_event_channels_at_once` |
| `maxEventNameLength` | `max_event_name_length` |
| `maxEventPayloadInKb` | `max_event_payload_in_kb` |
| `maxEventBatchSize` | `max_event_batch_size` |

Disabling an app only stops new connections. Existing clients stay connected, and the REST API keeps
working.

## Caching

Without caching, the app is loaded from the database for every new connection and API request. Turn it
on when that is too much:

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_APP_MANAGER_CACHE_ENABLED` | `false` | Remember apps |
| `RUSTYPUSHER_APP_MANAGER_CACHE_TTL` | `-1` | For how many seconds. `-1` is until the server stops. |

A change to an app is only noticed when its time is up, so always set a TTL if you edit apps. Apps that
do not exist are not remembered.

Each server keeps its own cache in memory, unless you choose the [Redis cache](../advanced-usage/caching.md).
The array driver does not need caching and ignores these settings.

Connected clients keep the settings their app had when they connected.
