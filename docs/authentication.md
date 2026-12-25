# Accounts and tokens

## Making one

```bash
curl -X POST -H 'Content-Type: application/json' http://127.0.0.1:3000/auth/register \
  -d '{"username": "sam", "email": "sam@example.com", "password": "Lamp-post-42", "password_confirmation": "Lamp-post-42"}'
```

A username is 3 to 30 letters, digits, `_` or `-`. A password is 8 to 128 characters with a lowercase letter, an uppercase letter, a digit and a symbol. Names and addresses are compared without case, so nobody can register `Sam` beside `sam`.

A new account always has the role `user`. The API has no way to make an admin. Somebody who can reach the database file does it, with the server running or not:

```bash
./target/release/server make-admin sam
```

## Signing in

```bash
curl -X POST -H 'Content-Type: application/json' http://127.0.0.1:3000/auth/login \
  -d '{"username_or_email": "sam", "password": "Lamp-post-42"}'
```

```json
{
  "access_token": "eyJ...",
  "refresh_token": "eyJ...",
  "token_type": "Bearer",
  "expires_in": 3600,
  "user": {"id": 1, "username": "sam", "email": "sam@example.com", "role": "user", "created_at": "...", "last_login": null, "is_active": true}
}
```

The access token lasts an hour and goes in `Authorization: Bearer <token>`. The refresh token lasts seven days and is only good for getting another access token:

```bash
curl -X POST -H 'Content-Type: application/json' http://127.0.0.1:3000/auth/refresh -d '{"refresh_token": "eyJ..."}'
```

An address gets 10 tries a minute at registering and signing in together, and then `429`. A wrong name, a wrong password and a disabled account all get the same answer, and it takes the same time.

## Signing out

`POST /auth/logout` ends every token the account has, on every device, and closes its WebSockets. Each token carries a number that is also in the user's row, and signing out changes the number in the row.

The server reads the account again on every request. A role that is taken away or an account that is disabled (`is_active = 0` in the `users` table) stops working on the next request, without waiting for the token to run out.

## The key

Tokens are signed with HMAC SHA-256 and the key in `JWT_SECRET`, which has to be at least 32 characters:

```bash
export JWT_SECRET="$(openssl rand -hex 32)"
```

Without it the server makes up a key each time it starts, says so in the log, and everybody has to sign in again after a restart. Changing the key is how you sign everybody out.

Passwords are stored as Argon2id hashes with 19 MB of memory and two passes. The server hashes at most four at once and the rest wait.
