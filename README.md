# Rust HTTP server

A web server in Rust for one table of items, with accounts, file uploads, live updates over a WebSocket, and exports that run in the background. It's built on Axum and SQLite. I wrote the parts around them, which are the rate limiter, the response cache, the job queue, the migrations and the code that keeps track of connected clients.

![The dashboard, with a bar for every second of the last minute and a table of requests by route](docs/dashboard.png)

## Run it

```bash
git clone https://github.com/Abdalla-Eldoumani/rust-http-server.git
cd rust-http-server
cargo run --release
```

It needs Rust 1.95 or newer, and the first build takes a few minutes. After that, <http://127.0.0.1:3000/dashboard> shows what the server is doing, and <http://127.0.0.1:3000/websocket-test> has a button for each thing it can do. That page can make you an account. Renaming, deleting and exporting need an admin, and only a command on the same machine can make one:

```bash
cargo run --release -- make-admin yourname
```

## Kill it halfway

An export of the whole table is a job, and a job should survive the server going away. This starts the real program with 100,000 items, kills it while it's writing the file, starts it again and checks that every item is in the file exactly once:

```bash
cargo test -p http_server -- --nocapture killed
```

```
killed after 33500 of 100000 items, and the file has all 100000
```

After every 500 items the worker makes sure they're on the disk and then saves the length of the file in SQLite. The next start cuts the file back to that length and carries on, so half a line from the crash can't end up in it.

## How it works

`core_lib/src/handlers/routes.rs` lists every route in three groups, for anyone, for people who are signed in, and for admins. `create_app` in `core_lib/src/lib.rs` has the layers a request goes through before it gets to one.

The cache only keeps item reads, because item writes are the only thing that empties it. If an item changes while a read is on its way, that read isn't kept, since it might have the old version.

Each WebSocket client gets a queue of 64 messages. If it falls further behind than that it's cut off, so one slow client can't fill the server's memory. Items go to everyone, files to their owner and jobs to admins.

Search uses SQLite's full-text index. Every word is quoted before it gets there, because SQLite would read the dash in `wi-fi` as a minus.

## What it protects against

The checklist was the [OWASP top ten for APIs](https://api-security.owasp.org/editions/2023/en/0x11-t10/). Each of these has a test that sends the bad request and gets refused.

- Changing or deleting an item, running jobs and reading the machine's numbers take an admin. The server looks the role up on every request, so taking it away works right then.
- Somebody else's file or account looks like it doesn't exist.
- An address gets ten tries a minute at signing in, and a wrong name gets the same answer as a wrong password. Signing out ends every token the account has.
- A body can be 1 MB, headers 16 KB, and a client gets 10 seconds to send its headers and 30 for the rest. One address can hold 100 connections.
- An upload is stored under a name the server makes up, and its contents have to match its extension. An account gets 100 MB.
- Values never become part of the SQL, and the pages only ever show them as text.
- When something breaks here, the answer says so and the log has the reason. The log leaves out query strings, because that's where tokens get pasted.

What it leaves to you:

- It speaks plain HTTP. [docs/deployment.md](docs/deployment.md) puts it behind nginx.
- Anyone can make an account. There's no email check, so registering also tells you if a name or address is taken.
- The limits go by address. Someone with a lot of addresses gets a lot of tries.
- Nothing stops an account from adding items until the disk is full.
- A stolen token works until it runs out, after an hour, or until its owner signs out.

## What it doesn't do yet

- The export is the only kind of job.
- An export isn't a snapshot. If an item changes while it runs, the file can have either version.
- It's one process for one database. The limits, the cache and the metrics live in its memory.

## Tests

```bash
cargo test --workspace
```

There are 95 tests. Most of them send requests through the whole server, and the ones for slow clients wait out the real time limits, which takes about half a minute. [CI](.github/workflows/ci.yml) runs them with clippy and `cargo audit`.

[docs/](docs) has the [API](docs/api-reference.md), [accounts and tokens](docs/authentication.md), the [WebSocket messages](docs/websocket.md), every [setting](docs/configuration.md) and [deployment](docs/deployment.md).

MIT, see [LICENSE](LICENSE).
