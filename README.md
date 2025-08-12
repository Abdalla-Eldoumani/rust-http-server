# Rust HTTP Server

A production-ready, feature-rich HTTP server built with Rust, Axum, and SQLite. Designed for high performance, security, and scalability with comprehensive API management, real-time WebSocket support, and advanced monitoring capabilities.

## 🚀 Quick Start

### Prerequisites
- Rust 1.70+ with Cargo
- SQLite (optional - falls back to in-memory storage)

### Installation & Running
```bash
# Clone and build
git clone https://github.com/Abdalla-Eldoumani/rust-http-server.git
cd rust-http-server
cargo build --release

# Run the server
cargo run --bin server

# Or run in development mode with debug logging
RUST_LOG=debug cargo run --bin server
```

The server starts on `http://localhost:3000` by default.

## 🎯 Core Features

### **RESTful API**
- Full CRUD operations for items with pagination
- Multiple API versions (v1, v2) with backward compatibility
- Advanced search with full-text, tag-based, and fuzzy matching
- Export functionality (JSON, CSV, YAML)

### **Authentication & Security**
- JWT-based authentication with refresh tokens
- Role-based access control (User, Admin)
- Rate limiting with configurable thresholds
- Comprehensive security headers and CORS support

### **Real-time Communication**
- WebSocket support with authentication
- Live event broadcasting (item changes, metrics updates)
- Connection management and heartbeat monitoring

### **File Management**
- Secure file upload/download with validation
- Multiple file format support
- File association with items
- Configurable storage limits

### **Background Processing**
- Async job queue with retry mechanisms
- Bulk import/export operations
- Job monitoring and management
- WebSocket notifications for job status

### **Monitoring & Observability**
- Real-time metrics collection and dashboards
- Health checks with component-level status
- System resource monitoring
- Performance analytics and alerting

### **Caching & Performance**
- Intelligent caching with TTL and invalidation
- Database connection pooling
- Request/response optimization
- Memory-efficient data structures

## 🏗️ Architecture

```
┌─────────────────┐    ┌──────────────────┐
│   HTTP Server   │────│    Core Library  │
│   (Binary)      │    │  (Business Logic)│
└─────────────────┘    └──────────────────┘
                             │
        ┌────────────────────┼─────────────────────┐
        │                    │                     │
   ┌────▼────┐         ┌─────▼─────┐         ┌─────▼─────┐
   │Database │         │WebSocket  │         │Background │
   │Manager  │         │Manager    │         │Jobs       │
   └─────────┘         └───────────┘         └───────────┘
```

**Workspace Structure:**
- `http_server/` - Binary crate (server entry point)
- `core_lib/` - Library crate (all business logic)
- `data/` - SQLite database files
- `uploads/` - File storage directory
- `docs/` - Comprehensive documentation

## 🔧 Configuration

Use the preset `config.toml` file or use environment variables:

```toml
[server]
host = "localhost" # or 127.0.0.1
port = 3000

[database]
url = "sqlite:./data/app.db"
max_connections = 10

[auth]
jwt_secret = ""
jwt_expiration_hours = 24

[rate_limit]
enable = true
requests_per_minute = 60
```

**Environment Variables:**
```bash
APP_SERVER_PORT=8080
APP_DATABASE_URL="sqlite:./custom.db"
APP_AUTH_JWT_SECRET=""
RUST_LOG=info
CONFIG_FILE=config-optimized.toml  # Use custom config file
```

## 📊 API Endpoints

### Core Endpoints
- `GET /` - Server information and available endpoints
- `GET /health` - Health check with component status
- `GET /health/fast` - Ultra-fast health check (bypasses middleware)
- `GET /dashboard` - Real-time monitoring dashboard
- `GET /websocket-test` - WebSocket testing interface

### Items API
- `GET /api/v1/items` - List items (paginated)
- `POST /api/v1/items` - Create new item
- `GET /api/v1/items/{id}` - Get specific item
- `PUT /api/v1/items/{id}` - Update item
- `DELETE /api/v1/items/{id}` - Delete item
- `GET /api/items/search` - Advanced search
- `GET /api/items/export` - Export items

### Authentication
- `POST /auth/register` - User registration
- `POST /auth/login` - User login
- `POST /auth/refresh` - Token refresh
- `GET /auth/me` - Current user info

### File Management
- `POST /api/files/upload` - Upload files
- `GET /api/files/{id}/serve` - Serve file content
- `GET /api/files/{id}/download` - Download file
- `DELETE /api/files/{id}` - Delete file

### Background Jobs
- `POST /api/jobs` - Create job
- `GET /api/jobs` - List jobs
- `GET /api/jobs/{id}/status` - Job status
- `POST /api/jobs/cleanup` - Cleanup completed jobs

## 🧪 Testing

```bash
# Run unit tests
cargo test

# API integration tests
./scripts/test_api.sh

# Advanced feature tests
./scripts/test_features.sh

# All tests with coverage
cargo test --all-features
```

## 🚀 Production Deployment

### Docker (Recommended)
```dockerfile
FROM rust:1.70 as builder
WORKDIR /app
COPY . .
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y sqlite3 ca-certificates
COPY --from=builder /app/target/release/server /usr/local/bin/
EXPOSE 3000
CMD ["server"]
```

### Systemd Service
```ini
[Unit]
Description=Rust HTTP Server
After=network.target

[Service]
Type=simple
User=rust-server
WorkingDirectory=/opt/rust-http-server
ExecStart=/opt/rust-http-server/target/release/server
Restart=always
Environment=RUST_LOG=info

[Install]
WantedBy=multi-user.target
```

## 📈 Performance

### Standard Performance
- **Throughput:** 10,000+ requests/second (on `/health/fast` endpoint)
- **Latency:** <5ms P50, <20ms P99 (optimized endpoints)
- **Memory:** ~50MB baseline usage
- **Concurrency:** 10,000+ concurrent connections
- **Database:** SQLite with connection pooling

### Performance Optimization

For maximum throughput, use the optimized configuration:

```bash
# Build with aggressive optimizations
cargo build --release

# Run with optimized config
CONFIG_FILE=config-optimized.toml cargo run --release --bin server
```

The `/health/fast` endpoint is specifically designed for high-performance scenarios:
- Bypasses all middleware layers
- Returns static JSON response
- Zero allocations per request
- Achieves >10,000 requests/sec

## 🛡️ Security Features

- JWT authentication with secure defaults
- Rate limiting (60 req/min default)
- CORS protection with configurable origins
- Security headers (CSP, HSTS, etc.)
- Input validation and sanitization
- SQL injection prevention
- File upload restrictions

## 🔍 Monitoring

Access the real-time dashboard at `/dashboard` for:
- Request/response metrics
- Error rates and endpoints
- System resource usage
- Active connections
- Cache performance
- Background job status

## 📚 Documentation

- [API Reference](docs/api-reference.md) - Complete API documentation
- [Configuration Guide](docs/configuration.md) - Detailed configuration options
- [Authentication](docs/authentication.md) - Auth setup and usage
- [WebSocket Guide](docs/websocket.md) - Real-time communication
- [Deployment Guide](docs/deployment.md) - Production deployment
- [Development Guide](docs/development.md) - Contributing and extending

## 🤝 Contributing

1. Fork the repository
2. Create a feature branch
3. Add tests for new functionality
4. Ensure all tests pass
5. Submit a pull request

## 📄 License

This project is licensed under the MIT License - see the [LICENSE](LICENSE) file for details.