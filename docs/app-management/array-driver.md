# Array driver

With the default `array` driver, apps are part of the configuration.

## One app

Environment variables describe a single app:

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_DEFAULT_APP_ID` | `app-id` | The id |
| `RUSTYPUSHER_DEFAULT_APP_KEY` | `app-key` | The key |
| `RUSTYPUSHER_DEFAULT_APP_SECRET` | `app-secret` | The secret |
| `RUSTYPUSHER_DEFAULT_APP_ENABLED` | `true` | Whether clients can connect |
| `RUSTYPUSHER_DEFAULT_APP_MAX_CONNS` | `-1` | Concurrent connections |
| `RUSTYPUSHER_DEFAULT_APP_ENABLE_CLIENT_MESSAGES` | `false` | Allow client events |
| `RUSTYPUSHER_DEFAULT_APP_USER_AUTHENTICATION` | `false` | Require [user authentication](../advanced-usage/user-authentication.md) |
| `RUSTYPUSHER_DEFAULT_APP_MAX_BACKEND_EVENTS_PER_SEC` | `-1` | See [rate limiting](../rate-limiting-and-limits/rate-limiting.md) |
| `RUSTYPUSHER_DEFAULT_APP_MAX_CLIENT_EVENTS_PER_SEC` | `-1` | See [rate limiting](../rate-limiting-and-limits/rate-limiting.md) |
| `RUSTYPUSHER_DEFAULT_APP_MAX_READ_REQ_PER_SEC` | `-1` | See [rate limiting](../rate-limiting-and-limits/rate-limiting.md) |
| `RUSTYPUSHER_DEFAULT_APP_WEBHOOKS` | `[]` | [Webhooks](../advanced-usage/webhooks.md), as JSON |

```dotenv
RUSTYPUSHER_DEFAULT_APP_ID=my-app
RUSTYPUSHER_DEFAULT_APP_KEY=my-key
RUSTYPUSHER_DEFAULT_APP_SECRET=my-secret
```

A good secret is long and random. You can create one with:

```bash
openssl rand -hex 32
```

## Several apps

List them in the [configuration file](../getting-started/configuration.md#configuration-file):

```json
{
    "appManager.array.apps": [
        {
            "id": "shop",
            "key": "shop-key",
            "secret": "shop-secret",
            "enableClientMessages": true
        },
        {
            "id": "blog",
            "key": "blog-key",
            "secret": "blog-secret",
            "maxConnections": 500
        }
    ]
}
```

All settings are listed in [the introduction](introduction.md#settings-of-an-app). Restart the server
after changing them.

> [!NOTE]
> `RUSTYPUSHER_DEFAULT_APP_*` variables change the first app in the file, so do not combine the two by
> accident.
