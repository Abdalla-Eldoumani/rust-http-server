# API reference

The server listens on `http://127.0.0.1:3000` unless the [configuration](configuration.md) says otherwise. `GET /` lists the main routes.

## Who can call what

Every route is in one of three groups, and `core_lib/src/handlers/routes.rs` is written in the same order.

Anyone can call these:

| Method and path | What it does |
|---|---|
| `GET /api/items`, `/api/items/{id}`, `/api/items/search` | Read items |
| `GET /api/stats`, `/api/metrics` | Count items and requests |
| `GET /health`, `/health/{component}`, `/ready`, `/live`, `/health/fast` | Health checks |
| `POST /auth/register`, `/auth/login`, `/auth/refresh` | Accounts, see [authentication.md](authentication.md) |
| `GET /ws` | WebSocket, see [websocket.md](websocket.md) |
| `GET /dashboard`, `/websocket-test` | The two pages |

These need an access token in `Authorization: Bearer <token>`:

| Method and path | What it does |
|---|---|
| `POST /api/items` | Create an item |
| `GET /api/items/export` | Download every item |
| `POST /api/files/upload`, and everything else under `/api/files` | Your own files |
| `GET /auth/me`, `/auth/users/{id}`, `POST /auth/logout` | Your own account |

These need the token of an admin, who can also see everybody's files and accounts:

| Method and path | What it does |
|---|---|
| `PUT`, `PATCH`, `DELETE /api/items/{id}` | Change or delete an item |
| Everything under `/api/jobs` and `/api/cache` | Exports in the background, and the response cache |
| `GET /api/system/metrics`, `/api/system/alerts` | CPU, memory and disks of the machine |

The item routes exist under `/api/v1/items` too, which is the same thing, and under `/api/v2/items`, where a single item comes back as `{"api_version": "2.0", "item": {...}}` and a list has `api_version` in it.

## Answers

Item, job, health and metrics routes wrap their result:

```json
{"success": true, "data": { ... }}
```

The account, file and cache routes return their object without the wrapper.

Every error has the same shape:

```json
{"error": "There's no item 999", "status": 404}
```

| Status | When |
|---|---|
| 400 | A field, a query parameter or the JSON itself isn't right. The message names it. A parameter the route doesn't know is an error too |
| 401 | The token is missing, wrong, expired or signed out |
| 403 | The token is good and the account isn't an admin |
| 404 | It doesn't exist, or it's somebody else's file or account |
| 405 | The route doesn't take that method |
| 408 | The request took longer than 30 seconds |
| 409 | The job is in the wrong state for that |
| 413 | The body is over 1 MB |
| 415 | The body isn't JSON, or a form for an upload |
| 429 | Over a limit. `Retry-After` says how many seconds to wait |
| 431 | The headers are over 16 KB. This one has no JSON in it, because it never gets as far as a route |
| 500 | Something broke here. The message doesn't say what, the log does |

Every answer has an `x-request-id`, which is also on its line in the log, and an `x-response-time`.

## Items

```json
{
  "id": 3,
  "name": "Lamp",
  "description": "Brass",
  "created_at": "2026-12-25T19:34:57.664949152Z",
  "updated_at": "2026-12-25T19:34:57.664949152Z",
  "tags": ["desk"],
  "metadata": {"watts": 9}
}
```

`name` is 1 to 255 characters and the only field that has to be there. `description` goes up to 2,000 characters, `tags` to 50 tags of 50 characters each, and `metadata` is any JSON object up to 10,000 bytes.

`GET /api/items` returns the newest first. `page` starts at 1, and `page_size` goes from 1 to 100 with a default of 50.

`PUT` replaces the whole item. `PATCH` changes the fields it is sent and leaves the rest, and `null` clears a description or metadata.

### Search

`GET /api/items/search` looks in names and descriptions with SQLite's full-text index.

