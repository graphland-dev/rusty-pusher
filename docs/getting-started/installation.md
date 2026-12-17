# Installation

## From source

You need [Rust](https://rustup.rs) 1.94 or newer, a C compiler and CMake.

```bash
git clone https://github.com/graphland-dev/rusty-pusher.git
cd rusty-pusher
cargo build --release
```

This creates a single binary, `target/release/rustypusher`, which you can copy to any machine with the
same operating system and processor type. To install it for your user instead:

```bash
cargo install --path . --locked
```

Leave out DynamoDB, SQS and Lambda for a smaller and faster build:

```bash
cargo build --release --no-default-features
```

## Docker

The image is [`graphland/rustypusher`](https://hub.docker.com/r/graphland/rustypusher), for `amd64` and
`arm64`:

```bash
docker run -p 6001:6001 graphland/rustypusher
```

| Tag | Contents |
| --- | --- |
| `0.1.0` | Exactly this version. The best choice for production. |
| `0.1` | The newest `0.1` version, with its fixes |
| `latest` | The newest release. Pre-releases are only available under their full version. |

Pass settings as environment variables:

```bash
docker run -p 6001:6001 \
    -e RUSTYPUSHER_DEFAULT_APP_ID=my-app \
    -e RUSTYPUSHER_DEFAULT_APP_KEY=my-key \
    -e RUSTYPUSHER_DEFAULT_APP_SECRET=my-secret \
    graphland/rustypusher
```

Or with Docker Compose, for example next to a Laravel application:

```yaml
services:
  rustypusher:
    image: graphland/rustypusher:0.1
    restart: unless-stopped
    ports: ["6001:6001"]
    environment:
      RUSTYPUSHER_DEFAULT_APP_ID: "${PUSHER_APP_ID}"
      RUSTYPUSHER_DEFAULT_APP_KEY: "${PUSHER_APP_KEY}"
      RUSTYPUSHER_DEFAULT_APP_SECRET: "${PUSHER_APP_SECRET}"
```

Other containers reach it at `rustypusher:6001`. Browsers use the published port on your host.

To build the image yourself, run `docker build -t rustypusher .` in the repository.

## Running the server

```bash
rustypusher start
rustypusher start --config /etc/rustypusher.json
```

| Port | Purpose |
| --- | --- |
| 6001 | WebSockets and the REST API |
| 9601 | Health checks, memory usage and [metrics](../advanced-usage/prometheus-metrics.md) |

> [!WARNING]
> Do not expose port 9601 to the internet. Nothing on it asks for a password.

### As a system service

A systemd unit, for example in `/etc/systemd/system/rustypusher.service`:

```ini
[Unit]
Description=rustypusher
After=network-online.target
Wants=network-online.target

[Service]
ExecStart=/usr/local/bin/rustypusher start
EnvironmentFile=/etc/rustypusher.env
Restart=always
DynamicUser=yes
LimitNOFILE=1048576
TimeoutStopSec=30

[Install]
WantedBy=multi-user.target
```

Put the [environment variables](../environment-variables.md) in `/etc/rustypusher.env`. The file contains
secrets, so only let root read it. systemd passes its contents on to the server, which itself runs as a
user without special rights.

### Many connections

Each connection is an open file. rustypusher raises its own limit as far as the system allows, so that
limit is what matters: `LimitNOFILE` for systemd, `--ulimit nofile=1048576:1048576` for Docker.

## What to do next

- [Configure the server](configuration.md)
- [Create your own app](../app-management/array-driver.md)
- [Configure your clients](client-configuration.md)
