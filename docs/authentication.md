# Authentication Guide

Complete guide to user authentication, authorization, and security features.

## Overview

The server provides JWT-based authentication with the following features:

- **User Registration & Login**: Secure account creation and authentication
- **JWT Tokens**: Access and refresh token system
- **Role-Based Access Control**: User and Admin roles
- **Password Security**: Argon2 hashing with secure defaults
- **Account Protection**: Rate limiting and lockout mechanisms
- **Session Management**: Token refresh and logout functionality

## Authentication Flow

### 1. User Registration
```http
POST /auth/register
Content-Type: application/json

{
  "username": "johndoe",
  "email": "john@example.com",
  "password": "SecurePassword123!",
  "password_confirmation": "SecurePassword123!"
}
```

**Response:**
```json
{
  "success": true,
  "data": {
    "id": 1,
    "username": "johndoe",
    "email": "john@example.com",
    "role": "User",
    "created_at": "2025-08-02T18:00:00Z"
  }
}
```

### 2. User Login
```http
POST /auth/login
Content-Type: application/json

{
  "username_or_email": "john@example.com",
  "password": "SecurePassword123!"
}
```

**Response:**
```json
{
  "success": true,
  "access_token": "eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9...",
  "refresh_token": "refresh_token_string_here",
  "expires_in": 86400,
  "token_type": "Bearer",
  "user": {
    "id": 1,
    "username": "johndoe",
    "email": "john@example.com",
    "role": "User",
    "last_login": "2025-08-02T18:00:00Z"
  }
}
```

### 3. Using Access Tokens
Include the access token in the Authorization header:

```http
GET /auth/me
Authorization: Bearer eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9...
```

### 4. Token Refresh
```http
POST /auth/refresh
Content-Type: application/json

{
  "refresh_token": "refresh_token_string_here"
}
```

**Response:**
```json
{
  "success": true,
  "access_token": "new_access_token_here",
  "expires_in": 86400
}
```

### 5. Logout
```http
POST /auth/logout
Authorization: Bearer <access_token>
```

## JWT Token Structure

### Access Token Claims
```json
{
  "sub": "1",                    // User ID
  "username": "johndoe",         // Username
  "email": "john@example.com",   // Email
  "role": "User",                // User role
  "iat": 1625097600,            // Issued at
  "exp": 1625184000             // Expires at
}
```

### Token Validation
The server validates tokens for:
- **Signature**: Using the configured JWT secret
- **Expiration**: Tokens expire after configured time
- **Format**: Proper JWT structure
- **Claims**: Required claims are present

## User Roles

### User Role (Default)
- Access to own data
- Create, read, update, delete own items
- Upload and manage own files
- View own job status
- Basic API access

### Admin Role
- Full system access
- Manage all users and data
- Access admin endpoints
- System monitoring and configuration
- User management capabilities

### Role-Based Endpoint Protection
```rust
// Require authentication
#[middleware(jwt_auth_middleware)]

// Require admin role
#[middleware(require_admin)]

// Require self or admin access
#[middleware(require_self_or_admin)]
```

## Password Security

### Password Requirements
- **Minimum length**: 8 characters (configurable)
- **Complexity**: Recommended to include:
  - Uppercase letters
  - Lowercase letters
  - Numbers
  - Special characters

### Password Hashing
- **Algorithm**: Argon2id (industry standard)
- **Salt**: Unique salt per password
- **Memory cost**: 65536 KB
- **Time cost**: 2 iterations
- **Parallelism**: 1 thread

### Password Validation
```javascript
// Client-side validation example
function validatePassword(password) {
    const minLength = 8;
    const hasUpper = /[A-Z]/.test(password);
    const hasLower = /[a-z]/.test(password);
    const hasNumber = /\d/.test(password);
    const hasSpecial = /[!@#$%^&*(),.?":{}|<>]/.test(password);
    
    return password.length >= minLength && hasUpper && hasLower && hasNumber && hasSpecial;
}
```

## Account Protection

### Rate Limiting
- **Login attempts**: Limited per IP and user
- **Registration**: Limited per IP
- **Token refresh**: Limited per user
- **API requests**: Role-based limits

### Account Lockout
```toml
[auth]
max_login_attempts = 5
lockout_duration_minutes = 15
```

After 5 failed login attempts, the account is locked for 15 minutes.

### Security Headers
All authenticated endpoints include security headers:
```http
X-Frame-Options: DENY
X-Content-Type-Options: nosniff
X-XSS-Protection: 1; mode=block
Strict-Transport-Security: max-age=31536000
```

## Client Implementation

