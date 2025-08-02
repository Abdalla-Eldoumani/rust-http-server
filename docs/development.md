# Development Guide

Guide for developers contributing to and extending the Rust HTTP Server.

## Development Setup

### Prerequisites
- **Rust 1.70+** with Cargo
- **Git** for version control
- **SQLite** (optional, falls back to in-memory)
- **curl** for API testing
- **jq** for JSON processing (optional)

### Quick Start
```bash
# Clone repository
git clone https://github.com/Abdalla-Eldoumani/rust-http-server.git
cd rust-http-server

# Install dependencies and build
cargo build

# Run in development mode
RUST_LOG=debug cargo run --bin server

# Run tests
cargo test

# Run with auto-reload (install cargo-watch)
cargo install cargo-watch
cargo watch -x "run --bin server"
```

### Development Configuration
```toml
# config.toml (development)
[server]
host = "127.0.0.1"
port = 3000

[database]
url = "sqlite:./data/dev.db"

[logging]
level = "debug"
format = "pretty"
log_request_body = true
log_response_body = true

[rate_limit]
enable = false  # Disable for development

[cors]
enable_permissive_mode = true
```

## Project Architecture

### Workspace Structure
```
rust-http-server/
├── Cargo.toml              # Workspace configuration
├── http_server/             # Binary crate (server entry point)
│   ├── Cargo.toml
│   └── src/main.rs
├── core_lib/                # Library crate (business logic)
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs           # Library entry point
│       ├── auth/            # Authentication module
│       ├── cache/           # Caching system
│       ├── database/        # Database layer
│       ├── handlers/        # HTTP handlers
│       ├── middleware/      # Custom middleware
│       ├── models/          # Data models
│       ├── services/        # Business logic
│       ├── validation/      # Input validation
│       └── websocket/       # WebSocket support
├── data/                    # SQLite database files
├── uploads/                 # File uploads
├── docs/                    # Documentation
└── scripts/                 # Test and utility scripts
```

### Module Organization

#### Core Library (`core_lib/src/`)
- **`auth/`** - JWT authentication, user management
- **`cache/`** - In-memory caching with TTL
- **`database/`** - SQLite integration, migrations
- **`handlers/`** - HTTP route handlers
- **`middleware/`** - Custom Axum middleware
- **`models/`** - Data structures and serialization
- **`services/`** - Business logic layer
- **`validation/`** - Input validation and security
- **`websocket/`** - Real-time communication

#### Key Files
- **`lib.rs`** - Library entry point, exports
- **`error.rs`** - Error types and handling
- **`metrics.rs`** - Performance metrics collection
- **`store.rs`** - In-memory data store

## Adding New Features

### 1. Adding a New API Endpoint

#### Step 1: Define the Model
```rust
// core_lib/src/models/my_model.rs
use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MyModel {
    pub id: u64,
    pub name: String,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateMyModelRequest {
    pub name: String,
    pub description: Option<String>,
}
```

#### Step 2: Add Database Support
```rust
// core_lib/src/database/my_model_repository.rs
use sqlx::SqlitePool;
use crate::{models::MyModel, error::Result};

pub struct MyModelRepository {
    pool: SqlitePool,
}

impl MyModelRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn create(&self, name: String, description: Option<String>) -> Result<MyModel> {
        let now = chrono::Utc::now();
        
        let result = sqlx::query!(
            r#"
            INSERT INTO my_models (name, description, created_at, updated_at)
            VALUES (?, ?, ?, ?)
            "#,
            name,
            description,
            now,
            now
        )
        .execute(&self.pool)
        .await?;

        let id = result.last_insert_rowid() as u64;
        
        Ok(MyModel {
            id,
            name,
            description,
            created_at: now,
            updated_at: now,
        })
    }

    pub async fn get_by_id(&self, id: u64) -> Result<Option<MyModel>> {
        let result = sqlx::query_as!(
            MyModel,
            "SELECT * FROM my_models WHERE id = ?",
            id
        )
        .fetch_optional(&self.pool)
        .await?;

        Ok(result)
    }
}
```

