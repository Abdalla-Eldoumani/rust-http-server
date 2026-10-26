# Configuration

Many keys in the config file are read and validated but never used by the running server. The tables below mark which keys take effect.

## Where settings come from

Later sources override earlier ones:

1. Built-in defaults (`core_lib/src/config/settings.rs`).
2. A TOML file: the path in `CONFIG_FILE` if that file exists, otherwise `config.toml` in the working directory if it exists.
3. Environment variables named `APP_<SECTION>_<KEY>`.

The server validates the merged result at startup and exits with `Failed to load configuration: <reason>` if a check fails.

`config.toml` in the repository holds the defaults with a higher rate limit (600 per minute). `config-optimized.toml` turns rate limiting off and is meant for load tests: run with `CONFIG_FILE=config-optimized.toml`.

### Environment variables

Both the section and the key are split on `_`, so only keys whose name is a single word can be set from the environment. In practice that means:

| Variable | Sets |
|---|---|
| `APP_SERVER_HOST` | `server.host` |
| `APP_SERVER_PORT` | `server.port` |
| `APP_DATABASE_URL` | `database.url` |
| `APP_LOGGING_LEVEL` | `logging.level` (validated, not used) |
| `APP_LOGGING_FORMAT` | `logging.format` (validated, not used) |

Any other `APP_` variable, such as `APP_RATE_LIMIT_ENABLE` or `APP_AUTH_JWT_SECRET`, is silently ignored. Set those keys in a TOML file instead.

Four more variables are read directly by the code:

| Variable | Effect |
|---|---|
| `JWT_SECRET` | Signing key for access and refresh tokens. Must be at least 32 characters. If unset, a default key written in `core_lib/src/auth/jwt.rs` is used, so set it for anything beyond local use. |
| `RUST_LOG` | Log filter. The default is `server=info,tower_http=debug,axum=debug` in release builds (`debug` for the server in debug builds), which hides log lines from `core_lib`. Use `RUST_LOG=info` to see them. |
| `LOG_FORMAT` | `json` switches logs to JSON. Anything else, or unset, gives the multi-line readable format. |
| `RUST_ENV` | Only printed at startup. |

## Keys

"Used" means the running server reads the value. "No" means it is parsed and validated, and the behaviour is fixed in code instead.

### `[server]`

| Key | Default | Used | Notes |
|---|---|---|---|
| `host` | `127.0.0.1` | Yes | Use `0.0.0.0` to listen on all interfaces |
| `port` | `3000` | Yes | Must not be 0 |
| `max_connections` | `1000` | No | Must be above 0 |
| `request_timeout_seconds` | `30` | No | |
| `shutdown_timeout_seconds` | `10` | No | |

### `[database]`

| Key | Default | Used | Notes |
|---|---|---|---|
| `url` | `sqlite:./data.db` | Yes | `config.toml` sets `sqlite:./data/app.db` |
| `max_connections` | `10` | No | The pool is fixed at 10 maximum, 2 minimum |
| `min_connections` | `1` | No | |
| `connection_timeout_seconds` | `30` | No | Acquire timeout is fixed at 30 seconds |
| `migrate_on_start` | `true` | No | Migrations always run |

sqlx does not create a missing database file unless the URL ends in `?mode=rwc`, for example `sqlite:./data/app.db?mode=rwc`. The parent directory must exist. If the database cannot be opened, the server logs a warning and runs on an in-memory item store with accounts, file uploads and jobs turned off. `sqlite::memory:` selects that in-memory mode directly.

### `[auth]`

None of these keys is used. Access tokens last 1 hour and refresh tokens 7 days, and the signing key comes from `JWT_SECRET`.

| Key | Default | Notes |
|---|---|---|
| `jwt_secret` | a fixed 32-character string | Only checked for being non-empty; a warning is logged when it equals the default |
| `jwt_expiration_hours` | `24` | |
| `jwt_refresh_expiration_days` | `7` | |
| `password_min_length` | `8` | Must be at least 6 |
| `max_login_attempts` | `5` | There is no login lockout |
| `lockout_duration_minutes` | `15` | |

### `[files]`

| Key | Default | Used | Notes |
|---|---|---|---|
| `upload_dir` | `./uploads` | Partly | Created at startup. Uploaded files are always stored under `uploads/` in the working directory, whatever this says |
| `temp_dir` | `./temp` | Partly | Created at startup, not otherwise used |
| `max_file_size_mb` | `10` | No | The upload code allows 10 MB, but every request body over 1 MB is rejected first, so uploads are capped at 1 MB. Must be above 0 |
| `allowed_extensions` | images, PDF, text, Word | No | Uploads are checked against a fixed list of content types in `core_lib/src/files/validation.rs` |

