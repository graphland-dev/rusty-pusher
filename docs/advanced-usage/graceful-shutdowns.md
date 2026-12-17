# Graceful shutdowns & health checks

## Stopping the server

When it receives `SIGTERM`, `SIGINT` (Ctrl+C) or `SIGHUP`, the server:

1. reports that it is no longer ready,
2. closes all connections with code `4200`, which tells clients to reconnect right away,
3. waits for the grace period, and then exits.

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_SHUTDOWN_GRACE_PERIOD` | `3000` | Milliseconds to wait before exiting |

Clients and load balancers use this time to move to other servers, and webhooks to be delivered. The
tool that stops the server has to wait longer than that: `terminationGracePeriodSeconds` in Kubernetes,
`stop_grace_period` in Docker Compose, `TimeoutStopSec` in systemd.

Press Ctrl+C twice to exit at once.

## Health checks

| Address | Answers `200` when |
| --- | --- |
| `:6001/` | the server runs |
| `:6001/ready` | it is not shutting down |
| `:6001/accept-traffic` | it is not shutting down, and memory usage is below the threshold |

The first two also exist on port 9601. A failing check has status `500`.

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_HTTP_ACCEPT_TRAFFIC_MEMORY_THRESHOLD` | `85` | Percentage of memory that the server may use |

This is the memory of rustypusher itself, compared to the memory limit of its container or else the memory
of the machine. With `/accept-traffic` as the check of your load balancer, a full server gets no new
connections while existing ones continue.

For example in Kubernetes:

```yaml
livenessProbe:
  httpGet: { path: /, port: 6001 }
readinessProbe:
  httpGet: { path: /ready, port: 6001 }
```

## Memory usage

`:9601/usage` returns the same numbers, in bytes:

```json
{ "memory": { "free": 8570011648, "used": 19922944, "total": 8589934592, "percent": 0.23 } }
```
