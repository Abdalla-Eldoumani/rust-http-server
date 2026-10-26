# API Reference

The server listens on `http://127.0.0.1:3000` by default. `GET /` returns the app name, version, whether accounts and the WebSocket are enabled, and a map of the main routes.

## Conventions

### Response bodies

Most item, job, health and metrics routes wrap their result:

```json
{"success": true, "data": { ... }, "message": null}
```

The auth, file and cache routes return their object directly, without the wrapper. Each section below says which.

### Errors

Errors from every route have the same shape:

```json
{"error": "Item with id 999 not found", "status": 404}
```

| Status | When |
|---|---|
| 400 | Validation failure, bad JSON, bad path parameter, request rejected by the input security checks |
| 413 | Body larger than 1 MB |
| 415 | Body with an unsupported `Content-Type` |
| 401 | Missing, invalid or expired token on a route that needs one; wrong password |
| 403 | Token is valid but the user may not do this (for example, deleting another user's file) |
| 404 | No such item, file, job or health component |
| 429 | Rate limit reached (when enabled). This body differs: `error`, `message`, `retry_after`, `limit`, `remaining` and `limit_type`, plus `retry-after`, `x-ratelimit-limit` and `x-ratelimit-remaining` headers |
| 500 | Database, job or internal error. The message is generic; details go to the server log |

Validation messages embed the failing fields as a JSON string, for example `"Validation failed: {\"name\":[\"Name must be between 1 and 255 characters\"]}"`.

### Authentication

Send a token as `Authorization: Bearer <access_token>`. Only `/auth/me` and the file routes look at it. Every item, search, export, job, cache, health and metrics route works without a token, and an invalid token on those routes is ignored rather than rejected. See [authentication.md](authentication.md).

### Response cache

`GET` responses for requests without an `Authorization` header are cached in memory for 5 minutes, keyed by path and query string. The `x-cache` header says `HIT` or `MISS`. `/auth/` routes are never cached. Creating, updating or deleting an item clears the cached item and search responses.

### Headers on every response

`x-request-id` (a new UUID per request), `x-response-time` (milliseconds), `X-API-Version: 1.0` (also on v2 routes), and `Content-Security-Policy`, `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff`, `X-XSS-Protection` and `Referrer-Policy`.

### Request limits

A request with a body must have a `Content-Type` of `application/json`, `application/x-www-form-urlencoded` or `multipart/form-data`, or it gets `415` (`400` if the header is missing). A `Content-Length` over 1 MB (1,048,576 bytes) gets `413`. This applies to file uploads too.

## Items

An item:

```json
{
  "id": 3,
  "name": "First item",
  "description": "hello world",
  "created_at": "2026-10-26T18:43:11.055907853Z",
  "updated_at": "2026-10-26T18:43:11.055907853Z",
  "tags": ["a", "b"],
  "metadata": {"k": "v"}
}
```

The same routes exist under `/api/items`, `/api/v1/items` and `/api/v2/items`. A new database starts with two sample items.

| Method and path | Body or query | Returns |
|---|---|---|
| `GET /api/items` | `page` (default 1), `page_size` (1 to 1000, default 50) | Wrapped `{items, count, page, page_size, offset, source}`. `count` is the number of items on this page. `source` is `database` or `memory` |
| `POST /api/items` | `name` (1 to 255 characters, required), `description`, `tags` (array), `metadata` (object) | `201` with the wrapped item |
| `GET /api/items/{id}` | | Wrapped item |
| `PUT /api/items/{id}` | Same fields as create | Wrapped item |
| `PATCH /api/items/{id}` | Any subset of the fields | Wrapped item |
| `DELETE /api/items/{id}` | | `204`, no body |

`GET /api/items` also accepts `sort_by`, `sort_order`, `tags` and `search`, but only validates them; the list is always newest first. Use search for filtering.

Under `/api/v2/items` the list response adds `api_version`, `enhanced_features` and `include_files`, and single-item responses nest the item: `{"api_version": "2.0", "enhanced_features": true, "item": {...}}`.

Item changes are pushed to WebSocket clients (see [websocket.md](websocket.md)).

### Search

`GET /api/items/search` uses an SQLite FTS5 index over name, description and tags.

| Query | Meaning |
|---|---|
| `q` | Full-text query, up to 500 characters |
| `tags` | Comma-separated; items that have any of these tags |
| `created_after`, `created_before`, `updated_after`, `updated_before` | RFC 3339 timestamps, for example `2026-01-01T00:00:00Z` |
| `sort_by` | `name`, `created_at` (default), `updated_at` or `relevance` |
| `sort_order` | `asc` or `desc` (default) |
| `fuzzy` | `true` or `false` |
| `min_relevance` | Minimum relevance score |
| `limit` | Default 50, at most 100 |
| `offset` | Default 0 |

Returns wrapped `{items, total_count, offset, limit, has_more, query}`, where each entry is `{item, matched_fields, relevance_score}`. The relevance score comes from FTS5 ranking, so lower (more negative) means a better match.

Input that looks like SQL injection (quotes, comment markers and similar) is rejected with `400`.

### Export

`GET /api/items/export?format=json|csv|yaml` returns every item as a file download (`Content-Disposition: attachment; filename="items_export.<ext>"`), not wrapped. JSON is a pretty-printed array; CSV has the columns `id,name,description,tags,created_at,updated_at` with tags joined by `;`. The `tags` and `search` query parameters are validated but do not filter the export.

## Accounts

`POST /auth/register`, `POST /auth/login`, `POST /auth/refresh`, `POST /auth/logout`, `GET /auth/me` and `GET /auth/users/{id}`. Request and response bodies are in [authentication.md](authentication.md). These routes are not wrapped. They need the database; on the in-memory fallback they return `500`.

## Files

Files are stored under `uploads/` in the working directory. Responses are not wrapped. A file record:

```json
{
  "id": "83714989-8495-4f94-9a55-0ea458122207",
  "filename": "83714989-8495-4f94-9a55-0ea458122207.txt",
  "original_filename": "note.txt",
  "content_type": "text/plain",
  "size": 11,
  "created_at": "2026-10-26T18:44:09.209937074+00:00",
  "item_id": null
}
```

| Method and path | Notes |
|---|---|
| `POST /api/files/upload` | Multipart with a `file` field. Optional `?item_id=` attaches it to an item. Requires a token: without one the insert fails and the response is `500 Database error` |
| `GET /api/files` | `{files, total, limit, offset}` |
| `GET /api/files/{id}/info` | The file record |
| `GET /api/files/{id}/serve` | The file contents with its content type |
| `GET /api/files/{id}/download` | The contents as an attachment with the original filename |
| `DELETE /api/files/{id}` | `204`. The uploader or an admin only; `401` without a token, `403` for another user |
| `POST /api/files/{id}/associate` | Body `{"item_id": 3}`, or `null` to detach. Same ownership rule as delete |
| `GET /api/files/item/{id}` | Files attached to an item |

Uploads are limited to 1 MB in practice, because every request body over 1 MB is rejected with `413` before the upload code (which allows 10 MB) runs. They are also limited to a fixed list of types: JPEG, PNG, GIF, WebP and SVG images, PDF, plain text, CSV, JSON, XML, Word, Excel and PowerPoint (OpenXML formats), ZIP, tar and gzip. The first bytes are checked against the declared type. The `[files]` config keys do not change these limits.

## Jobs

Jobs are stored in SQLite and run by two workers started at boot. The job types are placeholders: each one waits a fixed time and returns a made-up result. For example, `BulkImport` does not create any items and `BulkExport` reports 100 exported items and a file path that is never written.

| Type | Required payload field | Wait |
|---|---|---|
| `BulkImport` | `data` (array) | 100 ms per entry |
| `BulkExport` | none (`format` optional) | 2 s |
| `DataMigration` | `migration_type` | 5 s |
| `FileProcessing` | `file_id` | 3 s |
| `EmailNotification` | `recipient` | 0.5 s, sends nothing |
| `ReportGeneration` | `report_type` | 4 s |

A job whose payload is missing its required field is marked `Failed`. Failed jobs are not retried automatically; `POST /api/jobs/{id}/retry` requeues one until `max_retries` is used up.

| Method and path | Notes |
|---|---|
| `POST /api/jobs` | Body `{"job_type": "BulkExport", "payload": {...}, "priority": "Normal", "max_retries": 3}`. `priority` is `Low`, `Normal` (default), `High` or `Critical`. Returns `201` with wrapped `{job_id, status, message}` |
| `POST /api/jobs/bulk-import` | The body becomes the payload of a `High` priority `BulkImport` job |
| `POST /api/jobs/bulk-export` | The same for `BulkExport` |
| `GET /api/jobs` | Query `status` (`pending`, `running`, `completed`, `failed`, `cancelled`, `retrying`), `job_type` (snake case, for example `bulk_export`), `limit`, `offset` |
| `GET /api/jobs/{id}` | Full job including payload, result and timestamps |
| `GET /api/jobs/{id}/status` | Same record |
| `GET /api/jobs/stats` | Counts by status and `active_workers` |
| `DELETE /api/jobs/{id}/cancel` | Cancel a job that is pending or retrying. Running and finished jobs cannot be cancelled |
| `POST /api/jobs/{id}/retry` | Requeue a failed job while it has retries left |
| `POST /api/jobs/cleanup` | Delete jobs completed more than 30 days ago; returns `deleted_count` |

Wrapped responses. Job status changes are pushed to WebSocket clients.

## Cache

Not wrapped.

| Method and path | Returns |
|---|---|
| `GET /api/cache/stats` | Hits, misses, hit rate, current and maximum size |
| `GET /api/cache/health` | The same numbers with a `healthy` flag and utilization |
| `POST /api/cache/clear` | Empties the cache; returns `entries_removed` |
| `POST /api/cache/invalidate` | Body `{"pattern": "items"}`; removes entries whose key contains the pattern |

## Health and metrics

| Method and path | Returns |
|---|---|
| `GET /health/fast` | `{"status":"ok"}`, bypassing all middleware |
| `GET /health` | Wrapped `{overall_status, components, timestamp, uptime_seconds, version}` |
| `GET /health/{component}` | One component: `database`, `filesystem`, `memory_store`, `job_queue`, `websocket_manager`, `cache_manager` or `auth_service`. `404` for anything else |
| `GET /ready`, `GET /live` | Wrapped `{status, timestamp}` |
| `GET /api/stats` | Wrapped `{total_items, source}` |
| `GET /api/metrics` | Request counts by method and endpoint, success and failure counts, response times |
| `GET /api/system/metrics`, `/api/performance/metrics`, `/api/system/alerts`, `/api/health/history` | CPU, memory and request-time figures collected in process |

Metrics are kept in memory and reset when the server restarts. There is no Prometheus endpoint.

## Other routes

- `GET /ws`: WebSocket. See [websocket.md](websocket.md).
- `GET /dashboard`, `GET /test`, `GET /websocket-test`: HTML pages served from the binary.
- `POST /api/form`: takes `name`, `email` and `message` as form fields or JSON and stores them as an item tagged `form-submission`.
- `HEAD /api/head`, `OPTIONS /api/options`: method examples.