### `[cache]`, `[jobs]`, `[websocket]`

None of these keys is used. The response cache, the job queue and the WebSocket manager are built with fixed settings. The job queue starts two workers at boot regardless of `max_workers`.

| Key | Default | Validation |
|---|---|---|
| `cache.max_size` | `1000` | Above 0 |
| `cache.default_ttl_seconds` | `3600` | |
| `cache.cleanup_interval_seconds` | `300` | |
| `cache.enable_stats` | `true` | |
| `jobs.max_workers` | `4` | Above 0 |
| `jobs.queue_size` | `1000` | |
| `jobs.job_timeout_seconds` | `300` | |
| `jobs.retry_attempts` | `3` | |
| `jobs.retry_delay_seconds` | `60` | |
| `websocket.max_connections` | `1000` | Above 0 |
| `websocket.ping_interval_seconds` | `30` | |
| `websocket.pong_timeout_seconds` | `10` | |
| `websocket.message_buffer_size` | `1024` | |

### `[cors]`

All keys are used.

| Key | Default |
|---|---|
| `allowed_origins` | `localhost` and `127.0.0.1` on ports 3000, 3001, 5173, 5174 and 8080 (see `config.toml` for the exact list) |
| `allowed_methods` | `GET POST PUT DELETE PATCH HEAD OPTIONS` |
| `allowed_headers` | `content-type authorization accept x-requested-with user-agent origin referer cache-control` |
| `exposed_headers` | `x-request-id x-response-time x-ratelimit-limit x-ratelimit-remaining` |
| `allow_credentials` | `true` |
| `max_age_seconds` | `3600` |
| `enable_permissive_mode` | `false` |

`enable_permissive_mode = true` ignores the other keys and allows any origin, method and header, with credentials off. Entries that do not parse as an origin, method or header name are dropped without a warning.

### `[rate_limit]`

| Key | Default | Used | Notes |
|---|---|---|---|
| `enable` | `true` | Yes | Turns the rate-limit middleware on or off |
| `requests_per_minute` | `60` | Yes | Per client IP, over a sliding 60-second window. `config.toml` sets 600 |
| `cleanup_interval_seconds` | `300` | Yes | How often expired entries are dropped |
| `enable_user_based_limits` | `true` | In code only | Meant to key limits by user instead of IP. The token is parsed after rate limiting runs, so every request is limited by IP |
| `user_requests_per_minute` | `100` | In code only | Never reached, for the same reason |
| `burst_size` | `10` | No | Must be above 0 when `enable` is true |
| `admin_requests_per_minute` | `200` | No | |

A limited request gets `429 Too Many Requests` with `retry-after`, `x-ratelimit-limit` and `x-ratelimit-remaining` headers.

### `[logging]`

| Key | Default | Used | Notes |
|---|---|---|---|
| `include_request_id` | `true` | Yes | Generates an `x-request-id`, adds it to the log line and returns it as a response header |
| `include_timing` | `true` | Yes | Adds an `x-response-time` response header. Latency is logged either way |
| `include_user_info` | `true` | In code only | Meant to log the user from the token, but logging runs before the token is parsed, so no user is ever logged |
| `level` | `info` | No | Must be `debug`, `info`, `warn` or `error`. Use `RUST_LOG` instead |
| `format` | `pretty` | No | Must be `json`, `pretty` or `compact`. Use `LOG_FORMAT` instead |
| `log_request_body` | `false` | No | |
| `log_response_body` | `false` | No | |
| `max_body_size` | `1024` | No | |

## Examples

Run on all interfaces on port 8080 with a database that is created if missing:

```bash
mkdir -p data
export JWT_SECRET="$(openssl rand -hex 32)"
APP_SERVER_HOST=0.0.0.0 APP_SERVER_PORT=8080 \
APP_DATABASE_URL='sqlite:./data/app.db?mode=rwc' \
./target/release/server
```

Turn off rate limiting and allow any origin, in a file of your own:

```toml
# local.toml: only the keys you change are needed
[rate_limit]
enable = false

[cors]
enable_permissive_mode = true
```

```bash
CONFIG_FILE=local.toml ./target/release/server
```

## Troubleshooting

- `Address already in use`: another process has the port. Pick another with `APP_SERVER_PORT`.
- `Failed to initialize database, falling back to in-memory store`: the database file is missing and the URL has no `?mode=rwc`, or its directory does not exist or is not writable.
- An `APP_` variable has no effect: it names a key with an underscore in it. Put the key in a TOML file and point `CONFIG_FILE` at it.
- Tokens from one run are rejected after a restart: `JWT_SECRET` changed or was unset in one of the runs.
