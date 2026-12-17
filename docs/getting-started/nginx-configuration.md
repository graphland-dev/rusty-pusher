# Nginx configuration

With Nginx in front you can serve rustypusher from a hostname such as `ws.example.com` on port 443, and
leave the certificates to Nginx.

```nginx
server {
    listen 443 ssl;
    listen [::]:443 ssl;
    server_name ws.example.com;

    ssl_certificate     /etc/letsencrypt/live/ws.example.com/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/ws.example.com/privkey.pem;

    # Events can be up to 100 KB each by default, and are sent in batches.
    client_max_body_size 10m;

    location / {
        proxy_pass http://127.0.0.1:6001;

        proxy_http_version 1.1;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "upgrade";
        proxy_set_header Host $host;

        # Longer than the time after which the server closes silent connections.
        proxy_read_timeout 150s;
        proxy_send_timeout 150s;
    }
}
```

Make rustypusher reachable for Nginx only, with `RUSTYPUSHER_HOST=127.0.0.1`. Then set `wssPort: 443` and
`forceTLS: true` in [your client](client-configuration.md#with-tls).

## Many connections

Nginx uses two connections per client, one on each side, so raise its limits:

```nginx
worker_rlimit_nofile 65535;

events {
    worker_connections 32768;
}
```

## Using a path

To serve rustypusher from a path of an existing site, let it know about that path and pass requests on
unchanged:

```nginx
location /ws/ {
    proxy_pass http://127.0.0.1:6001;
    # ...the same settings as above
}
```

```bash
RUSTYPUSHER_PATH_PREFIX=/ws rustypusher start
```

Do not strip the path in Nginx: the signature of an API request covers it.
