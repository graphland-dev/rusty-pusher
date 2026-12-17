# Known limitations

## WebSockets

- `ws` and `wss` are the only transports. There is no fallback such as XHR polling or SockJS, so
  always set `enabledTransports` in [your client](getting-started/client-configuration.md).
- Client statistics are not collected.
- Messages to a client that stops reading are dropped once more than 1 MB is waiting for it.

## REST API

- `GET /channels` and `GET /channels/{name}` ignore the `info` parameter. They always return the
  subscription count, and the user count for a single presence channel.
- `POST /events` returns no channel information.
- The age of a request is not checked. A signed request stays valid, so use HTTPS for API calls that
  cross an untrusted network.

## Configuration

- Servers cannot find each other on a private network by themselves. Use
  [Redis or NATS](advanced-usage/horizontal-scaling.md) to connect several servers.
- Private keys protected by a passphrase are not supported. See
  [SSL configuration](getting-started/ssl-configuration.md).
- CORS settings can only be changed in the [configuration file](getting-started/configuration.md).

## Not tested yet

These are implemented, but have not been tried on a real deployment. Test them before you depend on
them, and please report what you find:

- Redis Cluster and Redis Sentinel
- The Docker image, and running on Linux in general. Development and testing happened on macOS.

## Differences from Pusher

- Client events are accepted on public channels too, when an app has them enabled. Pusher limits
  them to private and presence channels.
- `private-`, `presence-` and `cache-` have an effect anywhere in a channel's name, not only at its
  start. A channel called `my-private-room` therefore needs authentication.
