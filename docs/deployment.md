# Deployment

The server is one binary that keeps its state in an SQLite file and an `uploads/` folder. These notes cover running it on a Linux host behind a reverse proxy. The repository has no Dockerfile or service files; the examples below are starting points to adapt.

## Before you expose it

Read the limitations in the [README](../README.md#limitations) first. In particular, item, job and cache routes accept writes from anyone who can reach the server, the job types are placeholders, and `GET /auth/users/{id}` shows any user's email.

## Build

```bash
cargo build --release
```

The release profile uses fat LTO and one codegen unit, so this takes a few minutes. The result is `target/release/server`, already stripped.

## Files and the working directory

Relative paths resolve against the working directory, so run the server from a directory you control:

| Path | What |
|---|---|
| `config.toml` | Loaded if present (or the file named by `CONFIG_FILE`) |
| the database file | From `database.url`, plus SQLite's `-wal` and `-shm` files next to it |
| `uploads/` | Uploaded files, always at this relative path |
| `temp/` | Created at startup, otherwise unused |

## Settings to change

| Setting | Why |
|---|---|
| `JWT_SECRET` | The default key is in the source. Use at least 32 random characters: `openssl rand -hex 32` |
| `APP_DATABASE_URL` | An absolute path with `?mode=rwc`, for example `sqlite:/var/lib/rust-http-server/app.db?mode=rwc`, so a missing file is created instead of the server falling back to memory |
| `APP_SERVER_HOST` | Keep `127.0.0.1` behind a proxy on the same host; use `0.0.0.0` only if the port is firewalled |
| `[cors] allowed_origins` | Your real front-end origins, in a config file |
| `LOG_FORMAT=json` | One JSON object per line, for log collectors |

Only a few keys can be set through `APP_` variables; see [configuration.md](configuration.md) for the full list and for which config keys have no effect.

## systemd

```ini
# /etc/systemd/system/rust-http-server.service
[Unit]
Description=Rust HTTP Server
After=network.target

[Service]
User=rusthttp
WorkingDirectory=/var/lib/rust-http-server
ExecStart=/usr/local/bin/rust-http-server
EnvironmentFile=/etc/rust-http-server/env
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

```bash
# /etc/rust-http-server/env  (chmod 600)
JWT_SECRET=<64 hex characters>
APP_DATABASE_URL=sqlite:/var/lib/rust-http-server/app.db?mode=rwc
LOG_FORMAT=json
RUST_LOG=info
```

Set up and start it:

```bash
sudo useradd --system --home /var/lib/rust-http-server rusthttp
sudo mkdir -p /var/lib/rust-http-server
sudo chown rusthttp: /var/lib/rust-http-server
sudo cp target/release/server /usr/local/bin/rust-http-server
sudo systemctl daemon-reload
sudo systemctl enable --now rust-http-server
journalctl -u rust-http-server -f
```

The server stops cleanly on `SIGTERM` and Ctrl+C.

## Reverse proxy

The server speaks plain HTTP. Put TLS in a proxy such as nginx, and forward the WebSocket upgrade for `/ws`:

```nginx
server {
    listen 443 ssl;
    server_name api.example.com;
    # ssl_certificate and ssl_certificate_key here

    client_max_body_size 1m;  # the server rejects bodies over 1 MB anyway

    location / {
        proxy_pass http://127.0.0.1:3000;
        proxy_set_header Host $host;
    }

    location /ws {
        proxy_pass http://127.0.0.1:3000;
        proxy_http_version 1.1;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "upgrade";
        proxy_read_timeout 1h;
    }
}
```

Behind a proxy, rate limiting keys on the proxy's address: the server uses the TCP peer address and ignores `X-Forwarded-For`, so every client shares one limit. Raise `requests_per_minute`, or turn the limiter off and limit in the proxy instead.

## Health checks

| Route | Use |
|---|---|
| `GET /health/fast` | Liveness. Fixed response, skips all middleware |
| `GET /live` | Always reports alive |
| `GET /ready` | `503` if the database or item store does not answer |
| `GET /health` | Status of the database, filesystem, job queue and other components |

## Backups

Back up the database with SQLite's online backup, which is safe while the server runs, and copy `uploads/` alongside it:

```bash
sqlite3 /var/lib/rust-http-server/app.db ".backup '/backups/app-$(date +%F).db'"
tar -czf /backups/uploads-$(date +%F).tar.gz -C /var/lib/rust-http-server uploads
```

Copying the `.db` file alone while the server runs can miss data still in the `-wal` file.
