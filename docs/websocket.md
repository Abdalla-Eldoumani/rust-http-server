# WebSocket Guide

Real-time communication capabilities with authentication, event broadcasting, and connection management.

## Overview

The server provides WebSocket support for real-time communication with features including:

- **Authentication**: JWT-based WebSocket authentication
- **Event Broadcasting**: Automatic notifications for data changes
- **Connection Management**: Heartbeat monitoring and cleanup
- **Message Types**: Structured message protocol
- **Metrics Broadcasting**: Real-time system metrics updates

## Connection

### Basic Connection
```javascript
const ws = new WebSocket('ws://localhost:3000/ws');
```

### Authenticated Connection
```javascript
const token = 'your_jwt_token';
const ws = new WebSocket(`ws://localhost:3000/ws?token=${encodeURIComponent(token)}`);
```

### Connection Events
```javascript
ws.onopen = function(event) {
    console.log('WebSocket connected');
};

ws.onmessage = function(event) {
    const message = JSON.parse(event.data);
    console.log('Received:', message);
};

ws.onclose = function(event) {
    console.log('WebSocket closed:', event.code, event.reason);
};

ws.onerror = function(error) {
    console.error('WebSocket error:', error);
};
```

## Message Protocol

All WebSocket messages use a structured JSON format:

```json
{
  "type": "MessageType",
  "data": { /* message-specific data */ },
  "timestamp": "2025-08-02T18:00:00Z",
  "connection_id": "uuid-here"
}
```

## Message Types

### Client to Server Messages

#### Ping
```json
{
  "type": "Ping"
}
```

#### Custom Message
```json
{
  "type": "CustomMessage",
  "data": {
    "action": "subscribe",
    "channel": "items"
  }
}
```

### Server to Client Messages

#### Connection Established
```json
{
  "type": "Connected",
  "data": {
    "connection_id": "uuid-connection-id",
    "user_id": 1,
    "authenticated": true
  },
  "timestamp": "2025-08-02T18:00:00Z"
}
```

#### Pong Response
```json
{
  "type": "Pong",
  "timestamp": "2025-08-02T18:00:00Z"
}
```

#### Item Events
```json
{
  "type": "ItemCreated",
  "data": {
    "id": 1,
    "name": "New Item",
    "description": "Item description",
    "created_by": 1
  },
  "timestamp": "2025-08-02T18:00:00Z"
}
```

```json
{
  "type": "ItemUpdated",
  "data": {
    "id": 1,
    "name": "Updated Item",
    "updated_by": 1
  },
  "timestamp": "2025-08-02T18:00:00Z"
}
```

```json
{
  "type": "ItemDeleted",
  "data": {
    "id": 1,
    "deleted_by": 1
  },
  "timestamp": "2025-08-02T18:00:00Z"
}
```

#### Job Events
```json
{
  "type": "JobStarted",
  "data": {
    "id": "job-uuid",
    "job_type": "BulkExport",
    "status": "Running"
  },
  "timestamp": "2025-08-02T18:00:00Z"
}
```

```json
{
  "type": "JobCompleted",
  "data": {
    "id": "job-uuid",
    "job_type": "BulkExport",
    "status": "Completed",
    "result": { /* job result data */ }
  },
  "timestamp": "2025-08-02T18:00:00Z"
}
```

```json
{
  "type": "JobFailed",
  "data": {
    "id": "job-uuid",
    "job_type": "BulkExport",
    "status": "Failed",
    "error": "Error message"
  },
  "timestamp": "2025-08-02T18:00:00Z"
}
```

#### Metrics Updates
```json
{
  "type": "MetricsUpdate",
  "data": {
    "total_requests": 1000,
    "error_rate": 2.5,
    "average_response_time_ms": 45,
    "requests_per_second": 15.2,
    "active_connections": 25
  },
  "timestamp": "2025-08-02T18:00:00Z"
}
```

#### Error Messages
```json
{
  "type": "Error",
  "data": {
    "message": "Authentication failed",
    "code": "AUTH_ERROR"
  },
  "timestamp": "2025-08-02T18:00:00Z"
}
```

## JavaScript Client Example

### Complete WebSocket Client
```javascript
class WebSocketClient {
    constructor(url, token = null) {
        this.url = url;
        this.token = token;
        this.ws = null;
        this.reconnectAttempts = 0;
        this.maxReconnectAttempts = 5;
        this.reconnectDelay = 1000;
        this.heartbeatInterval = null;
    }