#### Step 3: Add Migration
```rust
// core_lib/src/database/migrations.rs
// Add to get_migrations() method:
Migration {
    version: 7,
    name: "create_my_models_table".to_string(),
    checksum: "my_models_v1".to_string(),
    sql_statements: vec![
        r#"
        CREATE TABLE my_models (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            description TEXT,
            created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
        )
        "#.to_string(),
        r#"
        CREATE INDEX idx_my_models_name ON my_models(name)
        "#.to_string(),
    ],
},
```

#### Step 4: Create Handler
```rust
// core_lib/src/handlers/my_model.rs
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use crate::{
    models::{MyModel, CreateMyModelRequest, ApiResponse},
    AppState, error::Result,
};

pub async fn create_my_model(
    State(state): State<AppState>,
    Json(payload): Json<CreateMyModelRequest>,
) -> Result<impl IntoResponse> {
    // Validation would go here
    
    let model = state.my_model_service.create(
        payload.name,
        payload.description,
    ).await?;

    Ok((
        StatusCode::CREATED,
        Json(ApiResponse::success(model))
    ))
}

pub async fn get_my_model(
    State(state): State<AppState>,
    Path(id): Path<u64>,
) -> Result<impl IntoResponse> {
    let model = state.my_model_service.get_by_id(id).await?;
    
    match model {
        Some(model) => Ok(Json(ApiResponse::success(model))),
        None => Err(AppError::NotFound("Model not found".to_string())),
    }
}
```

#### Step 5: Add Routes
```rust
// core_lib/src/handlers/routes.rs
// Add to create_routes():
.route("/api/my-models", get(my_model::list_my_models).post(my_model::create_my_model))
.route("/api/my-models/:id", get(my_model::get_my_model).put(my_model::update_my_model))
```

### 2. Adding Middleware

```rust
// core_lib/src/middleware/my_middleware.rs
use axum::{
    extract::Request,
    middleware::Next,
    response::Response,
    http::StatusCode,
};

pub async fn my_middleware(
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    // Pre-processing
    println!("Before request: {}", request.uri());
    
    // Call next middleware/handler
    let response = next.run(request).await;
    
    // Post-processing
    println!("After request, status: {}", response.status());
    
    Ok(response)
}

// Add to app creation in lib.rs:
router = router.layer(axum::middleware::from_fn(
    middleware::my_middleware::my_middleware
));
```

### 3. Adding Validation

```rust
// core_lib/src/validation/my_validator.rs
use crate::validation::{ValidationResult, ValidationContext, ContextValidatable};

impl ContextValidatable for CreateMyModelRequest {
    fn validate_with_context(&self, context: &ValidationContext) -> ValidationResult {
        let mut result = ValidationResult::success();
        
        // Name validation
        if self.name.is_empty() {
            result.add_error("name", "Name cannot be empty");
        }
        
        if self.name.len() > 100 {
            result.add_error("name", "Name cannot exceed 100 characters");
        }
        
        // Description validation
        if let Some(ref desc) = self.description {
            if desc.len() > 1000 {
                result.add_error("description", "Description cannot exceed 1000 characters");
            }
        }
        
        result
    }
}
```

## Testing

### Unit Tests
```rust
// core_lib/src/models/my_model.rs
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_my_model_creation() {
        let model = MyModel {
            id: 1,
            name: "Test Model".to_string(),
            description: Some("Test description".to_string()),
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        };

        assert_eq!(model.name, "Test Model");
        assert!(model.description.is_some());
    }
}
```

