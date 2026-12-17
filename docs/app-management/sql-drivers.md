# SQL drivers

Apps can be stored in a MySQL or Postgres table. Create, change or remove them with ordinary queries,
for example from your own application. The server only reads the table.

## MySQL

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_APP_MANAGER_MYSQL_TABLE` | `apps` | The table |
| `RUSTYPUSHER_DB_MYSQL_HOST` | `127.0.0.1` | The host |
| `RUSTYPUSHER_DB_MYSQL_PORT` | `3306` | The port |
| `RUSTYPUSHER_DB_MYSQL_USERNAME` | `root` | The username |
| `RUSTYPUSHER_DB_MYSQL_PASSWORD` | `password` | The password |
| `RUSTYPUSHER_DB_MYSQL_DATABASE` | `main` | The database |

```dotenv
RUSTYPUSHER_APP_MANAGER_DRIVER=mysql
RUSTYPUSHER_DB_MYSQL_HOST=10.0.0.5
RUSTYPUSHER_DB_MYSQL_USERNAME=rustypusher
RUSTYPUSHER_DB_MYSQL_PASSWORD=secret
RUSTYPUSHER_DB_MYSQL_DATABASE=rustypusher
```

Create the table:

```sql
CREATE TABLE `apps` (
    `id` varchar(255) NOT NULL PRIMARY KEY,
    `key` varchar(255) NOT NULL UNIQUE,
    `secret` varchar(255) NOT NULL,
    `enabled` boolean NOT NULL DEFAULT true,
    `max_connections` int NOT NULL DEFAULT -1,
    `enable_client_messages` boolean NOT NULL DEFAULT false,
    `enable_user_authentication` boolean NOT NULL DEFAULT false,
    `max_backend_events_per_sec` int NOT NULL DEFAULT -1,
    `max_client_events_per_sec` int NOT NULL DEFAULT -1,
    `max_read_req_per_sec` int NOT NULL DEFAULT -1,
    `webhooks` json,
    `max_presence_members_per_channel` int,
    `max_presence_member_size_in_kb` int,
    `max_channel_name_length` int,
    `max_event_channels_at_once` int,
    `max_event_name_length` int,
    `max_event_payload_in_kb` int,
    `max_event_batch_size` int
);
```

## Postgres

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_APP_MANAGER_POSTGRES_TABLE` | `apps` | The table; may include a schema, such as `realtime.apps` |
| `RUSTYPUSHER_DB_POSTGRES_HOST` | `127.0.0.1` | The host |
| `RUSTYPUSHER_DB_POSTGRES_PORT` | `5432` | The port |
| `RUSTYPUSHER_DB_POSTGRES_USERNAME` | `postgres` | The username |
| `RUSTYPUSHER_DB_POSTGRES_PASSWORD` | `password` | The password |
| `RUSTYPUSHER_DB_POSTGRES_DATABASE` | `main` | The database |

```dotenv
RUSTYPUSHER_APP_MANAGER_DRIVER=postgres
RUSTYPUSHER_DB_POSTGRES_HOST=10.0.0.5
RUSTYPUSHER_DB_POSTGRES_USERNAME=rustypusher
RUSTYPUSHER_DB_POSTGRES_PASSWORD=secret
RUSTYPUSHER_DB_POSTGRES_DATABASE=rustypusher
```

Create the table:

```sql
CREATE TABLE apps (
    id varchar(255) NOT NULL PRIMARY KEY,
    key varchar(255) NOT NULL UNIQUE,
    secret varchar(255) NOT NULL,
    enabled boolean NOT NULL DEFAULT true,
    max_connections integer NOT NULL DEFAULT -1,
    enable_client_messages boolean NOT NULL DEFAULT false,
    enable_user_authentication boolean NOT NULL DEFAULT false,
    max_backend_events_per_sec integer NOT NULL DEFAULT -1,
    max_client_events_per_sec integer NOT NULL DEFAULT -1,
    max_read_req_per_sec integer NOT NULL DEFAULT -1,
    webhooks json,
    max_presence_members_per_channel integer,
    max_presence_member_size_in_kb integer,
    max_channel_name_length integer,
    max_event_channels_at_once integer,
    max_event_name_length integer,
    max_event_payload_in_kb integer,
    max_event_batch_size integer
);
```

## Adding an app

With the defaults above, only the credentials are needed. In MySQL, `key` has to be quoted:

```sql
INSERT INTO `apps` (`id`, `key`, `secret`) VALUES ('shop', 'shop-key', 'shop-secret');
```

In Postgres it does not:

```sql
INSERT INTO apps (id, key, secret) VALUES ('shop', 'shop-key', 'shop-secret');
```

[Webhooks](../advanced-usage/webhooks.md) are stored as a JSON array:

```sql
UPDATE apps
SET webhooks = '[{"url": "https://example.com/webhooks", "event_types": ["channel_occupied"]}]'
WHERE id = 'shop';
```

The table can have extra columns of your own, and you can leave out those of optional settings. Integers
work in place of booleans. `NULL` means the default.

## Connections

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_DB_POOLING_ENABLED` | `false` | Use the limits below |
| `RUSTYPUSHER_DB_POOLING_MIN` | `0` | Connections to keep open |
| `RUSTYPUSHER_DB_POOLING_MAX` | `7` | Connections to open at most |

Connections are always shared by a pool. Unless you enable these settings, it has up to 10 of them.

If the database cannot be reached, new clients are told to try again later and API requests fail with
status `500`. Connected clients are not affected. [Caching](introduction.md#caching) reduces how often
the database is needed.
