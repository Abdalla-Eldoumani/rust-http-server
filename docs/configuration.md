# Configuration

Settings come from three places, and a later one wins:

1. The defaults, which are also what [config.toml](../config.toml) says.
2. `config.toml` in the folder the server starts in, or the file named by `CONFIG_FILE`.
3. An environment variable for the key, `APP_<SECTION>_<KEY>`. `APP_SERVER_PORT=8080` sets `port` under `[server]`, and `APP_RATE_LIMIT_ENABLE=false` sets `enable` under `[rate_limit]`. A list is written the way TOML writes it: `APP_CORS_ALLOWED_ORIGINS='["https://example.com"]'`.

A key the server doesn't know, a value of the wrong kind or a `CONFIG_FILE` that isn't there stops it at the start with a message.

| Key | Default | What it does |
|---|---|---|
| `server.host` | `127.0.0.1` | The address to listen on. `0.0.0.0` is every interface |
| `server.port` | `3000` | |
| `server.max_connections` | `1000` | Open connections in total, WebSockets included. The rest are closed right away |
| `server.max_connections_per_address` | `100` | The same for one address |
| `server.trusted_proxies` | none | Addresses of proxies whose `X-Forwarded-For` is believed. See [deployment.md](deployment.md) |
| `database.url` | `sqlite:./data/app.db` | Created if it isn't there, with its folder |
| `files.upload_dir` | `./uploads` | |
| `files.export_dir` | `./exports` | |
| `files.megabytes_per_user` | `100` | Room for one account's uploads |
| `cors.allowed_origins` | none | Other sites whose pages may call the API, like `https://example.com` |
| `rate_limit.enable` | `true` | |
| `rate_limit.requests_per_minute` | `600` | For one address |
| `rate_limit.logins_per_minute` | `10` | Registering and signing in, for one address |

Relative paths start from the folder the server runs in. Folders it creates are readable only by the account it runs as.

Three more variables aren't in the file:

| Variable | What it does |
|---|---|
| `JWT_SECRET` | The key that signs tokens. See [authentication.md](authentication.md) |
| `RUST_LOG` | What to log. The default is `info,sqlx=warn` |
| `LOG_FORMAT` | `json` for one JSON object on each line |