### JavaScript/TypeScript Client
```javascript
class AuthClient {
    constructor(baseUrl) {
        this.baseUrl = baseUrl;
        this.accessToken = localStorage.getItem('access_token');
        this.refreshToken = localStorage.getItem('refresh_token');
    }

    async register(userData) {
        const response = await fetch(`${this.baseUrl}/auth/register`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
            },
            body: JSON.stringify(userData),
        });

        if (!response.ok) {
            throw new Error('Registration failed');
        }

        return response.json();
    }

    async login(credentials) {
        const response = await fetch(`${this.baseUrl}/auth/login`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
            },
            body: JSON.stringify(credentials),
        });

        if (!response.ok) {
            throw new Error('Login failed');
        }

        const data = await response.json();
        
        // Store tokens
        this.accessToken = data.access_token;
        this.refreshToken = data.refresh_token;
        localStorage.setItem('access_token', this.accessToken);
        localStorage.setItem('refresh_token', this.refreshToken);

        return data;
    }

    async refreshAccessToken() {
        if (!this.refreshToken) {
            throw new Error('No refresh token available');
        }

        const response = await fetch(`${this.baseUrl}/auth/refresh`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
            },
            body: JSON.stringify({
                refresh_token: this.refreshToken,
            }),
        });

        if (!response.ok) {
            // Refresh token expired, need to login again
            this.logout();
            throw new Error('Token refresh failed');
        }

        const data = await response.json();
        this.accessToken = data.access_token;
        localStorage.setItem('access_token', this.accessToken);

        return data;
    }

    async logout() {
        if (this.accessToken) {
            try {
                await fetch(`${this.baseUrl}/auth/logout`, {
                    method: 'POST',
                    headers: {
                        'Authorization': `Bearer ${this.accessToken}`,
                    },
                });
            } catch (error) {
                console.error('Logout request failed:', error);
            }
        }

        // Clear tokens
        this.accessToken = null;
        this.refreshToken = null;
        localStorage.removeItem('access_token');
        localStorage.removeItem('refresh_token');
    }

    async authenticatedRequest(url, options = {}) {
        if (!this.accessToken) {
            throw new Error('No access token available');
        }

        const headers = {
            'Authorization': `Bearer ${this.accessToken}`,
            ...options.headers,
        };

        let response = await fetch(url, {
            ...options,
            headers,
        });

        // If token expired, try to refresh
        if (response.status === 401) {
            try {
                await this.refreshAccessToken();
                
                // Retry with new token
                headers['Authorization'] = `Bearer ${this.accessToken}`;
                response = await fetch(url, {
                    ...options,
                    headers,
                });
            } catch (error) {
                // Refresh failed, redirect to login
                window.location.href = '/login';
                throw error;
            }
        }

        return response;
    }

    isAuthenticated() {
        return !!this.accessToken;
    }

    getUser() {
        if (!this.accessToken) return null;

        try {
            const payload = JSON.parse(atob(this.accessToken.split('.')[1]));
            return {
                id: payload.sub,
                username: payload.username,
                email: payload.email,
                role: payload.role,
            };
        } catch (error) {
            return null;
        }
    }
}

// Usage
const auth = new AuthClient('http://localhost:3000');

// Login
try {
    const result = await auth.login({
        username_or_email: 'user@example.com',
        password: 'password123',
    });
    console.log('Logged in:', result.user);
} catch (error) {
    console.error('Login failed:', error);
}

// Make authenticated request
try {
    const response = await auth.authenticatedRequest('/api/v1/items');
    const data = await response.json();
    console.log('Items:', data);
} catch (error) {
    console.error('Request failed:', error);
}
```

### React Hook Example
```javascript
import { useState, useEffect, createContext, useContext } from 'react';

const AuthContext = createContext();

export function AuthProvider({ children }) {
    const [user, setUser] = useState(null);
    const [loading, setLoading] = useState(true);

    useEffect(() => {
        const token = localStorage.getItem('access_token');
        if (token) {
            try {
                const payload = JSON.parse(atob(token.split('.')[1]));
                if (payload.exp > Date.now() / 1000) {
                    setUser({
                        id: payload.sub,
                        username: payload.username,
                        email: payload.email,
                        role: payload.role,
                    });
                } else {
                    localStorage.removeItem('access_token');
                }
            } catch (error) {
                localStorage.removeItem('access_token');
            }
        }
        setLoading(false);
    }, []);

    const login = async (credentials) => {
        const response = await fetch('/auth/login', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(credentials),
        });

        if (!response.ok) {
            throw new Error('Login failed');
        }

        const data = await response.json();
        localStorage.setItem('access_token', data.access_token);
        localStorage.setItem('refresh_token', data.refresh_token);
        setUser(data.user);
        
        return data;
    };

    const logout = async () => {
        const token = localStorage.getItem('access_token');
        if (token) {
            try {
                await fetch('/auth/logout', {
                    method: 'POST',
                    headers: { 'Authorization': `Bearer ${token}` },
                });
            } catch (error) {
                console.error('Logout failed:', error);
            }
        }

        localStorage.removeItem('access_token');
        localStorage.removeItem('refresh_token');
        setUser(null);
    };

    return (
        <AuthContext.Provider value={{ user, login, logout, loading }}>
            {children}
        </AuthContext.Provider>
    );
}

export function useAuth() {
    const context = useContext(AuthContext);
    if (!context) {
        throw new Error('useAuth must be used within AuthProvider');
    }
    return context;
}

// Usage in component
function LoginForm() {
    const { login } = useAuth();
    const [credentials, setCredentials] = useState({
        username_or_email: '',
        password: '',
    });

    const handleSubmit = async (e) => {
        e.preventDefault();
        try {
            await login(credentials);
            // Redirect to dashboard
        } catch (error) {
            console.error('Login failed:', error);
        }
    };

    return (
        <form onSubmit={handleSubmit}>
            <input
                type="text"
                placeholder="Username or Email"
                value={credentials.username_or_email}
                onChange={(e) => setCredentials({
                    ...credentials,
                    username_or_email: e.target.value,
                })}
            />
            <input
                type="password"
                placeholder="Password"
                value={credentials.password}
                onChange={(e) => setCredentials({
                    ...credentials,
                    password: e.target.value,
                })}
            />
            <button type="submit">Login</button>
        </form>
    );
}
```

