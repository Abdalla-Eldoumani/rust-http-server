# WebSocket

`GET /ws` turns into a WebSocket that sends a message whenever something changes. `/websocket-test` is a page for trying it.

## Connecting

Without a token you get what anybody could read over HTTP anyway. With one you also hear about your own files, and an admin hears about everybody's files and the jobs.

A program sends the token in the `Authorization` header. A browser can't set headers on a WebSocket, so there it goes in as a second protocol:

```javascript
const ws = new WebSocket("ws://127.0.0.1:3000/ws", ["bearer", accessToken]);
```

A bad token is refused with `401` before the connection opens. A token in the URL is ignored, because URLs end up in logs.

## Messages

Each one has a `type`, and all but `Pong` have `data`.

| `type` | Sent to | `data` |
|---|---|---|
| `Connected` | You, first | `{connection_id}` |
| `ItemCreated`, `ItemUpdated` | Everyone | The item |
| `ItemDeleted` | Everyone | `{id}` |
| `MetricsUpdate` | Everyone, every 5 seconds | The same numbers as `GET /api/metrics` |
| `FileUploaded`, `FileAttached`, `FileDeleted` | The owner and admins | The file's record |
| `JobStarted`, `JobCompleted`, `JobFailed`, `JobCancelled` | Admins | The job |
| `Pong` | You | |

```json
{"type":"ItemDeleted","data":{"id":5}}
```

The only thing a client can say is `{"type":"Ping"}`, and the answer is `{"type":"Pong"}`. Anything else is ignored.

## When it closes

- The server pings every 30 seconds and hangs up after 65 seconds without a word. Browsers answer pings by themselves.
- A client that falls 64 messages behind is cut off.
- A message over 4 KB ends the connection.
- An address can have 20 open.
- It ends when the token expires or the account signs out. Get a new token and connect again.
