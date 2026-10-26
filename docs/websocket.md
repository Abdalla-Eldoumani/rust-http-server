# WebSocket

`GET /ws` upgrades to a WebSocket that pushes item, job and metrics events as JSON text frames. Every connected client gets every event; there are no channels or subscriptions.

## Connecting

```
ws://localhost:3000/ws
ws://localhost:3000/ws?token=<access_token>
```

The token is optional. When one is given and the database is enabled, the server validates it after the upgrade and closes the connection if it is invalid. A valid token only records the user id on the connection; it does not change which events the client receives. On the in-memory fallback, tokens are ignored.

The server sends a `Connected` message first:

```json
{"type":"Connected","data":{"connection_id":"804c3314-5e98-4f35-9cc9-9e8cc7dc661b"}}
```

## Message format

Every message has a `type`, and most have a `data` field:

| `type` | Sent when | `data` |
|---|---|---|
| `Connected` | On connect | `{connection_id}` |
| `Pong` | In reply to a client `Ping` | none |
| `ItemCreated` | An item is created through `/api/items`, `/api/v1`, `/api/v2` or `/api/form` | The item |
| `ItemUpdated` | An item is replaced or patched | The item |
| `ItemDeleted` | An item is deleted | `{id}` |
| `JobStarted`, `JobCompleted`, `JobFailed` | A worker picks up, finishes or fails a job | The job |
| `JobCancelled`, `JobRetrying` | A job is cancelled or requeued through the API | The job |
| `MetricsUpdate` | Every 5 seconds while at least one client is connected | Request counts by method and endpoint, response times, error rate and uptime, the same snapshot `GET /api/metrics` starts from |
| `Error` | See below | `{message}` |

Example:

```json
{"type":"ItemCreated","data":{"id":5,"name":"ws test","description":null,"created_at":"2026-10-26T18:46:29.088122187Z","updated_at":"2026-10-26T18:46:29.088122187Z","tags":[],"metadata":{}}}
```

Deleting a file or attaching it to an item also broadcasts an event, but in a shape the message type does not recognise, so clients receive it as an `Error` message whose text starts with `Unknown custom event:`.

## Messages from the client

The only message the server acts on is:

```json
{"type":"Ping"}
```

It answers with `{"type":"Pong"}`. Other text, binary frames and unknown types are ignored. Protocol-level ping frames are answered by the WebSocket layer.

## Example client

```javascript
const ws = new WebSocket("ws://localhost:3000/ws");

ws.onmessage = (event) => {
  const msg = JSON.parse(event.data);
  if (msg.type === "ItemCreated") console.log("new item", msg.data);
  if (msg.type === "MetricsUpdate") console.log("requests so far", msg.data.total_requests);
};

// Keep the connection busy so idle proxies do not drop it.
setInterval(() => ws.send(JSON.stringify({ type: "Ping" })), 30000);
```

`GET /websocket-test` serves a page that connects to `/ws` and prints the messages it receives.

## Limits

The `[websocket]` keys in the config file are not used. There is no connection limit and no server-side heartbeat, and each client's outgoing messages queue in an unbounded channel. Behind a reverse proxy, forward the `Upgrade` and `Connection` headers and raise the proxy's read timeout, or send `Ping` messages as above (see [deployment.md](deployment.md)).