## Security Configuration

### JWT Configuration
```toml
[auth]
# Use a strong, random secret (256+ bits)
jwt_secret = ""
# Short expiration for better security
jwt_expiration_hours = 1
# Longer refresh token expiration
jwt_refresh_expiration_days = 7
```

### Environment Variables
```bash
# Generate a secure secret
APP_AUTH_JWT_SECRET="$(openssl rand -hex 32)"
APP_AUTH_JWT_EXPIRATION_HOURS=1
APP_AUTH_JWT_REFRESH_EXPIRATION_DAYS=7
APP_AUTH_PASSWORD_MIN_LENGTH=12
APP_AUTH_MAX_LOGIN_ATTEMPTS=3
APP_AUTH_LOCKOUT_DURATION_MINUTES=30
```

## WebSocket Authentication

### Authenticated WebSocket Connection
```javascript
const token = localStorage.getItem('access_token');
const ws = new WebSocket(`ws://localhost:3000/ws?token=${encodeURIComponent(token)}`);

ws.onopen = function(event) {
    console.log('Authenticated WebSocket connected');
};

ws.onmessage = function(event) {
    const message = JSON.parse(event.data);
    if (message.type === 'Connected') {
        console.log('Connection established:', message.data);
    }
};
```

## Error Handling

### Common Authentication Errors

#### Invalid Credentials
```json
{
  "success": false,
  "error": "Invalid username or password",
  "code": "INVALID_CREDENTIALS"
}
```

#### Token Expired
```json
{
  "success": false,
  "error": "Token has expired",
  "code": "TOKEN_EXPIRED"
}
```

#### Account Locked
```json
{
  "success": false,
  "error": "Account temporarily locked due to too many failed login attempts",
  "code": "ACCOUNT_LOCKED",
  "retry_after": 900
}
```

#### Insufficient Permissions
```json
{
  "success": false,
  "error": "Insufficient permissions to access this resource",
  "code": "INSUFFICIENT_PERMISSIONS"
}
```

## Best Practices

### Client-Side Security
1. **Store tokens securely**: Use httpOnly cookies or secure storage
2. **Implement token refresh**: Handle expired tokens gracefully
3. **Validate on client**: Basic validation before sending requests
4. **Clear tokens on logout**: Remove all authentication data
5. **Handle errors gracefully**: Provide user-friendly error messages

### Server-Side Security
1. **Use strong JWT secrets**: 256+ bit random keys
2. **Short token expiration**: 1-24 hours for access tokens
3. **Implement rate limiting**: Prevent brute force attacks
4. **Log authentication events**: Monitor for suspicious activity
5. **Validate all inputs**: Sanitize and validate user data

### Production Deployment
1. **Use HTTPS**: Always encrypt authentication traffic
2. **Secure JWT secrets**: Use environment variables or secret management
3. **Monitor authentication**: Log and alert on suspicious activity
4. **Regular security updates**: Keep dependencies updated
5. **Implement 2FA**: Consider two-factor authentication for admin accounts

## Troubleshooting

### Common Issues

#### "Invalid JWT secret" Error
```bash
# Generate a new secret
openssl rand -hex 32
# Set in environment
export APP_AUTH_JWT_SECRET="generated_secret_here"
```

#### Token Refresh Failures
- Check refresh token expiration
- Verify refresh token storage
- Ensure proper error handling

#### CORS Issues with Authentication
```toml
[cors]
allow_credentials = true
allowed_headers = ["content-type", "authorization"]
```

#### WebSocket Authentication Failures
- Verify token format in query parameter
- Check token expiration
- Ensure proper URL encoding