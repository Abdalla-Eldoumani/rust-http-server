# Configuration Guide

Complete guide to configuring the Rust HTTP Server for different environments and use cases.

## Configuration Methods

The server supports multiple configuration methods in order of precedence:

1. **Environment Variables** (highest priority)
2. **Configuration File** (`config.toml`)
3. **Default Values** (lowest priority)

## Configuration File

Use the default `config.toml` file in the project root or create a new one:

```toml
[server]
host = "127.0.0.1"
port = 3000
max_connections = 1000
request_timeout_seconds = 30
shutdown_timeout_seconds = 10

[database]
url = "sqlite:./data/app.db"
max_connections = 10
min_connections = 1
connection_timeout_seconds = 30
migrate_on_start = true

[auth]
jwt_secret = "your-super-secret-jwt-key-change-in-production"
jwt_expiration_hours = 24
jwt_refresh_expiration_days = 7
password_min_length = 8
max_login_attempts = 5
lockout_duration_minutes = 15

[files]
upload_dir = "./uploads"
max_file_size_mb = 10
allowed_extensions = ["jpg", "jpeg", "png", "gif", "pdf", "txt", "doc", "docx"]
temp_dir = "./temp"

[cache]
max_size = 1000
default_ttl_seconds = 3600
cleanup_interval_seconds = 300
enable_stats = true

[jobs]
max_workers = 4
queue_size = 1000
job_timeout_seconds = 300
retry_attempts = 3
retry_delay_seconds = 60

[websocket]
max_connections = 1000
ping_interval_seconds = 30
pong_timeout_seconds = 10
message_buffer_size = 1024

[cors]
allowed_origins = [
  "http://localhost:3000",
  "http://localhost:3001",
  "http://localhost:8080"
]
allowed_methods = ["GET", "POST", "PUT", "DELETE", "PATCH", "HEAD", "OPTIONS"]
allowed_headers = ["content-type", "authorization", "accept"]
exposed_headers = ["x-request-id", "x-response-time"]
allow_credentials = true
max_age_seconds = 3600
enable_permissive_mode = false

[rate_limit]
enable = true
requests_per_minute = 60
burst_size = 10
enable_user_based_limits = true
user_requests_per_minute = 100
admin_requests_per_minute = 200
cleanup_interval_seconds = 300

[logging]
level = "info"
format = "pretty"
include_request_id = true
include_user_info = true
include_timing = true
log_request_body = false
log_response_body = false
max_body_size = 1024
```

## Environment Variables

All configuration options can be set via environment variables using the `APP_` prefix:

### Server Configuration
```bash
APP_SERVER_HOST=0.0.0.0
APP_SERVER_PORT=8080
APP_SERVER_MAX_CONNECTIONS=2000
APP_SERVER_REQUEST_TIMEOUT_SECONDS=60
APP_SERVER_SHUTDOWN_TIMEOUT_SECONDS=30
```

### Database Configuration
```bash
APP_DATABASE_URL="sqlite:./production.db"
APP_DATABASE_MAX_CONNECTIONS=20
APP_DATABASE_MIN_CONNECTIONS=5
APP_DATABASE_CONNECTION_TIMEOUT_SECONDS=60
APP_DATABASE_MIGRATE_ON_START=true
```

### Authentication Configuration
```bash
APP_AUTH_JWT_SECRET="production-secret-key-256-bits-long"
APP_AUTH_JWT_EXPIRATION_HOURS=24
APP_AUTH_JWT_REFRESH_EXPIRATION_DAYS=30
APP_AUTH_PASSWORD_MIN_LENGTH=12
APP_AUTH_MAX_LOGIN_ATTEMPTS=3
APP_AUTH_LOCKOUT_DURATION_MINUTES=30
```

### File Management Configuration
```bash
APP_FILES_UPLOAD_DIR="/var/uploads"
APP_FILES_MAX_FILE_SIZE_MB=50
APP_FILES_TEMP_DIR="/tmp/rust-server"
```

### Cache Configuration
```bash
APP_CACHE_MAX_SIZE=5000
APP_CACHE_DEFAULT_TTL_SECONDS=7200
APP_CACHE_CLEANUP_INTERVAL_SECONDS=600
APP_CACHE_ENABLE_STATS=true
```