### Integration Tests
```rust
// core_lib/tests/my_model_integration_test.rs
use core_lib::{create_app, AppState};
use axum_test::TestServer;
use serde_json::json;

#[tokio::test]
async fn test_create_my_model() {
    let app_state = AppState::default();
    let app = create_app(app_state);
    let server = TestServer::new(app).unwrap();

    let response = server
        .post("/api/my-models")
        .json(&json!({
            "name": "Test Model",
            "description": "Test description"
        }))
        .await;

    response.assert_status_created();
    
    let body: serde_json::Value = response.json();
    assert_eq!(body["success"], true);
    assert_eq!(body["data"]["name"], "Test Model");
}
```

### API Testing
```bash
# Add to scripts/test_api.sh
run_test "Create My Model" \
    "curl -s -X POST '$BASE_URL/api/my-models' -H 'Content-Type: application/json' -d '{\"name\": \"Test Model\", \"description\": \"Test description\"}'" \
    "success" \
    "Should create new model"
```

## Database Development

### Adding Migrations
1. **Increment version number** in `migrations.rs`
2. **Add migration struct** with SQL statements
3. **Test migration** with fresh database
4. **Add rollback plan** (manual for SQLite)

### Database Testing
```rust
// Use in-memory database for tests
#[tokio::test]
async fn test_with_database() {
    let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
    
    // Run migrations
    crate::database::run_migrations(pool.clone()).await.unwrap();
    
    // Test repository
    let repo = MyModelRepository::new(pool);
    let model = repo.create("Test".to_string(), None).await.unwrap();
    
    assert_eq!(model.name, "Test");
}
```

## WebSocket Development

### Adding New Message Types
```rust
// core_lib/src/websocket/messages.rs
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum WebSocketEvent {
    // Existing events...
    MyModelCreated(MyModel),
    MyModelUpdated(MyModel),
    MyModelDeleted(u64),
}
```

### Broadcasting Events
```rust
// In your handler
if let Some(ws_manager) = &state.websocket_manager {
    let event = WebSocketEvent::MyModelCreated(model.clone());
    ws_manager.broadcast(event).await;
}
```

## Error Handling

### Custom Error Types
```rust
// core_lib/src/error.rs
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    // Existing errors...
    
    #[error("My model error: {0}")]
    MyModelError(String),
    
    #[error("Validation failed: {0}")]
    ValidationError(String),
}
```

### Error Conversion
```rust
impl From<MyCustomError> for AppError {
    fn from(err: MyCustomError) -> Self {
        AppError::MyModelError(err.to_string())
    }
}
```

## Performance Optimization

### Caching
```rust
// Add caching to service
pub async fn get_my_model_cached(&self, id: u64) -> Result<MyModel> {
    let cache_key = format!("my_model:{}", id);
    
    if let Some(cached) = self.cache.get(&cache_key) {
        return Ok(cached);
    }
    
    let model = self.repository.get_by_id(id).await?;
    self.cache.set(cache_key, model.clone(), Duration::from_secs(3600));
    
    Ok(model)
}
```

### Database Optimization
```rust
// Use prepared statements
let stmt = sqlx::query!(
    "SELECT * FROM my_models WHERE name LIKE ? LIMIT ?",
    format!("%{}%", search_term),
    limit
);
```

## Code Style and Standards

### Formatting
```bash
# Format code
cargo fmt

# Check formatting
cargo fmt -- --check

# Lint code
cargo clippy

# Lint with all features
cargo clippy --all-features -- -D warnings
```

### Code Style Guidelines
1. **Use descriptive names** for functions and variables
2. **Add documentation** for public APIs
3. **Handle errors explicitly** - avoid unwrap() in production code
4. **Use type annotations** when clarity is needed
5. **Follow Rust naming conventions** (snake_case, PascalCase)

### Documentation
```rust
/// Creates a new MyModel instance
/// 
/// # Arguments
/// 
/// * `name` - The name of the model
/// * `description` - Optional description
/// 
/// # Returns
/// 
/// Returns a Result containing the created MyModel or an error
/// 
/// # Examples
/// 
/// ```
/// let model = create_my_model("Test".to_string(), None).await?;
/// ```
pub async fn create_my_model(
    name: String, 
    description: Option<String>
) -> Result<MyModel> {
    // Implementation
}
```

## Debugging

### Logging
```rust
use tracing::{info, warn, error, debug};

