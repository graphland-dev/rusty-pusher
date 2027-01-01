# Prometheus metrics

| Name | Default | Description |
| --- | --- | --- |
| `SOCKCAST_METRICS_ENABLED` | `false` | Collect metrics |
| `SOCKCAST_METRICS_HOST` | `0.0.0.0` | The address to listen on |
| `SOCKCAST_METRICS_SERVER_PORT` | `9601` | The port |
| `SOCKCAST_METRICS_PROMETHEUS_PREFIX` | `sockcast_` | Put in front of the name of every metric |
| `SOCKCAST_METRICS_DRIVER` | `prometheus` | The only one there is |

```bash
SOCKCAST_METRICS_ENABLED=true sockcast start
```

Metrics are then available at `http://localhost:9601/metrics`, or as JSON at
`http://localhost:9601/metrics?json=1`. Let Prometheus collect them:

```yaml
scrape_configs:
  - job_name: sockcast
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
| `sockcast_connected` | gauge | Connected clients |
| `sockcast_new_connections_total` | counter | Connections opened |
| `sockcast_new_disconnections_total` | counter | Connections closed |
| `sockcast_socket_received_bytes` | counter | Bytes received from clients |
| `sockcast_socket_transmitted_bytes` | counter | Bytes sent to clients |
| `sockcast_ws_messages_received_total` | counter | Messages received from clients |
| `sockcast_ws_messages_sent_total` | counter | Messages sent to clients |
| `sockcast_http_received_bytes` | counter | Bytes received by the REST API |
| `sockcast_http_transmitted_bytes` | counter | Bytes sent by the REST API |
| `sockcast_http_calls_received_total` | counter | Successful REST API requests |

With [several servers](horizontal-scaling.md), these are about the requests they send each other:

| Name | Type | Description |
| --- | --- | --- |
| `sockcast_horizontal_adapter_sent_requests` | counter | Requests sent |
| `sockcast_horizontal_adapter_received_requests` | counter | Requests received |
| `sockcast_horizontal_adapter_received_responses` | counter | Answers received |
| `sockcast_horizontal_adapter_resolved_promises` | counter | Requests answered by all servers |
| `sockcast_horizontal_adapter_uncomplete_promises` | counter | Requests that timed out |
| `sockcast_horizontal_adapter_resolve_time` | histogram | How long answers took |

And about the process, without labels for the app:

| Name | Type | Description |
| --- | --- | --- |
| `sockcast_process_cpu_seconds_total` | counter | CPU time used |
| `sockcast_process_resident_memory_bytes` | gauge | Memory used |
| `sockcast_process_start_time_seconds` | gauge | When the server started |

## Useful queries

```text
sum(sockcast_connected)
sum by (app_id) (rate(sockcast_ws_messages_sent_total[1m]))
rate(sockcast_horizontal_adapter_uncomplete_promises[5m]) > 0
```