### Job Queue Configuration
```bash
APP_JOBS_MAX_WORKERS=8
APP_JOBS_QUEUE_SIZE=5000
APP_JOBS_JOB_TIMEOUT_SECONDS=1800
APP_JOBS_RETRY_ATTEMPTS=5
APP_JOBS_RETRY_DELAY_SECONDS=120
```

### WebSocket Configuration
```bash
APP_WEBSOCKET_MAX_CONNECTIONS=5000
APP_WEBSOCKET_PING_INTERVAL_SECONDS=30
APP_WEBSOCKET_PONG_TIMEOUT_SECONDS=10
APP_WEBSOCKET_MESSAGE_BUFFER_SIZE=2048
```

### Rate Limiting Configuration
```bash
APP_RATE_LIMIT_ENABLE=true
APP_RATE_LIMIT_REQUESTS_PER_MINUTE=120
APP_RATE_LIMIT_BURST_SIZE=20
APP_RATE_LIMIT_ENABLE_USER_BASED_LIMITS=true
APP_RATE_LIMIT_USER_REQUESTS_PER_MINUTE=200
APP_RATE_LIMIT_ADMIN_REQUESTS_PER_MINUTE=500
```

### Logging Configuration
```bash
RUST_LOG=debug
LOG_FORMAT=json
APP_LOGGING_INCLUDE_REQUEST_ID=true
APP_LOGGING_INCLUDE_USER_INFO=true
APP_LOGGING_INCLUDE_TIMING=true
APP_LOGGING_LOG_REQUEST_BODY=false
APP_LOGGING_LOG_RESPONSE_BODY=false
```

## Environment-Specific Configurations

### Development
```toml
[server]
host = "127.0.0.1"
port = 3000

[database]
url = "sqlite:./data/dev.db"

[logging]
level = "debug"
format = "pretty"
log_request_body = true

[rate_limit]
enable = false

[cors]
enable_permissive_mode = true
```

### Testing
```toml
[server]
port = 3001

[database]
url = "sqlite::memory:"

[logging]
level = "warn"

[cache]
max_size = 100

[jobs]
max_workers = 1
```

### Production
```toml
[server]
host = "0.0.0.0"
port = 8080
max_connections = 5000

[database]
url = "sqlite:/var/lib/rust-server/production.db"
max_connections = 50

[auth]
jwt_secret = "${JWT_SECRET}"
jwt_expiration_hours = 1
password_min_length = 12

[files]
upload_dir = "/var/uploads"
max_file_size_mb = 100

[logging]
level = "info"
format = "json"
log_request_body = false
log_response_body = false

[rate_limit]
enable = true
requests_per_minute = 1000
burst_size = 50
```

## Database Configuration

### SQLite (Default)
```toml
[database]
url = "sqlite:./data/app.db"
max_connections = 10
```

### In-Memory (Testing)
```toml
[database]
url = "sqlite::memory:"
```

### File-based with Custom Path
```toml
[database]
url = "sqlite:/path/to/database.db"
```

## Security Configuration

### JWT Security
```toml
[auth]
# Use a strong, random secret (256+ bits)
jwt_secret = "your-256-bit-secret-key-here"
# Short expiration for better security
jwt_expiration_hours = 1
# Longer refresh token expiration
jwt_refresh_expiration_days = 7
# Strong password requirements
password_min_length = 12
# Account lockout protection
max_login_attempts = 3
lockout_duration_minutes = 30
```

### CORS Security
```toml
[cors]
# Specific origins only
allowed_origins = [
  "https://yourdomain.com",
  "https://app.yourdomain.com"
]
# Minimal required methods
allowed_methods = ["GET", "POST", "PUT", "DELETE"]
# Required headers only
allowed_headers = ["content-type", "authorization"]
# Disable credentials if not needed
allow_credentials = false
# Reasonable cache time
max_age_seconds = 3600
# Never use permissive mode in production
enable_permissive_mode = false
```

