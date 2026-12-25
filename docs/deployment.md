# Deployment

The server is one program that keeps its state in an SQLite file and two folders. These notes put it on a Linux machine behind nginx, which does the TLS.

## Build

```bash
cargo build --release
```

The result is `target/release/server`. It has everything in it, the pages too.

## systemd

```ini
# /etc/systemd/system/rust-http-server.service
[Unit]
Description=Rust HTTP server
After=network.target

[Service]
User=rusthttp
WorkingDirectory=/var/lib/rust-http-server
EnvironmentFile=/etc/rust-http-server.env
ExecStart=/usr/local/bin/rust-http-server
Restart=on-failure
UMask=0077
NoNewPrivileges=yes
ProtectSystem=strict
ReadWritePaths=/var/lib/rust-http-server

[Install]
WantedBy=multi-user.target
```

```bash
sudo useradd --system rusthttp
sudo install -d -o rusthttp -m 700 /var/lib/rust-http-server
sudo install target/release/server /usr/local/bin/rust-http-server
sudo install -m 600 /dev/null /etc/rust-http-server.env
sudo tee /etc/rust-http-server.env > /dev/null <<EOF
JWT_SECRET=$(openssl rand -hex 32)
LOG_FORMAT=json
APP_SERVER_TRUSTED_PROXIES='["127.0.0.1"]'
EOF
sudo systemctl enable --now rust-http-server
```

The first admin is made on the machine, after signing up through the API or the test page:

```bash
cd /var/lib/rust-http-server && sudo -u rusthttp rust-http-server make-admin sam
```

`systemctl stop` lets requests finish for up to 10 seconds. An export job that is cut off carries on at the next start.

## nginx

```nginx
server {
    listen 443 ssl;
    server_name api.example.com;
    # ssl_certificate and ssl_certificate_key here

    client_max_body_size 1m;
    add_header Strict-Transport-Security "max-age=31536000" always;

    location / {
        proxy_pass http://127.0.0.1:3000;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    }

    location /ws {
        proxy_pass http://127.0.0.1:3000;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "upgrade";
        proxy_read_timeout 2m;
    }
}
```

The limits count by address, so the server has to know who is behind the proxy. `trusted_proxies` tells it to believe the `X-Forwarded-For` that nginx adds. Without it everybody shares one limit, and with a proxy in the list that doesn't set the header they do too. Never list an address that isn't your proxy, because whoever is there can pretend to be anyone.

The server itself speaks plain HTTP/1.1. Keep it on `127.0.0.1`, or behind a firewall.

## Backups

```bash
cd /var/lib/rust-http-server
sudo -u rusthttp sqlite3 data/app.db ".backup '/var/lib/rust-http-server/app-$(date +%F).db'"
```

Copying the `.db` file by itself while the server runs can miss what is still in the `-wal` file beside it. `uploads/` needs a copy too. `exports/` can always be made again.
