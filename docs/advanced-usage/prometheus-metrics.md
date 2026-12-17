# Prometheus metrics

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_METRICS_ENABLED` | `false` | Collect metrics |
| `RUSTYPUSHER_METRICS_HOST` | `0.0.0.0` | The address to listen on |
| `RUSTYPUSHER_METRICS_SERVER_PORT` | `9601` | The port |
| `RUSTYPUSHER_METRICS_PROMETHEUS_PREFIX` | `rustypusher_` | Put in front of the name of every metric |
| `RUSTYPUSHER_METRICS_DRIVER` | `prometheus` | The only one there is |

```bash
RUSTYPUSHER_METRICS_ENABLED=true rustypusher start
```

Metrics are then available at `http://localhost:9601/metrics`, or as JSON at
`http://localhost:9601/metrics?json=1`. Let Prometheus collect them:

```yaml
scrape_configs:
  - job_name: rustypusher
    static_configs:
      - targets: ["10.0.0.10:9601", "10.0.0.11:9601"]
```

> [!WARNING]
> The port has no authentication, and the metrics contain the ids of your apps. Do not expose it to the
> internet.

It listens even when metrics are disabled, for the [health checks and memory usage](graceful-shutdowns.md).

## Available metrics

Each has the labels `app_id` and `port`.

| Name | Type | Description |
| --- | --- | --- |
| `rustypusher_connected` | gauge | Connected clients |
| `rustypusher_new_connections_total` | counter | Connections opened |
| `rustypusher_new_disconnections_total` | counter | Connections closed |
| `rustypusher_socket_received_bytes` | counter | Bytes received from clients |
| `rustypusher_socket_transmitted_bytes` | counter | Bytes sent to clients |
| `rustypusher_ws_messages_received_total` | counter | Messages received from clients |
| `rustypusher_ws_messages_sent_total` | counter | Messages sent to clients |
| `rustypusher_http_received_bytes` | counter | Bytes received by the REST API |
| `rustypusher_http_transmitted_bytes` | counter | Bytes sent by the REST API |
| `rustypusher_http_calls_received_total` | counter | Successful REST API requests |

With [several servers](horizontal-scaling.md), these are about the requests they send each other:

| Name | Type | Description |
| --- | --- | --- |
| `rustypusher_horizontal_adapter_sent_requests` | counter | Requests sent |
| `rustypusher_horizontal_adapter_received_requests` | counter | Requests received |
| `rustypusher_horizontal_adapter_received_responses` | counter | Answers received |
| `rustypusher_horizontal_adapter_resolved_promises` | counter | Requests answered by all servers |
| `rustypusher_horizontal_adapter_uncomplete_promises` | counter | Requests that timed out |
| `rustypusher_horizontal_adapter_resolve_time` | histogram | How long answers took |

And about the process, without labels for the app:

| Name | Type | Description |
| --- | --- | --- |
| `rustypusher_process_cpu_seconds_total` | counter | CPU time used |
| `rustypusher_process_resident_memory_bytes` | gauge | Memory used |
| `rustypusher_process_start_time_seconds` | gauge | When the server started |

## Useful queries

```text
sum(rustypusher_connected)
sum by (app_id) (rate(rustypusher_ws_messages_sent_total[1m]))
rate(rustypusher_horizontal_adapter_uncomplete_promises[5m]) > 0
```
