# Authentication

Accounts use Argon2 password hashes and HS256 JWTs. They need the database; on the in-memory fallback the `/auth` routes return `500`.

Most of the API does not require a token. Only `GET /auth/me` and the file routes read one (see [api-reference.md](api-reference.md#authentication)).

## Register

```http
POST /auth/register
Content-Type: application/json

{
  "username": "alice",
  "email": "alice@example.com",
  "password": "Secret123!",
  "password_confirmation": "Secret123!"
}
```

`201` with the new user:

```json
{"id":1,"username":"alice","email":"alice@example.com","role":"user","created_at":"2026-10-26T18:43:02.494044336Z","last_login":null,"is_active":true}
```

Rules, each failing with `400`:

- `username`: 3 to 30 characters, letters, digits, `_` and `-`, not already taken.
- `email`: one `@`, at most 254 characters, not already taken.
- `password`: 8 to 128 characters, using only letters, digits and `@$!%*?&`. It needs at least one lowercase letter, one uppercase letter, one digit and one of `@$!%*?&`, and must not contain common words such as `password`, `admin`, `welcome`, `qwerty` or `123456`.
- `password_confirmation` must equal `password`.

Every account is created with the `user` role. No route creates an admin or changes a role.

## Log in

```http
POST /auth/login
Content-Type: application/json

{"username_or_email": "alice", "password": "Secret123!"}
```

```json
{
  "access_token": "eyJ0eXAiOiJKV1Qi...",
  "refresh_token": "eyJ0eXAiOiJKV1Qi...",
  "token_type": "Bearer",
  "expires_in": 3600,
  "user": {"id":1,"username":"alice","email":"alice@example.com","role":"user","created_at":"...","last_login":null,"is_active":true}
}
```

The field is called `username_or_email`, but only the username is looked up: logging in with the email address returns `401 Invalid credentials`, the same as a wrong password. A disabled account returns `401 Account is disabled`. There is no lockout after repeated failures, apart from the per-IP rate limit when it is on.

## Use the token

```http
GET /auth/me
Authorization: Bearer <access_token>
```

Returns the current user, or `401` (`Missing Authorization header`, or an invalid or expired token).

## Refresh

```http
POST /auth/refresh
Content-Type: application/json

{"refresh_token": "<refresh_token>"}
```

Returns `{"access_token": "...", "token_type": "Bearer", "expires_in": 3600}`. The refresh token itself is not replaced. Sending an access token here returns `401 Invalid token type for refresh token`.

## Log out

`POST /auth/logout` returns `{"message":"Successfully logged out"}` and does nothing else. Tokens are not revoked, so an access token keeps working until it expires. Clients log out by discarding their tokens.

## Tokens

| | Access token | Refresh token |
|---|---|---|
| Lifetime | 1 hour | 7 days |
| `token_type` claim | `access` | `refresh` |

Both are signed with HS256 and carry `sub` (the user id as a string), `username`, `role`, `iat` and `exp`. Lifetimes are fixed in `core_lib/src/auth/jwt.rs`; the `[auth]` config keys do not change them.

The signing key is the `JWT_SECRET` environment variable, at least 32 characters. If it is unset, the server signs with a default key written in the source, which anyone who reads the repository can use to forge tokens. Generate one with:

```bash
export JWT_SECRET="$(openssl rand -hex 32)"
```

Changing the key invalidates every token issued with the old one.

## Roles

Users have the role `user` or `admin`. Admins may delete or reassign any file; users only their own. Nothing else checks the role, and there is no API to grant `admin`; it has to be set in the `users` table directly.

## Other routes

`GET /auth/users/{id}` returns any user's public record, including email, without a token.

## WebSocket

Pass the access token as a query parameter: `ws://localhost:3000/ws?token=<access_token>`. See [websocket.md](websocket.md).