pub async fn my_function() -> Result<()> {
    debug!("Starting my_function");
    
    match some_operation().await {
        Ok(result) => {
            info!("Operation successful: {:?}", result);
            Ok(())
        }
        Err(e) => {
            error!("Operation failed: {}", e);
            Err(e.into())
        }
    }
}
```

### Debug Configuration
```bash
# Enable debug logging
RUST_LOG=debug cargo run --bin server

# Enable trace logging for specific module
RUST_LOG=core_lib::my_module=trace cargo run --bin server

# JSON logging format
LOG_FORMAT=json RUST_LOG=info cargo run --bin server
```

### Debugging Tools
```bash
# Memory debugging with Valgrind
cargo build
valgrind --tool=memcheck ./target/debug/server

# Performance profiling
cargo install flamegraph
cargo flamegraph --bin server

# Database debugging
sqlite3 data/dev.db
.schema
.tables
SELECT * FROM my_models;
```

## Contributing Guidelines

### Pull Request Process
1. **Fork the repository**
2. **Create feature branch** from main
3. **Write tests** for new functionality
4. **Update documentation** if needed
5. **Run all tests** and ensure they pass
6. **Submit pull request** with clear description

### Commit Messages
```
feat: add new MyModel API endpoints

- Add create, read, update, delete operations
- Include validation and error handling
- Add integration tests
- Update API documentation

Closes #123
```

### Branch Naming
- `feat/feature-name` - New features
- `fix/bug-description` - Bug fixes
- `docs/update-readme` - Documentation updates
- `refactor/module-name` - Code refactoring

### Code Review Checklist
- [ ] Code follows style guidelines
- [ ] Tests are included and passing
- [ ] Documentation is updated
- [ ] Error handling is appropriate
- [ ] Performance impact is considered
- [ ] Security implications are reviewed

## Development Tools

### Recommended Extensions (VS Code)
- **rust-analyzer** - Rust language support
- **CodeLLDB** - Debugging support
- **Better TOML** - TOML file support
- **REST Client** - API testing

### Useful Cargo Commands
```bash
# Check for unused dependencies
cargo machete

# Security audit
cargo audit

# Generate documentation
cargo doc --open

# Run specific test
cargo test test_name

# Run tests with output
cargo test -- --nocapture

# Check for outdated dependencies
cargo outdated
```

### Development Scripts
```bash
# scripts/dev-setup.sh
#!/bin/bash
echo "Setting up development environment..."

# Install required tools
cargo install cargo-watch cargo-audit cargo-outdated

# Create development database
mkdir -p data
sqlite3 data/dev.db < schema.sql

# Set up git hooks
cp scripts/pre-commit .git/hooks/
chmod +x .git/hooks/pre-commit

echo "Development environment ready!"
```

## Troubleshooting Development Issues

### Common Issues

#### Compilation Errors
```bash
# Clean build artifacts
cargo clean

# Update dependencies
cargo update

# Check for conflicting versions
cargo tree
```

#### Database Issues
```bash
# Reset development database
rm data/dev.db
cargo run --bin server  # Will recreate with migrations
```

#### Port Already in Use
```bash
# Find process using port 3000
lsof -i :3000
kill -9 <PID>

# Or use different port
APP_SERVER_PORT=3001 cargo run --bin server
```

#### WebSocket Connection Issues
```bash
# Test WebSocket endpoint
curl -i -N -H "Connection: Upgrade" \
     -H "Upgrade: websocket" \
     -H "Sec-WebSocket-Key: test" \
     -H "Sec-WebSocket-Version: 13" \
     http://localhost:3000/ws
```

### Getting Help
1. **Check documentation** in `docs/` directory
2. **Search existing issues** on GitHub
3. **Run tests** to isolate the problem
4. **Enable debug logging** for more information
5. **Create minimal reproduction** case