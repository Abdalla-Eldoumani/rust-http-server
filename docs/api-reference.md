# API Reference

Complete reference for all HTTP endpoints, request/response formats, and authentication requirements.

## Base URL
```
http://localhost:3000
```

## Authentication

Most endpoints support optional authentication. Protected endpoints require a JWT token in the Authorization header:

```http
Authorization: Bearer <jwt_token>
```

### Getting a Token
```http
POST /auth/login
Content-Type: application/json

{
  "username_or_email": "user@example.com",
  "password": "your_password"
}
```

**Response:**
```json
{
  "success": true,
  "access_token": "eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9...",
  "refresh_token": "refresh_token_here",
  "expires_in": 86400,
  "user": {
    "id": 1,
    "username": "user",
    "email": "user@example.com",
    "role": "User"
  }
}
```

## Core Endpoints

### Server Information
```http
GET /
```
Returns server information, version, and available endpoints.

### Health Check
```http
GET /health
```
Returns health status of all system components.

**Response:**
```json
{
  "status": "Healthy",
  "timestamp": "2025-08-02T18:00:00Z",
  "components": {
    "database": "Healthy",
    "cache": "Healthy",
    "websocket": "Healthy"
  }
}
```

## Items API

### List Items
```http
GET /api/v1/items?page=1&page_size=50
```

**Query Parameters:**
- `page` (optional): Page number (default: 1)
- `page_size` (optional): Items per page (default: 50, max: 100)
- `include_files` (optional): Include associated files

**Response:**
```json
{
  "success": true,
  "data": {
    "items": [
      {
        "id": 1,
        "name": "Sample Item",
        "description": "Item description",
        "tags": ["tag1", "tag2"],
        "metadata": {},
        "created_at": "2025-08-02T18:00:00Z",
        "updated_at": "2025-08-02T18:00:00Z",
        "created_by": 1
      }
    ],
    "count": 1,
    "page": 1,
    "page_size": 50,
    "source": "database"
  }
}
```

### Create Item
```http
POST /api/v1/items
Content-Type: application/json

{
  "name": "New Item",
  "description": "Item description",
  "tags": ["tag1", "tag2"],
  "metadata": {"key": "value"}
}
```

**Response:**
```json
{
  "success": true,
  "data": {
    "id": 2,
    "name": "New Item",
    "description": "Item description",
    "tags": ["tag1", "tag2"],
    "metadata": {"key": "value"},
    "created_at": "2025-08-02T18:00:00Z",
    "updated_at": "2025-08-02T18:00:00Z",
    "created_by": 1
  }
}
```

### Get Item
```http
GET /api/v1/items/{id}
```

### Update Item
```http
PUT /api/v1/items/{id}
Content-Type: application/json

{
  "name": "Updated Item",
  "description": "Updated description",
  "tags": ["new_tag"],
  "metadata": {"updated": true}
}
```

### Partial Update
```http
PATCH /api/v1/items/{id}
Content-Type: application/json

{
  "description": "Only updating description"
}
```

### Delete Item
```http
DELETE /api/v1/items/{id}
```

## Search API

### Basic Search
```http
GET /api/items/search?q=search_term
```

### Advanced Search
```http
GET /api/items/search?q=term&tags=tag1,tag2&sort_by=name&sort_order=asc&limit=20&offset=0
```

**Query Parameters:**
- `q`: Search text (searches name and description)
- `tags`: Comma-separated tags to filter by
- `created_after`: ISO 8601 date filter
- `created_before`: ISO 8601 date filter
- `sort_by`: Field to sort by (name, created_at, updated_at, relevance)
- `sort_order`: Sort direction (asc, desc)
- `fuzzy`: Enable fuzzy matching (true/false)
- `limit`: Maximum results (default: 50, max: 100)
- `offset`: Results offset for pagination

**Response:**
```json
{
  "success": true,
  "data": {
    "items": [
      {
        "item": { /* item object */ },
        "matched_fields": ["name", "description"],
        "relevance_score": 0.95
      }
    ],
    "total_count": 1,
    "offset": 0,
    "limit": 50,
    "has_more": false,
    "query": {
      "text": "search_term",
      "tags": ["tag1"],
      "sort_by": "relevance",
      "fuzzy": false
    }
  }
}
```

## Export API

### Export Items
```http
GET /api/items/export?format=json&limit=1000
```

**Query Parameters:**
- `format`: Export format (json, csv, yaml)
- `limit`: Maximum items to export
- `tags`: Filter by tags

**Formats:**
- **JSON**: Returns structured JSON array
- **CSV**: Returns CSV with headers
- **YAML**: Returns YAML format

## Authentication API