    connect() {
        const wsUrl = this.token 
            ? `${this.url}?token=${encodeURIComponent(this.token)}`
            : this.url;

        this.ws = new WebSocket(wsUrl);
        
        this.ws.onopen = (event) => {
            console.log('WebSocket connected');
            this.reconnectAttempts = 0;
            this.startHeartbeat();
            this.onConnected(event);
        };

        this.ws.onmessage = (event) => {
            try {
                const message = JSON.parse(event.data);
                this.handleMessage(message);
            } catch (error) {
                console.error('Failed to parse WebSocket message:', error);
            }
        };

        this.ws.onclose = (event) => {
            console.log('WebSocket closed:', event.code, event.reason);
            this.stopHeartbeat();
            this.onDisconnected(event);
            
            if (event.code !== 1000 && this.reconnectAttempts < this.maxReconnectAttempts) {
                this.reconnect();
            }
        };

        this.ws.onerror = (error) => {
            console.error('WebSocket error:', error);
            this.onError(error);
        };
    }

    disconnect() {
        if (this.ws) {
            this.ws.close(1000, 'Client disconnect');
        }
    }

    send(message) {
        if (this.ws && this.ws.readyState === WebSocket.OPEN) {
            this.ws.send(JSON.stringify(message));
            return true;
        }
        return false;
    }

    ping() {
        return this.send({ type: 'Ping' });
    }

    startHeartbeat() {
        this.heartbeatInterval = setInterval(() => {
            this.ping();
        }, 30000); // 30 seconds
    }

    stopHeartbeat() {
        if (this.heartbeatInterval) {
            clearInterval(this.heartbeatInterval);
            this.heartbeatInterval = null;
        }
    }

    reconnect() {
        this.reconnectAttempts++;
        const delay = this.reconnectDelay * Math.pow(2, this.reconnectAttempts - 1);
        
        console.log(`Reconnecting in ${delay}ms (attempt ${this.reconnectAttempts})`);
        
        setTimeout(() => {
            this.connect();
        }, delay);
    }

    handleMessage(message) {
        switch (message.type) {
            case 'Connected':
                this.onConnectionEstablished(message.data);
                break;
            case 'Pong':
                this.onPong(message);
                break;
            case 'ItemCreated':
                this.onItemCreated(message.data);
                break;
            case 'ItemUpdated':
                this.onItemUpdated(message.data);
                break;
            case 'ItemDeleted':
                this.onItemDeleted(message.data);
                break;
            case 'JobStarted':
                this.onJobStarted(message.data);
                break;
            case 'JobCompleted':
                this.onJobCompleted(message.data);
                break;
            case 'JobFailed':
                this.onJobFailed(message.data);
                break;
            case 'MetricsUpdate':
                this.onMetricsUpdate(message.data);
                break;
            case 'Error':
                this.onServerError(message.data);
                break;
            default:
                console.log('Unknown message type:', message.type);
        }
    }

    // Event handlers (override these)
    onConnected(event) {}
    onDisconnected(event) {}
    onError(error) {}
    onConnectionEstablished(data) {}
    onPong(message) {}
    onItemCreated(item) {}
    onItemUpdated(item) {}
    onItemDeleted(data) {}
    onJobStarted(job) {}
    onJobCompleted(job) {}
    onJobFailed(job) {}
    onMetricsUpdate(metrics) {}
    onServerError(error) {}
}

// Usage
const client = new WebSocketClient('ws://localhost:3000/ws', 'your_jwt_token');

client.onItemCreated = (item) => {
    console.log('New item created:', item);
    // Update UI
};

client.onMetricsUpdate = (metrics) => {
    console.log('Metrics update:', metrics);
    // Update dashboard
};

client.connect();
```

### React Hook Example
```javascript
import { useState, useEffect, useRef } from 'react';

function useWebSocket(url, token) {
    const [isConnected, setIsConnected] = useState(false);
    const [lastMessage, setLastMessage] = useState(null);
    const ws = useRef(null);

    useEffect(() => {
        const wsUrl = token ? `${url}?token=${encodeURIComponent(token)}` : url;
        ws.current = new WebSocket(wsUrl);

        ws.current.onopen = () => {
            setIsConnected(true);
        };

        ws.current.onmessage = (event) => {
            const message = JSON.parse(event.data);
            setLastMessage(message);
        };

        ws.current.onclose = () => {
            setIsConnected(false);
        };

        return () => {
            ws.current.close();
        };
    }, [url, token]);

    const sendMessage = (message) => {
        if (ws.current && ws.current.readyState === WebSocket.OPEN) {
            ws.current.send(JSON.stringify(message));
        }
    };

    return { isConnected, lastMessage, sendMessage };
}

