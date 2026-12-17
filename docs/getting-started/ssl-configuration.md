# SSL configuration

Browsers only allow secure `wss://` connections from pages that use `https://`. You can either let
rustypusher handle TLS itself, or put [a proxy such as Nginx](nginx-configuration.md) in front of it.

## Serving TLS directly

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_SSL_CERT` | | Path to the certificate, in PEM format |
| `RUSTYPUSHER_SSL_KEY` | | Path to its private key, in PEM format |

```bash
RUSTYPUSHER_SSL_CERT=/etc/ssl/fullchain.pem RUSTYPUSHER_SSL_KEY=/etc/ssl/privkey.pem rustypusher start
```

Both are needed. Port 6001 then only accepts TLS connections, for WebSockets as well as the REST API.
The metrics port stays plain HTTP.

The files are read once, when the server starts. Restart it after renewing a certificate.

### Intermediate certificates

The certificate file has to contain the full chain: your own certificate first, followed by any
intermediate ones. Let's Encrypt calls this file `fullchain.pem`. If you have them separately:

```bash
cat certificate.pem intermediate.pem > fullchain.pem
```

### Keys with a passphrase

These are not supported, and neither is `RUSTYPUSHER_SSL_PASS`. Decrypt the key first, and protect the
result with file permissions:

```bash
openssl pkey -in encrypted.pem -out privkey.pem && chmod 600 privkey.pem
```

## Configuring clients

Set `forceTLS: true` and `wssPort` in [your client](client-configuration.md#with-tls), and use the
`https` scheme in [your backend](backend-configuration.md).