### Register User
```http
POST /auth/register
Content-Type: application/json

{
  "username": "newuser",
  "email": "user@example.com",
  "password": "SecurePassword123!",
  "password_confirmation": "SecurePassword123!"
}
```

### Login
```http
POST /auth/login
Content-Type: application/json

{
  "username_or_email": "user@example.com",
  "password": "SecurePassword123!"
}
```

### Refresh Token
```http
POST /auth/refresh
Content-Type: application/json

{
  "refresh_token": "refresh_token_here"
}
```

### Get Current User
```http
GET /auth/me
Authorization: Bearer <token>
```

### Logout
```http
POST /auth/logout
Authorization: Bearer <token>
```

## File Management API

### Upload File
```http
POST /api/files/upload
Content-Type: multipart/form-data
Authorization: Bearer <token>

file: <file_data>
description: "File description"
```

**Response:**
```json
{
  "success": true,
  "data": {
    "id": "file_uuid",
    "filename": "document.pdf",
    "original_filename": "document.pdf",
    "content_type": "application/pdf",
    "size": 1024,
    "uploaded_by": 1,
    "created_at": "2025-08-02T18:00:00Z"
  }
}
```

### List Files
```http
GET /api/files
```

### Get File Info
```http
GET /api/files/{id}/info
```

### Serve File
```http
GET /api/files/{id}/serve
```

### Download File
```http
GET /api/files/{id}/download
```

### Delete File
```http
DELETE /api/files/{id}
Authorization: Bearer <token>
```

### Associate File with Item
```http
POST /api/files/{id}/associate
Content-Type: application/json
Authorization: Bearer <token>

{
  "item_id": 1
}
```

## Background Jobs API

### Create Job
```http
POST /api/jobs
Content-Type: application/json
Authorization: Bearer <token>

{
  "job_type": "BulkExport",
  "payload": {
    "format": "json",
    "limit": 1000
  },
  "priority": "normal"
}
```

### List Jobs
```http
GET /api/jobs?status=pending&limit=20
```

### Get Job Status
```http
GET /api/jobs/{id}/status
```

### Get Job Details
```http
GET /api/jobs/{id}
```

### Cancel Job
```http
DELETE /api/jobs/{id}/cancel
Authorization: Bearer <token>
```

### Retry Job
```http
POST /api/jobs/{id}/retry
Authorization: Bearer <token>
```

## Cache Management API

### Cache Statistics
```http
GET /api/cache/stats
```

### Cache Health
```http
GET /api/cache/health
```

### Clear Cache
```http
POST /api/cache/clear
```

### Invalidate Cache Pattern
```http
POST /api/cache/invalidate
Content-Type: application/json

{
  "pattern": "items:*"
}
```

## Monitoring API

### System Metrics
```http
GET /api/metrics
```

**Response:**
```json
{
  "success": true,
  "data": {
    "total_requests": 1000,
    "error_rate": 2.5,
    "average_response_time_ms": 45,
    "requests_per_second": 15.2,
    "uptime_seconds": 86400,
    "memory_usage_mb": 128,
    "cpu_usage_percent": 25.5,
    "requests_by_method": {
      "GET": 800,
      "POST": 150,
      "PUT": 30,
      "DELETE": 20
    },
    "requests_by_endpoint": [
      {
        "endpoint": "/api/v1/items",
        "count": 500,
        "percentage": 50.0
      }
    ],
    "last_hour_response_times": [
      {
        "timestamp": "2025-08-02T17:00:00Z",
        "duration_ms": 42
      }
    ]
  }
}
```

### System Health
```http
GET /health/{component}
```

Components: `database`, `cache`, `websocket`, `jobs`

## Error Responses

All endpoints return consistent error responses:

```json
{
  "success": false,
  "error": "Error message",
  "details": "Detailed error information",
  "code": "ERROR_CODE",
  "timestamp": "2025-08-02T18:00:00Z"
}
```

**Common HTTP Status Codes:**
- `200` - Success
- `201` - Created
- `204` - No Content
- `400` - Bad Request
- `401` - Unauthorized
- `403` - Forbidden
- `404` - Not Found
- `422` - Validation Error
- `429` - Rate Limited
- `500` - Internal Server Error

## Rate Limiting

Default limits:
- **Anonymous users**: 60 requests/minute
- **Authenticated users**: 100 requests/minute
- **Admin users**: 200 requests/minute

Rate limit headers are included in responses:
```http
X-RateLimit-Limit: 60
X-RateLimit-Remaining: 45
X-RateLimit-Reset: 1625097600
```

## API Versioning

The API supports multiple versions:
- `/api/v1/` - Version 1 (stable)
- `/api/v2/` - Version 2 (enhanced features)
- `/api/` - Defaults to v1

Version 2 includes additional metadata and enhanced response formats.