| Parameter | Meaning |
|---|---|
| `q` | Every word has to be there. `wi-fi` and `C++` are ordinary words |
| `tags` | Separated by commas. An item with any of them matches |
| `created_after`, `created_before`, `updated_after`, `updated_before` | Times like `2026-01-01T00:00:00Z` |
| `sort_by` | `relevance`, `name`, `created_at` or `updated_at`. The default is relevance with a `q` and `created_at` without one |
| `sort_order` | `asc` or `desc`, which is the default |
| `min_relevance` | Leaves out weaker matches. Needs a `q` |
| `limit`, `offset` | 50 at first, 100 at most |

Each entry in `items` is `{item, matched_fields, relevance_score}`, where a higher score is a better match. `total_count` and `has_more` are for paging.

### Export

`GET /api/items/export?format=json|csv|yaml` sends every item as a file, the oldest first. The server reads the table 500 items after another while it sends, so the size of the table doesn't matter. In CSV, tags are joined with `;`, and a cell that starts with `=`, `+`, `-` or `@` gets a `'` in front so that a spreadsheet doesn't run it as a formula.

## Files

`POST /api/files/upload` takes a multipart form with a field called `file`, up to 1 MB, and an optional `?item_id=` to attach it to an item:

```bash
curl -H "Authorization: Bearer $TOKEN" -F file=@photo.png http://127.0.0.1:3000/api/files/upload
```

The name has to end in jpg, jpeg, png, gif, webp, pdf, zip, docx, xlsx, txt, csv, json or xml, and the contents have to match it. An account gets 100 MB.

| Method and path | What it does |
|---|---|
| `GET /api/files` | Your files as `{files, total, limit, offset}`. Takes `item_id`, `limit` and `offset` |
| `GET /api/files/{id}/info` | One file's record |
| `GET /api/files/{id}/serve` | The contents. Images, text and PDF can be shown in a page, the rest come as a download |
| `GET /api/files/{id}/download` | The contents as a download under the original name |
| `POST /api/files/{id}/associate` | `{"item_id": 3}` attaches it to an item, `null` detaches it |
| `GET /api/files/item/{id}` | Your files on that item |
| `DELETE /api/files/{id}` | Deletes it |

## Jobs

There is one kind of job, an export of every item to a file on the server:

```bash
curl -X POST -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"job_type": "BulkExport", "payload": {"format": "csv"}}' http://127.0.0.1:3000/api/jobs
```

The answer is the job, with its `id` and `status`. Two workers take jobs in the order they came. After each 500 items a worker writes to the database how far it got, and a job that was cut off by a restart carries on from there.

| Method and path | What it does |
|---|---|
| `GET /api/jobs` | Newest first. Takes `status`, `limit` and `offset` |
| `GET /api/jobs/{id}` | One job. `items` and `bytes` go up while it runs |
| `GET /api/jobs/{id}/download` | The file, once `status` is `Completed` |
| `DELETE /api/jobs/{id}/cancel` | Stops a job that hasn't finished |
| `GET /api/jobs/stats` | How many jobs are in each state |
| `POST /api/jobs/cleanup` | Deletes jobs that finished more than 30 days ago, and their files |

## Cache

Item reads without a token are kept in memory for up to 5 minutes, 1,000 answers and 16 MB at most, and any change to an item empties the whole cache. `x-cache` says `HIT` or `MISS`. Nothing else is ever kept.

`GET /api/cache/stats` has the counts. `POST /api/cache/clear` empties it, and `POST /api/cache/invalidate` with `{"pattern": "search"}` removes the entries whose URL contains the pattern.

## Health and metrics

`/ready` asks whether to send this server traffic: it runs a query and writes to both folders, and answers `503` when one of those fails. `/live` and `/health/fast` ask whether it's running at all. `/health` has the state of `database`, `uploads` and `exports`, one by one.

`/api/metrics` counts requests by route and method, with response times, the last 20 requests and the last 60 seconds. It never contains an address, a name or an id. The counts are in memory and start again with the server.
