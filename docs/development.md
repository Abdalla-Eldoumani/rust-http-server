# Development

## Setup

Install Rust with rustup (stable, edition 2021). The SQLite driver is bundled through sqlx, so no system SQLite is needed to build.

```bash
git clone https://github.com/Abdalla-Eldoumani/rust-http-server.git
cd rust-http-server
mkdir -p data
APP_DATABASE_URL='sqlite:./data/dev.db?mode=rwc' cargo run --bin server
```

A debug build compiles much faster than a release build. In debug builds the server logs at `debug` level by default; set `RUST_LOG=info` to see `core_lib` logs too, or narrow it, for example `RUST_LOG=server=debug,core_lib=debug`.

## Layout

| Path | Contents |
|---|---|
| `http_server/src/main.rs` | The `server` binary: loads config, opens the database, builds `AppState`, starts the job workers and background tasks, serves |
| `core_lib/src/lib.rs` | `AppState`, the middleware stack (`create_app_with_config`) and `run_server` |
| `core_lib/src/handlers/routes.rs` | `create_routes` (every route), the item, search, export and form handlers, and the HTML for `/dashboard`, `/test` and `/websocket-test` |
| `core_lib/src/handlers/` | Handlers for auth, files, jobs, cache, health and metrics |
| `core_lib/src/database/` | Pool setup, the item repository and the migrations |
| `core_lib/src/auth/` | JWT service, password hashing, user repository |
| `core_lib/src/files/`, `jobs/`, `cache/`, `search/`, `websocket/` | One module per feature |
| `core_lib/src/middleware/` | CORS, rate limit, cache, logging, request validation, optional JWT parsing |
| `core_lib/src/validation/` | Input rules and the SQL-injection and XSS pattern checks |
| `core_lib/src/config/settings.rs` | Config structs, defaults, loading and validation |
| `core_lib/tests/` | Integration tests |
| `scripts/` | curl-based checks against a running server |

The top-level `src/main.rs` is not part of the workspace and is never built.

## Adding a route

1. Write the handler. Item-style handlers return `Json(ApiResponse::success(value))` and use `AppError` for failures, which renders as `{"error": ..., "status": ...}` (`core_lib/src/error.rs`).
2. Register it in `create_routes` in `core_lib/src/handlers/routes.rs`, or in the matching `create_*_routes` function for `/api/files`, `/api/jobs` and `/api/cache`.
3. Add it to the endpoint map in `handle_root` if clients should discover it from `GET /`.
4. Add a test in `core_lib/tests/` or next to the handler.

Middleware runs outermost first in this order: security headers, logging, request validation, input validation, metrics, rate limit, response cache, optional JWT parsing, CORS. A handler that needs the user reads `Option<Extension<AuthUser>>`; it is set only when a valid token was sent.

## Database changes

Migrations are a numbered list in `core_lib/src/database/migrations.rs` (currently 1 to 6: items, users, files, jobs, the FTS5 search table, a jobs update). They run at every startup, and the applied versions are recorded in the database. To change the schema, append a migration with the next version number; do not edit one that has shipped, since existing databases will not rerun it.

## Tests

```bash
cargo test --workspace --no-fail-fast
cargo test -p core_lib auth          # tests whose name contains "auth"
cargo test -- --nocapture            # show println! output
```

Some tests fail; the [README](../README.md#tests) has the current state. Tests that use `uploads/`, `temp/` or SQLite files create them in the crate directory.

The scripts in `scripts/` (`test_api.sh`, `test_features.sh`, `cache_test.sh` and others) expect a server on `localhost:3000`:

```bash
cargo run --bin server &
./scripts/test_api.sh
```

## Formatting and lints

```bash
cargo fmt --all
cargo clippy --workspace --all-targets
```