// Usage in component
function Dashboard() {
    const { isConnected, lastMessage, sendMessage } = useWebSocket(
        'ws://localhost:3000/ws',
        localStorage.getItem('jwt_token')
    );

    useEffect(() => {
        if (lastMessage?.type === 'ItemCreated') {
            // Handle new item
            console.log('New item:', lastMessage.data);
        }
    }, [lastMessage]);

    return (
        <div>
            <p>Status: {isConnected ? 'Connected' : 'Disconnected'}</p>
            <button onClick={() => sendMessage({ type: 'Ping' })}>
                Send Ping
            </button>
        </div>
    );
}
```

## Authentication

### JWT Token Authentication
Include the JWT token as a query parameter:
```javascript
const ws = new WebSocket(`ws://localhost:3000/ws?token=${jwt_token}`);
```

### Authentication Flow
1. Client connects with JWT token
2. Server validates token
3. Server sends `Connected` message with user info
4. Authenticated events are now available

### Unauthenticated Connections
Connections without tokens receive:
- Public events (limited)
- No user-specific data
- Limited functionality

## Event Broadcasting

### Automatic Events
The server automatically broadcasts events for:
- **Item changes**: Create, update, delete operations
- **Job status**: Job lifecycle events
- **Metrics updates**: System performance data (every 5 seconds)

### Event Filtering
Authenticated users receive:
- All public events
- Events for items they created
- Job events for their jobs
- Full metrics data

Anonymous users receive:
- Limited public events only
- Basic metrics data

## Connection Management

### Heartbeat/Ping-Pong
```javascript
// Client sends ping every 30 seconds
setInterval(() => {
    ws.send(JSON.stringify({ type: 'Ping' }));
}, 30000);

// Server responds with pong
ws.onmessage = (event) => {
    const message = JSON.parse(event.data);
    if (message.type === 'Pong') {
        console.log('Heartbeat received');
    }
};
```

### Connection Limits
- **Default**: 1000 concurrent connections
- **Configurable**: Via `websocket.max_connections`
- **Per-user limits**: Can be implemented based on authentication

### Cleanup
- Inactive connections are automatically closed
- Failed heartbeats trigger disconnection
- Resources are cleaned up on disconnect

## Testing WebSocket

### Built-in Test Interface
Visit `http://localhost:3000/websocket-test` for an interactive WebSocket testing interface with:
- Connection management
- Message sending/receiving
- Authentication testing
- Performance monitoring

### Manual Testing with curl
```bash
# Test WebSocket upgrade
curl -i -N -H "Connection: Upgrade" \
     -H "Upgrade: websocket" \
     -H "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==" \
     -H "Sec-WebSocket-Version: 13" \
     http://localhost:3000/ws
```

### Testing with websocat
```bash
# Install websocat
cargo install websocat

# Connect to WebSocket
websocat ws://localhost:3000/ws

# Send messages
{"type": "Ping"}
```

## Configuration

### WebSocket Settings
```toml
[websocket]
max_connections = 1000
ping_interval_seconds = 30
pong_timeout_seconds = 10
message_buffer_size = 1024
```

### Environment Variables
```bash
APP_WEBSOCKET_MAX_CONNECTIONS=5000
APP_WEBSOCKET_PING_INTERVAL_SECONDS=30
APP_WEBSOCKET_PONG_TIMEOUT_SECONDS=10
```

## Error Handling

### Common Error Codes
- **1000**: Normal closure
- **1001**: Going away
- **1002**: Protocol error
- **1003**: Unsupported data
- **1006**: Abnormal closure
- **1011**: Server error
- **4001**: Authentication failed
- **4002**: Rate limited

### Error Messages
```json
{
  "type": "Error",
  "data": {
    "message": "Authentication token expired",
    "code": "TOKEN_EXPIRED"
  }
}
```

## Best Practices

### Client-Side
1. **Implement reconnection logic** with exponential backoff
2. **Handle authentication expiry** and token refresh
3. **Use heartbeat/ping-pong** for connection monitoring
4. **Buffer messages** during disconnection
5. **Implement proper error handling**

### Server-Side
1. **Validate all incoming messages**
2. **Implement rate limiting** for WebSocket messages
3. **Clean up resources** on disconnection
4. **Monitor connection health**
5. **Log WebSocket events** for debugging

### Security
1. **Always validate JWT tokens**
2. **Implement message rate limiting**
3. **Sanitize message content**
4. **Use secure WebSocket (WSS) in production**
5. **Monitor for abuse patterns**

## Troubleshooting

### Connection Issues
```javascript
// Check WebSocket support
if (!window.WebSocket) {
    console.error('WebSocket not supported');
}

// Handle connection failures
ws.onerror = (error) => {
    console.error('WebSocket error:', error);
    // Implement fallback or retry logic
};
```

### Authentication Problems
```javascript
ws.onmessage = (event) => {
    const message = JSON.parse(event.data);
    if (message.type === 'Error' && message.data.code === 'AUTH_ERROR') {
        // Handle authentication failure
        console.error('Authentication failed:', message.data.message);
        // Redirect to login or refresh token
    }
};
```

### Performance Issues
- Monitor connection count
- Implement message queuing
- Use connection pooling for high-traffic scenarios
- Consider WebSocket clustering for scale