### Rate Limiting Security
```toml
[rate_limit]
enable = true
# Conservative limits
requests_per_minute = 60
burst_size = 10
# User-based limits
enable_user_based_limits = true
user_requests_per_minute = 100
admin_requests_per_minute = 200
```

## Performance Tuning

### High-Traffic Configuration
```toml
[server]
max_connections = 10000
request_timeout_seconds = 10

[database]
max_connections = 100
min_connections = 20

[cache]
max_size = 10000
default_ttl_seconds = 1800

[jobs]
max_workers = 16
queue_size = 10000

[websocket]
max_connections = 10000
```

### Low-Resource Configuration
```toml
[server]
max_connections = 100

[database]
max_connections = 5
min_connections = 1

[cache]
max_size = 500

[jobs]
max_workers = 2
queue_size = 100

[websocket]
max_connections = 100
```

## Monitoring Configuration

### Enhanced Logging
```toml
[logging]
level = "info"
format = "json"
include_request_id = true
include_user_info = true
include_timing = true
# Enable for debugging (impacts performance)
log_request_body = false
log_response_body = false
max_body_size = 1024
```

### Metrics Collection
```toml
[cache]
enable_stats = true

# Enable health checks
[server]
# Health check endpoints automatically enabled
```

## File Storage Configuration

### Local Storage
```toml
[files]
upload_dir = "./uploads"
temp_dir = "./temp"
max_file_size_mb = 10
allowed_extensions = [
  "jpg", "jpeg", "png", "gif", "webp",  # Images
  "pdf", "doc", "docx", "txt",          # Documents
  "zip", "tar", "gz"                    # Archives
]
```

### Production File Storage
```toml
[files]
upload_dir = "/var/lib/rust-server/uploads"
temp_dir = "/tmp/rust-server"
max_file_size_mb = 100
# Restrict file types for security
allowed_extensions = ["jpg", "jpeg", "png", "pdf", "txt"]
```

## Validation Rules

The server validates all configuration on startup:

- **Server port**: Must be > 0
- **Database URL**: Cannot be empty
- **JWT secret**: Cannot be empty (warns if using default)
- **Password length**: Must be >= 6
- **File size**: Must be > 0
- **Cache size**: Must be > 0
- **Worker count**: Must be > 0
- **Connection limits**: Must be > 0

## Configuration Loading Order

1. **Default values** are loaded first
2. **config.toml** file overrides defaults (if exists)
3. **Environment variables** override everything

Example loading:
```bash
# Uses config.toml + environment overrides
cargo run --bin server

# Uses only environment variables
APP_SERVER_PORT=8080 APP_DATABASE_URL="sqlite:./prod.db" cargo run --bin server
```

## Docker Configuration

### Using Environment Variables
```dockerfile
FROM rust:1.70 as builder
# ... build steps ...

FROM debian:bookworm-slim
ENV APP_SERVER_HOST=0.0.0.0
ENV APP_SERVER_PORT=3000
ENV APP_DATABASE_URL=sqlite:/data/app.db
ENV RUST_LOG=info
EXPOSE 3000
CMD ["server"]
```

### Using Config File
```dockerfile
COPY config.toml /app/config.toml
WORKDIR /app
CMD ["server"]
```

## Troubleshooting

### Common Configuration Issues

1. **Port already in use**
   ```bash
   APP_SERVER_PORT=8080 cargo run --bin server
   ```

2. **Database permission errors**
   ```bash
   mkdir -p data
   chmod 755 data
   ```

3. **File upload directory issues**
   ```bash
   mkdir -p uploads temp
   chmod 755 uploads temp
   ```

4. **JWT secret warnings**
   ```bash
   APP_AUTH_JWT_SECRET="$(openssl rand -hex 32)" cargo run --bin server
   ```

### Configuration Validation

The server validates configuration on startup and will exit with detailed error messages if invalid:

```
Error: Configuration validation failed
  - Server port cannot be 0
  - JWT secret cannot be empty
  - Password minimum length must be at least 6
```

### Environment Variable Debugging

Enable debug logging to see configuration loading:
```bash
RUST_LOG=debug cargo run --bin server
```

This will show which configuration values are loaded from which sources.