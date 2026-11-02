# Phase 7 plan: remote access web server (2026-11-01, revised after review)

Design for optional, private, authenticated browser access to the desktop app's projects,
worktrees, agents and terminals. This is a plan only; nothing here is implemented yet.
Implementation follows in the sub-phases at the end, each with its own report.

Phase 8 (`docs/phase8-plan.md`, review changes and basic Git) ships first, so this plan assumes its
commands and its Changes pane exist.

## Goals

The Tauri app's Rust backend hosts an optional HTTP/WebSocket server. The server calls
`SessionManager` directly, so the remote UI works on the same live sessions as the desktop.
Terminal security comes first.

Agents never depend on a browser connection. Closing a tab, an expired login, a revocation or
an emergency disconnect only detaches views. None of them stops a process.

Feature list:

1. Remote access can be turned on and off from the desktop.
2. Private network access, with the network path provided by the user (see below).
3. The same web interface as the desktop: projects, worktrees, agents, terminals and change
   review, with a layout that works on a phone.
4. Live terminals over authenticated WebSockets.
5. Passkey login (WebAuthn): Windows Hello, Touch ID, Face ID, security keys.
6. QR code pairing from the desktop.
7. Desktop approval before any new browser gets access.
8. Short-lived sessions: 20 min idle and 8 h absolute, both configurable.
9. Session management: list devices and sessions, revoke one, or revoke all.
10. Terminal control: many viewers, one controller.
11. HTTPS, secure cookies, CSRF protection, WebSocket authentication, origin checks and
    login rate limiting.
12. Emergency disconnect: stops the server and every remote client while agents keep running.
13. An audit log of security events that never records terminal contents or keystrokes.
14. Agents run independently of browser connections.
15. A system tray icon keeps the app and server running with the window closed.

## Decisions

- **Trust model: an approved remote browser has the desktop user's OS privileges.** Terminal
  input already gives it a shell, because Claude, Codex and custom agents all run commands.
  Agent configuration also accepts any executable, arguments and environment (`NewAgent` in
  `agents/configuration.rs`). So the security boundary is **who can become an approved,
  logged-in browser**, not which commands that browser may call. The command allowlist below
  guards against accidents and keeps remote-admin functions on the desktop. It doesn't
  restrict execution, and this doc and the UI don't claim it does.
- **Approval approves one browser installation.** Pairing creates a non-extractable browser
  enrollment key (the device key) and registers a passkey bound to it. Logging in needs both.
  A synced passkey or phone-as-authenticator can't get a different browser in, because that
  browser has no enrolled device key. Revoking a device revokes that browser installation and
  its passkey registration.
- **No Tailscale integration in the app.** The user provides the network path and TLS
  (`tailscale serve`, Caddy, a tunnel). The app only needs to be told the public HTTPS origin.
- **Terminal control: the desktop is privileged.** Each terminal has one controller. The
  desktop holds control by default and can take it back at any time. A remote client can take
  control while the desktop isn't typing. Viewers are read-only and render at the
  controller's size.
- **The desktop is the root of trust.** Pairing, approval, revocation, settings and recovery
  happen only on the desktop. No remote flow can create or restore access.

Each is recorded as a decision in `docs/decisions.md` when it's implemented, along with every
new dependency.

## Threat model and non-goals

The design protects against:

- someone who can reach the server's URL but has no approved browser;
- a stolen or synced passkey without the enrolled browser;
- other websites the user visits (CSRF, framing, cross-origin WebSockets);
- a misbehaving or slow approved client exhausting the desktop process;
- leftover access after logout, expiry, revocation or emergency disconnect.

Not protected against:

- **Anyone controlling an approved, logged-in browser.** They have the user's full OS
  privileges.
- **Malware already running as the desktop user.** It can read the database and talk to the
  loopback port directly, as it could already control the desktop app.
- **Network exposure.** HTTPS protects traffic but doesn't make the server private.
  Privacy depends on the user's proxy and network ACLs (for example, the tailnet ACLs). The
  settings UI and docs say so.

## Existing pieces to reuse

- **`terminal::OutputSink`** (`terminal/session.rs`) already abstracts a subscriber.
  `ChannelSink` in `commands/sessions.rs` is the Tauri version, and a `WsSink` slots in next
  to it. The frame format comes from `terminal/frame.rs`.
- **`SessionManager` methods** (`list/attach/detach/ack/write/resize/stop/tree`, and the
  agent/project/Git operations in `agents/*`) are what the remote API calls. No business logic
  is duplicated.
- **`SessionEvents`** (`TauriEvents` in `lib.rs`) gains a fan-out to remote clients.
- **Storage:** numbered migrations (`storage/migrations/`) and the JSON settings sections
  (`AppSettings` in `domain/mod.rs`).
- **Frontend:** every backend call already goes through `src/services/*.ts`. Outside that
  layer, Tauri is used only by `TerminalView.svelte` (`Channel`), `App.svelte` (window APIs)
  and `FolderInput.svelte` (native dialog).
- **Assets:** the server returns the built Svelte bundle from Tauri's embedded assets
  (`app.asset_resolver()`), so there's no second build.
- **Blocking work:** commands already use `spawn_blocking` for Git and starts
  (`commands/git.rs`, `commands/agents.rs`). The remote API follows the same rule.

## Network, proxy and TLS model

- New settings section `remote`:
  `{ enabled, bind, publicOrigin, idleMinutes, absoluteHours, proxyHops, tlsCert?, tlsKey? }`.
  Defaults: `bind` is `127.0.0.1:47821`, idle is 20 minutes, absolute is 8 hours, and
  `proxyHops` is 0. `publicOrigin` is, for example, `https://box.tailnet.ts.net`.
- **Origin.** The WebAuthn RP ID is `publicOrigin`'s host, and the expected origin is
  `publicOrigin` exactly. The server won't start unless the origin is `https://…`, with one
  dev exception: `http://localhost`.
- **Binding.** Binding to a non-loopback address requires `tlsCert`/`tlsKey` (rustls).
  Without them the server won't start, so plain HTTP never reaches the LAN.
- **Supported proxy configurations:**
  - **A. A loopback reverse proxy terminates TLS** (`tailscale serve`, Caddy, nginx). The
    proxy forwards to `bind`.
  - **B. Direct TLS** with the user's certificate, and no proxy.
- **Client IP.** `proxyHops = 0` means `X-Forwarded-For` is ignored and the TCP peer is the
  client IP. With `proxyHops = N`, the client IP is the Nth entry from the right of
  `X-Forwarded-For`. Entries further left could have been sent by the client, so they're
  ignored. A request with fewer than N entries is treated as unattributed.
  - Rate-limit keys and audit IPs come only from this parsing. Audit rows label the IP as
    "reported".
  - Local processes can also connect over loopback. The per-IP limit is therefore advisory,
    and a **global** limit that can't be spoofed sits on top of it.
  - Other forwarding headers (`Forwarded`, `X-Real-IP`, `Tailscale-*`) are ignored.
- **Startup failure.** A failed start (port in use, bad origin, unreadable certificate)
  leaves the desktop app fully usable. The error shows in Remote access settings and the tray
  tooltip. There's no retry loop.
- **Changing the origin.** A new hostname is a new RP ID, so every registered passkey stops
  working. Saving a changed `publicOrigin` warns about this, offers "Revoke all devices", and
  restarts the server. Recovery is re-pairing from the desktop.
- **Certificates.** Proxy certificate problems are the proxy's to solve. Direct-TLS
  certificate files are loaded at start; a load failure is a startup failure. A certificate
  change takes effect after restarting the server from settings.

## Browser hardening

These headers go on every response (page, assets, API, WebSocket upgrade):

- `Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'
  'unsafe-inline'; img-src 'self' data:; connect-src 'self'; object-src 'none';
  frame-ancestors 'none'; base-uri 'none'; form-action 'none'`.
  `'unsafe-inline'` for styles matches the desktop CSP, because xterm.js injects styles.
- `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`,
  `Cross-Origin-Opener-Policy: same-origin`, `Cross-Origin-Resource-Policy: same-origin`.
- A restrictive `Permissions-Policy`. Passkeys don't need any permission grants.
- `Cache-Control: no-store` on the page and all `/api` and `/auth` responses.
- `Strict-Transport-Security` on direct TLS.
- No CORS headers, ever.

The built bundle, including the WebGL renderer and xterm.js's generated styles, is tested in a
real browser under exactly this policy.

## Backend: new `src-tauri/src/remote/` module

Stack:

| Dependency | Purpose |
|---|---|
| `axum` (with the `ws` feature) | Server, running on Tauri's existing tokio runtime |
| `tower-http` | Body limits, timeouts, headers; no body or query logging |
| `webauthn-rs` | Passkey ceremonies, with server-held ceremony state |
| `p256` | Verifies device-key signatures (ECDSA P-256, WebCrypto) |
| `rand` | Tokens and secrets |
| `qrcode` | SVG for the desktop QR |
| `axum-server` + `rustls` | Only for the optional direct TLS |
| `webauthn-authenticator-rs` (dev only) | Software authenticator for ceremony tests |

### Auth state

All auth state lives in one `AuthState` behind one mutex:

- pairing requests;
- registration and login challenges;
- login sessions;
- WebSocket tickets;
- the server **epoch**.

Every operation that creates, completes or revokes access takes this mutex. Each operation
therefore happens entirely before or after the others, which is what the race rules depend
on.

**No disk I/O while the mutex is held.** A full disk or a slow SQLite write must never delay
taking access away. So denial always happens in memory first, and persistence follows on a
blocking thread:

- **Removing access** (revoke, disable, emergency disconnect) changes in-memory state under
  the mutex, then writes in the background. If the write fails, access stays denied for the
  rest of this run. The desktop then says exactly what wasn't saved (for example, "Device
  revoked for now, but the revocation couldn't be saved: <error>"), and the operation offers
  to retry.
- **Granting access** (finishing a registration) is two-phase:
  1. Under the mutex, the pairing request moves to `Finishing`.
  2. Without the mutex, the device row is written.
  3. Under the mutex again, the request moves to `Active`, but only if the request and the
     epoch are unchanged. Otherwise the row just written is marked `revoked`, and the pairing
     fails.

  A write failure fails the pairing. A device whose row didn't save is never active.

Each login session also has an **access gate**: a `RwLock<bool>`, initially open.

- Ending a session closes its gate under the write lock.
- Everything a session does at execution time (admitting input, starting an API operation)
  holds the read lock while it checks the gate and acts.
- Once `end_session` returns, nothing more from that session is admitted.
- Lock order is always auth mutex → gate → session control lock. Admission never takes the
  auth mutex, so nothing can deadlock.

### Devices and keys

A device is one browser installation. It's stored with:

- the device key's public key (ECDSA P-256 SPKI);
- one passkey credential (credential ID, unique across all devices, plus the `webauthn-rs`
  `Passkey`);
- a name (up to 64 chars, sanitized);
- a status (`active` or `revoked`);
- created, approved and last-used timestamps.

The browser generates the device key with WebCrypto `extractable: false` and stores it in
IndexedDB. Script on the page can use the key but can't export it; the CSP limits script to
the bundle. Clearing site data loses the key, so the browser must be paired again.

**Device signatures.**

- **Algorithm:** ECDSA P-256 with SHA-256, as WebCrypto produces it: raw IEEE P1363 `r‖s`,
  64 bytes. Base64url on the wire. The server verifies with `p256`; any other length or
  encoding is rejected.
- **Signed message:** a concatenation of length-prefixed fields (`u32` big-endian length,
  then the bytes). Purposes can't be confused with each other or with WebAuthn data:
  1. the domain tag `agent-organizer/device-sig/v1`;
  2. the purpose: `pair-claim`, `pair-status`, `pair-register` or `login`;
  3. `publicOrigin`;
  4. the server nonce;
  5. the context: the pairing request ID for pairing purposes, or the credential ID for
     `login`.
- **Nonces:** 32 random bytes, issued by the server, bound to one purpose and one
  request or challenge, single-use, and expiring with that ceremony.
  - Claiming a pairing returns the first `pair-status` nonce, and each status response
    returns the next one.
  - `register/start` returns the `pair-register` nonce.
  - `login/start` returns the `login` nonce alongside the WebAuthn challenge.
  - A nonce is consumed in the same operation that verifies it.
- **The claim itself** is signed over a nonce printed in the QR link
  (`#pair=<T>.<nonce>`). This proves the browser holds the key it is registering.

### Pairing

Pairing is a state machine. Every arrow is a single operation under the auth mutex:

```
           desktop "Pair device"
                  │  token T (32 B random, 5 min TTL, single use)
                  ▼
 Offered ──claim(T, name, devicePub)──▶ Claimed ──desktop approve──▶ Approved
    │                                     │  returns continuation        │  (2 min to finish)
    │                                     │  secret C (32 B) + code      ▼
    │                                     │                       Registering
    │                                     │                              │  finish(C, attestation,
    │                                     │                              │         device signature)
    ▼                                     ▼                              ▼
 Expired                         Denied / Expired / Cancelled   Finishing ─(row saved, epoch same)─▶ Active
                                                                    └─(write failed or epoch changed)─▶ Failed
```

An epoch reset moves every state that isn't final (Offered through Finishing) to `Cancelled`.

- **Offered.** The desktop shows a QR code of `publicOrigin/#pair=<T>.<nonce>`. The
  fragment holds the token and the `pair-claim` nonce, so neither appears in request lines
  or proxy logs. Only one pairing can be
  open at a time, and starting a new one cancels the old one.
- **Claimed.** The page sends `T`, a device name, the device public key and a `pair-claim`
  signature.
  - `T` is consumed in the same operation; a second claim fails.
  - The response returns the continuation secret `C` and a 6-digit match code.
  - `C` stays in page memory only. Closing the tab abandons the pairing.
  - **The match code is only for visual confirmation:** the user checks that the desktop shows
    the same code. It's never accepted as proof of anything.
- **Approval.** The desktop dialog shows the name, match code, reported IP and user agent. The
  IP and user agent are informational only; the user's evidence is the match code and having
  just scanned the QR. Approve or Deny.
- **Proof of possession.** While waiting, the page polls `POST /pair/status` with `C` (at
  most once a second). Every call after the claim also carries a `pair-status` device
  signature. Only the holder of both `C` and the device key can continue that pairing.
- **Registration.** `POST /pair/register/start` with `C` creates a server-held registration
  challenge. It's single-use, expires in 2 minutes, and requires user verification and a
  discoverable credential. The approved request is the only thing it authorizes.
- **Finish.** The finish step verifies the attestation (origin, RP ID, challenge, UV flag) and
  the `pair-register` device signature. Then it runs the two-phase grant under "Auth state".
  Its first step checks two things under the mutex:
  - the request is still `Registering`, not denied, cancelled, expired or wiped by the epoch;
  - the credential ID isn't already used. `UNIQUE(credential_id)` backs this up in SQLite.

  The page then goes to the login screen.

### Login

1. `POST /auth/login/start` creates a server-held, single-use authentication challenge and a
   `login` nonce. Both expire in 2 minutes. They're bound to a new pre-auth cookie,
   `__Host-ao_preauth` (Secure, HttpOnly, SameSite=Strict, Path=/, Max-Age=300).
2. The browser runs a discoverable WebAuthn assertion with user verification required. It
   then makes a `login` device signature over the nonce and the credential ID the
   assertion returned.
3. `POST /auth/login/finish`, atomically:
   - consumes the challenge for that pre-auth cookie;
   - verifies the assertion: origin, RP ID, challenge, UV flag, signature counter where the
     authenticator provides one;
   - looks up the device by credential ID;
   - verifies the device-key signature against **that device's** public key;
   - checks the device is `active` and the epoch is unchanged;
   - creates a login session.

   A valid passkey from a browser without the matching device key fails.
4. The login session sets `__Host-ao_session` (Secure, HttpOnly, SameSite=Strict, Path=/,
   32 random bytes) and returns a CSRF token. Login sessions live in memory only, so they
   never survive an app restart.

### Bootstrap request protection

`/pair/*` and `/auth/login/*` can't need a login session's CSRF token, because there's no
login session yet. Instead, every one of them requires:

- an `Origin` exactly matching `publicOrigin`;
- `Content-Type: application/json`, which other origins can't send without a CORS preflight
  that's never granted;
- a request body within a small limit.

On top of that, each step also requires one of:

- the pairing secret (`T`, then `C` plus a device signature), or
- the pre-auth cookie bound to the server-held challenge.

The exception is `POST /auth/login/start`, which issues the pre-auth cookie and so can't
require one. It gets the origin, JSON, size and rate-limit checks only. It grants nothing:
it only allocates a bounded, expiring challenge.

### Login session rules

- **Every** authenticated HTTP request and **every** WebSocket message looks up its login
  session by ID. A live session is required, not just a valid cookie at upgrade. So
  revocation also applies to HTTP keep-alive connections and already-open sockets.
- **Idle and absolute timeouts.** Activity is authenticated HTTP calls and user-originated
  WebSocket messages: input, resize, take-control, and a heartbeat the page sends on pointer
  and key events (at most one per 30 s). Output acks don't count. `session-expiring` is sent
  2 minutes before idle expiry.
- **CSRF.** Every non-GET `/api` request needs the session's CSRF token in an `X-AO-CSRF`
  header and an exact `Origin` match. That includes `POST /api/ws-ticket`.
  - A browser's `WebSocket` constructor can't send custom headers, so the upgrade doesn't
    use the CSRF header. It's authenticated by the cookie, an exact `Origin` match and the
    single-use ticket (see `ws.rs`).
- **After a page reload.** `GET /auth/session` takes the cookie and returns the CSRF token,
  the device name and both deadlines (idle and absolute). It doesn't count as activity. No
  CORS headers are ever sent, so another origin can't read the response. The page calls it
  on load; a 401 means the login screen.
- **Deadlines.** Every authenticated response carries the current deadlines in an
  `X-AO-Session-Deadlines` header, and WebSocket messages carry them too. The page uses them
  for local expiry (see Frontend).
- **Limits.** At most 32 login sessions; the oldest is evicted, and the eviction is audited.

### Revocation, logout and emergency disconnect

One routine, `end_session(id, reason)`, runs under the auth mutex. It:

1. closes the session's access gate, waiting for any admission holding the read lock (those
   are short and never do I/O);
2. removes the login session and every WebSocket ticket issued to it;
3. cancels that session's HTTP requests still waiting for an operation slot. They return 401.
4. signals that session's sockets over a watch channel. Each socket task then detaches all
   its subscribers, releases any control it holds (control returns to the desktop) and
   closes with a reason code. Because the gate is already closed, any input the socket reads
   in the meantime is rejected.

Every path that removes access uses one of two building blocks.

`end_session` ends one login session (above). The **epoch reset** does everything below under
one hold of the auth mutex:

- increments the epoch, which invalidates every challenge, nonce, ticket and pairing
  request, including approved ones that are mid-registration or `Finishing`;
- runs `end_session` on every session.

| Event | In memory, at once | Persisted afterwards |
|---|---|---|
| Logout | `end_session(own)` | — |
| Revoke session | `end_session(that one)` | — |
| Revoke device | Marks the device revoked in memory, cancels its pending ceremonies and ends its sessions | device `revoked` |
| Revoke all devices | Marks every device revoked, plus an **epoch reset**, so a pairing approved but not yet finished can't create new access | all devices `revoked` |
| Disable (settings toggle) | Epoch reset, then server stop | `remote.enabled = false` |
| Server restart (origin, bind or TLS change) | Epoch reset, then stop, then start with the new settings | the new settings |
| Emergency disconnect | Described below | `remote.enabled = false` |
| App exit | Everything in memory is gone | — |

**Server stop** (used by disable, restart and emergency disconnect):

1. stops accepting connections;
2. closes every WebSocket;
3. aborts in-flight HTTP connections. Operations already executing are allowed to finish
   (see `api.rs`).
4. detaches every remote subscriber (`SessionManager::detach_remote_all`).

**Emergency disconnect** does everything in memory first, and never waits on the disk to cut
off access:

1. Sets an in-memory `disabled` flag; the router answers every request with 503 from then on.
2. Runs an epoch reset.
3. Stops the server.
4. Only then, on a blocking thread, tries to persist `remote.enabled = false`.

The desktop then reports one of two outcomes:

- "Remote access is off and will stay off after restart."
- "Remote access is off now, but this couldn't be saved: <error>. It will turn on again the
  next time the app starts unless you turn it off in Settings." The tray shows the same
  warning. The app never claims restart protection that wasn't written.

Devices stay `active`. Agents and processes are untouched. It's available from settings and
the tray. Turning remote access back on is a deliberate desktop action.

**Race rules.** These follow from the auth mutex, the access gates and the per-message
checks.

- **Login or registration vs. revocation.** One finishing after a revocation or an epoch
  change fails. One that finished before it created a session, and the revocation then ends
  that session.
- **WebSocket upgrade vs. revocation.** The upgrade consumes its ticket under the mutex. A
  ticket that's missing, used, or belongs to a dead session is rejected. An upgrade that wins
  the race is registered with its session before the 101 response, so the revocation's
  signal reaches it.
- **Input vs. revocation.** Admission does all of these as one step, while holding the
  session's gate read lock and the terminal's control lock:
  1. the gate is open;
  2. this socket holds control;
  3. the terminal's remote input budget has room (below);
  4. the bytes are handed to the PTY input queue.

  Once `end_session` returns, no further remote input is admitted. Input admitted before it
  can't be recalled. It's bounded by the remote input budget (64 KiB per terminal), which
  covers both bytes waiting in the queue and the chunk the writer thread is currently
  writing. This is documented.
- **Remote input budget.** Each terminal counts remote bytes not yet written to the PTY.
  - Admission adds to the count without blocking. The writer subtracts a chunk once its
    `write_all` returns.
  - If a message doesn't fit, it's rejected whole, with the error `input-backpressure`. It's
    never truncated or held back. The page shows "The terminal isn't accepting input" and
    drops that input.
  - A child that never reads therefore holds at most 64 KiB of remote input.
  - Desktop input is not counted against this budget; the desktop's behavior is unchanged.

### `api.rs`

`POST /api/invoke/:command` takes a JSON body. It dispatches through an allowlist to
`SessionManager` and module functions. Errors are mapped like `commands::user_error`.

| Allowed remotely | Desktop-only |
|---|---|
| `get_tree`, `list_providers`, `list_sessions`, `get_settings`, `get_platform_info` | `set_settings` |
| `create_agent`, `update_agent`, `start_agent`, `remove_agent` | `delete_project`, `delete_workspace` |
| `create_project`, `update_project` | `preview_worktree_removal`, `remove_worktree`, `prune_worktrees` |
| `create_feature`, `rename_feature`, `delete_feature` | `quit_app`, `set_attention_focus` |
| `create_workspace`, `update_workspace` | every remote-admin command |
| `create_worktree`, `import_worktree`, `project_git`, `workspace_git` | |
| `stop_session`, `close_session` | |
| `workspace_changes`, `file_patch`, `file_sides` | `stage_paths`, `unstage_paths`, `commit`, `switch_branch`, `create_branch`, `fetch`, `pull`, `push`, `cancel_git_operation` |

As the trust-model decision says, the desktop-only column prevents accidents from a phone
(destructive deletes, app settings, Git changes) and keeps the remote-admin functions on the
desktop. It isn't an execution boundary. Sending a reference to an agent (Phase 8) is terminal
input, so it follows the control rules below and needs no command of its own.

A Rust test checks that every command in `generate_handler!` is either allowlisted or marked
desktop-only, so new commands can't slip through without a decision.

- **What remote clients can see.** Remote responses use the desktop's DTOs unchanged. That
  includes agent `env_overrides`, `extra_args` and session `args`, which can contain
  credentials. This is deliberate under the trust model, and it's documented in the settings
  UI. Remote responses never include device records, public keys, the audit log, pairing
  state, tokens, or other clients' login sessions. Remote-admin data reaches the desktop UI
  only, through Tauri commands.
- **Blocking work and authorization at execution time.** Auth, timers, sockets and shutdown
  run on async tasks and are never blocked by Git or process work. A remote operation goes
  through four stages:
  1. **Queue.** It waits for a slot from a semaphore of 4 executing operations. At most 16
     requests may wait in total, and at most 4 per login session. Beyond that the server
     answers 503 at once. While waiting, the request also watches its session's revocation
     signal, so revocation cancels it with 401.
  2. **Admission.** With the permit, it takes the session's gate read lock and re-checks that
     the gate is open, that the session hasn't expired and that the epoch is unchanged. Then
     it marks the operation started and releases the gate lock.
  3. **Execution.** The `OwnedSemaphorePermit` is **moved into the `spawn_blocking` closure**
     and dropped only when the operation returns. The limit of 4 therefore holds even after
     an HTTP timeout or a dropped connection. A running blocking task can't be cancelled
     anyway.
  4. **Boundary.** An operation that has passed admission runs to completion, even if access
     is revoked meanwhile. Each operation is one `SessionManager` call, for example a single
     `start_agent`. The audit log records it with the session ID. Nothing that hasn't
     passed admission runs after `end_session` returns.

  The HTTP response stops waiting after 60 s and returns "still running; refresh to see the
  result". The `config-changed` and `sessions-changed` events then report the outcome.
- HTTP bodies are limited to 256 KiB.

### `ws.rs`

`GET /api/ws` requires the login cookie, an exact `Origin` match and a ticket from
`POST /api/ws-ticket`. Tickets are single-use, expire after 30 s and are bound to the session.
Because of the ticket, a cookie alone can't open a socket.

- **Getting a ticket.** `POST /api/ws-ticket` is an ordinary CSRF-protected API call:
  `X-AO-CSRF`, exact `Origin`, cookie.
- **Sending it.** The browser sends the ticket as a WebSocket subprotocol:
  `new WebSocket(url, ["ao.v1", "ao.ticket." + ticket])`.
  - The ticket is 32 random bytes, base64url, which is valid subprotocol syntax.
  - The server consumes it, and answers with only `ao.v1` in `Sec-WebSocket-Protocol`.
  - The ticket never appears in the URL, so it's absent from request lines, proxy access
    logs and history.
  - The app's own request logging records neither headers nor query strings.
  - The docs tell users not to turn on header logging in their proxy. Even if they do, a
    logged ticket is already used up and expired.

Each page opens one socket that carries everything.

- **Server → client:**
  - events: `sessions-changed`, `config-changed`, `control-changed`, `terminal-resized`,
    `session-expiring`;
  - binary output frames, each prefixed with a **socket-scoped attachment ID**
    (`u32 attach | existing frame`).
- **Client → server:** `attach(sessionId) → attachId`, `detach`, `ack`, `input`, `resize`,
  `take-control`, `release-control`, `heartbeat`.
- **Attachment ownership.** Every socket keeps its own table,
  `attachId → (SessionId, subscriber)`. Clients name only their own `attachId`s. `ack`,
  `detach`, `input` and `resize` resolve through that table, so a client can never touch
  another socket's subscription or the desktop's. Raw subscriber IDs are per terminal, so
  they're never sent over the wire. Closing the socket detaches everything in its table.

**Resource bounds.** A remote client must not be able to exhaust desktop memory.

| Resource | Limit |
|---|---|
| Outbound queue per socket | 4 MiB of bytes, across frames and events |
| Inbound message size | 64 KiB (input ≤ 16 KiB each) |
| Remote input rate | 256 KiB/s per socket |
| Queued remote input per terminal | 64 KiB, including the writer's current chunk (see race rules) |
| Inbound messages per socket | 200/s, burst 400, for all types including ack, resize and heartbeat; resize ≤ 10/s |
| Attachments per socket | 8 |
| Sockets per login session | 4 |
| Sockets in total | 16 |
| Outstanding WebSocket tickets | 2 per session, 32 in total; issuing another fails |
| Pairing requests | 1 open |
| Login challenges | 64 outstanding, expired eagerly; at the cap, `login/start` returns 503 |
| Waiting HTTP operations | 16 in total, 4 per session (see `api.rs`) |
| Concurrent HTTP connections | 64; unauthenticated requests handled at once: 16 |
| Header read timeout, idle keep-alive | 10 s, 60 s |
| Ticket, nonce and challenge expiry | TTL, swept every 30 s |

Going over the message rate closes the socket with a protocol-violation code. Acks are
cumulative, so the client sends at most one per frame batch.

**Rate limits.** Token buckets, keyed as shown:

| Endpoint | Per key | Global |
|---|---|---|
| `POST /pair/claim` | 5/min per IP | 20/min |
| `POST /pair/status` | 1/s per pairing request | — |
| `POST /pair/register/*` | 5/min per pairing request | 10/min |
| `POST /auth/login/start` | 10/min per IP | 60/min |
| `POST /auth/login/finish` failures | 5 per 5 min per IP and per credential ID, then a backoff that doubles up to 15 min | 60/min |
| `GET /auth/session` | 30/min per session | — |
| `POST /api/ws-ticket` | 10/min per session | 60/min |
| `POST /api/invoke/*` | 20/s per session, burst 40 | 100/s |

- Per-IP and per-credential buckets live in fixed-capacity maps of 4,096 entries. When a map
  is full, the entry idle longest is evicted. If every entry is still active, new keys fall
  back to the global bucket alone, so memory stays fixed even if an attacker generates many
  IPs or credential IDs. The global buckets can't be spoofed.
- Per-pairing and per-session buckets are stored on the pairing request or login session
  itself, which is already bounded.
- Over a limit, the server answers `429` with `Retry-After`. The first hit per key per minute
  is audited, not every hit.

- **Outbound queue.** `WsSink::send` is non-blocking: it reserves bytes from the socket's
  budget, or returns false. The ack window alone doesn't bound remote memory. The ring-overtake
  path in `take_frames` (`terminal/session.rs`) resets `sent` and `acked` together, so a
  stalled socket would be handed another full window. Its earlier frames may still be queued.
  When the reservation fails, the subscriber is dropped and the socket closes as `slow
  client`. The page reconnects and replays from the ring. Events use the same budget.
- **Inbound abuse.** A message over the size limit closes the socket. So does an unknown
  message type or any protocol violation.
- The desktop's own subscribers keep today's behavior.

### `control.rs`

Each session has one controller, `Desktop | Remote(sessionId, socketId)`, starting as
`Desktop`. The controller lives with the session entry and is protected by the same lock used
for input and resize.

- **Atomic checks.** `write` and `resize` check the controller and act in one step under that
  lock. Anyone but the controller is rejected. Viewers' input is dropped, including both
  `onData` and `onBinary`.
- **What counts as desktop typing.** Only user input counts as desktop activity and can take
  control back: key events seen by `attachCustomKeyEventHandler`, a paste, or the explicit
  "Take back" button. Replies xterm.js generates itself (cursor reports, focus reports,
  device attributes) arrive through `onData` too. They're forwarded only while the desktop
  holds control, and they never reclaim it.
- **Desktop reclaim path.** This is separate from remote viewer mode, which drops all input.
  1. While a remote client has control, the desktop's key handler and paste handler set a
     one-shot `userIntent` flag. The next `onData`/`onBinary` consumes it.
  2. Input carrying the flag is sent as `write_input(data, userIntent: true)`. Unflagged
     input is dropped while the desktop isn't the controller.
  3. In the backend, `write` with `Origin::Desktop` and `userIntent` does three things in one
     step under the control lock: switches the controller to `Desktop`, broadcasts
     `control-changed`, and writes the data.

  So the first keystroke or paste both reclaims control and reaches the process. It's never
  lost, and nothing a remote client sent can come after it. The "Take back" button calls
  `take_control` without writing anything.
- **Remote take-over.** A remote client takes control if:
  - the desktop holds it and has sent no user input for 5 s; or
  - another remote client holds it and that client has released it or been idle for 5 s.

  The previous holder becomes a viewer and sees a notice. Take-over requests are limited to
  one per 2 s per socket.
- **Disconnect recovery.** If the controller's socket closes, or its login session expires or
  is revoked, control returns to the desktop. The desktop refits and resizes the PTY to its
  pane.
- **Dimensions.** `AttachInfo` gains `cols` and `rows`. Every PTY resize, not only control
  changes, is broadcast as `terminal-resized { session, cols, rows }` to the desktop and to
  remote viewers. A viewer renders at those dimensions, scaled to fit its pane.

### `audit.rs`

Writes `remote_audit_log` rows for these events:

- server start, stop and startup failure; emergency disconnect;
- pairing offered, claimed, approved, denied, expired and completed;
- login success and failure (with the reason class);
- rate-limit hits, slow-client and protocol disconnects;
- login session expiry, revocation and eviction; device revocation;
- WebSocket connect and disconnect, and control changes.

Each row has a timestamp, an event enum, a device ID, the reported IP and a short detail.
The detail comes from fixed strings or a sanitized device name.

It never records input, output, command bodies, request bodies, tokens, secrets, challenges,
credential material, environment values or arguments. A test checks this. The table keeps
only the newest rows (about 10k).

### Shared state and conflicts

- Every configuration change, from the desktop or remotely, bumps a revision. It emits
  `config-changed { revision }` both to the Tauri event and to every remote socket. Clients
  then re-read `get_tree`. Today's re-read on window focus stays.
- **Optimistic concurrency.** `projects`, `features`, `workspaces` and `agents` gain a
  `version` column (migration `0002`). Update and rename commands send the version they edited.
  The repository updates `WHERE id = ? AND version = ?` and increments it. A mismatch returns
  "This was changed elsewhere; reopen it to see the latest", and the dialog stays open. The
  desktop uses the same rule.

### Changes to existing code

- **`TerminalSession` / `SessionManager`:**
  - Subscribers record an origin: `Desktop` or `Remote(socket)`. **The page-load
    `detach_all` detaches only desktop subscribers.** Today a desktop reload would cut off
    every remote view.
  - Add `detach_remote(socket)` and `detach_remote_all`.
  - The PTY input queue stays an unbounded `mpsc` for desktop input. Remote input is admitted
    against a per-terminal byte counter, an `AtomicUsize` shared with `write_loop`. The
    writer decrements it after each chunk, using the chunk's tag. This bounds remote input
    without changing desktop behavior. The startup cursor reply from `read_loop` is
    unaffected.
  - `attach`, `detach`, `ack`, `write` and `resize` take the caller. Desktop calls pass
    `Origin::Desktop`. Remote calls arrive only through the socket's attachment table.
  - `write` and `resize` go through the control check.
  - `AttachInfo` gains the size.
  - Resizes emit `terminal-resized`.
- **`commands/sessions.rs`:** passes `Origin::Desktop`. `write_input` gains `userIntent`.
- **`lib.rs`:**
  - Builds the `RemoteServer` and starts it if `remote.enabled`. A start failure is logged
    and shown, never fatal.
  - Fans `SessionEvents` and the new events out to remote sockets.
  - Adds a tray icon (Tauri `tray-icon` feature) with Show, Remote access on/off, Emergency
    disconnect and Quit.
  - While remote access is enabled, closing the window hides it to the tray instead of
    starting the quit flow. Quitting from the tray keeps the existing confirmation.
- **New `commands/remote.rs`** (desktop-only):
  - get and set remote settings, start and stop the server;
  - create a pairing (returns the QR SVG, expiry and live status), approve or deny it;
  - list devices and login sessions; revoke a session, a device, or everything;
  - emergency disconnect, and read the audit log.

  New events: `remote-pairing-request` and `remote-changed`.
- **Migration `0002_remote.sql`:**
  - `remote_devices`: as above, with `UNIQUE(credential_id)`;
  - `remote_audit_log`;
  - `version` columns on the four configuration tables.

## Frontend

- **`src/services/transport.ts`:** `invoke`, `listen` and `openTerminalStream`, with two
  implementations chosen once at startup: Tauri when it's present, otherwise HTTP plus the
  WebSocket. The existing `services/*.ts` import from it instead of `@tauri-apps/api/core`.
  Their call sites stay the same.
- **`TerminalView.svelte`:**
  - Takes the stream abstraction instead of `Channel`.
  - In viewer mode it ignores both `onData` and `onBinary` and doesn't fit the PTY to its
    pane. It uses the broadcast cols/rows, scaled to fit.
  - Shows a bar: "Viewing — Take control" for viewers, and "Remote client has control —
    Take back" on the desktop.
  - On the desktop, while a remote client has control, tags the next input after a user key
    or paste with `userIntent` (see `control.rs`). Other input is dropped while not in
    control.
- **Reconnecting (remote only):**
  - Retries with exponential backoff from 1 s up to 30 s, with jitter. Each attempt gets a
    fresh ticket; a 401 means the login screen.
  - On reconnect, re-attaches visible terminals with a fresh replay (the xterm instance is
    reset) and re-reads the tree and sessions.
  - While disconnected, terminals are read-only and show "Reconnecting…". **Input typed
    during an uncertain disconnect is discarded and never replayed.** Control isn't
    reclaimed automatically.
- **Remote-only screens (`src/features/remote/`):**
  - A Login view with a passkey button.
  - A Pair view: reads `#pair=` and immediately removes it with `history.replaceState`. It
    creates the device key, asks for a device name, shows the match code, waits for
    approval and registers the passkey.
  - A logout button.
  - **After a reload,** the page calls `GET /auth/session` for the CSRF token and deadlines
    before showing anything.
  - **Local expiry.** The page keeps the newest idle and absolute deadlines from response
    headers and WebSocket messages, and runs a local timer. When either deadline passes, it
    clears itself as described next, whether or not it can still reach the server. A
    disconnected page doesn't wait for a `session-expiring` message that may never arrive.
    Clock skew is handled by converting deadlines to "seconds remaining" when they're
    received, and the timer fires 5 s early.
  - **On logout, expiry or revocation,** the page calls `location.replace('/')`. That drops
    every xterm buffer, every store and the in-memory secrets. The server answers logout with
    `Clear-Site-Data: "cache"`. It doesn't send `"storage"`, which would delete the device
    key.
- **Hidden when remote:** `App.svelte` window close handling, quit, desktop-only settings
  sections, destructive menu items and Git write actions. `FolderInput` falls back to a plain
  text field.
- **Phone layout.** The app has no responsive CSS today: no `@media` rules, and a fixed 280px
  sidebar in `App.svelte`. A narrow window (820px or less) gets:
  - **One pane at a time.** Split presets are hidden. Layout is already stored per browser, so a
    phone doesn't change the desktop's arrangement.
  - **A drawer sidebar** that opens from a button and closes when something is selected.
  - **A menu button on each tree row.** The tree's actions are right-click only
    (`oncontextmenu` in `Sidebar.svelte`), and phones have no right click. The row gets a visible
    `⋯` button on touch screens. Long-press is avoided because it conflicts with text selection.
  - **A one-line Git summary** in place of the 34vh Git panel. It opens the Changes pane, which
    already defaults to Git output in a narrow pane (Phase 8), and CodeMirror doesn't download
    unless the user asks for the highlighted view.
  - **Readable terminals in viewer mode.** On a phone, a viewer keeps a readable font and scrolls
    sideways instead of scaling the whole terminal to fit. Taking control fits the PTY to the
    phone, as it does for any controller.
  - **A key bar above the on-screen keyboard** while in control: Esc, Tab, Ctrl+C, arrows and
    Enter, which phone keyboards lack or hide and agent CLIs need. It sends through the same input
    path as typing, and uses `visualViewport` to stay above the keyboard.
  - **Touch basics:** dialogs fit the screen width, nothing relies on hover, `pointer: coarse`
    targets are at least 44px, and safe-area insets are respected.
- **Desktop additions:**
  - a Remote access settings section: enable, bind, public origin with its RP-ID warning,
    proxy hops, timeouts and TLS files, with plain wording about the trust model and network
    privacy;
  - a Pair device dialog with the QR code, a countdown and live state;
  - an approval dialog showing the match code;
  - a Devices list ("browser installations") and a Sessions list, with revoke, revoke all
    and Emergency disconnect;
  - an audit log viewer.

## Sub-phases

Each sub-phase ends with a report, like Phases 1–6. Protections and the kill switch come
before any terminal is reachable.

1. **7a: secure skeleton.**
   - Server start/stop, settings, the startup-failure path.
   - Security headers, request limits, the trusted-proxy parsing.
   - The auth state machine: pairing, device keys, passkeys, login sessions, timeouts,
     bootstrap/CSRF/origin checks, rate limits, revocation and the epoch.
   - Emergency disconnect (settings button), the audit log, and the desktop pairing,
     approval, devices and sessions UI.
   - Only `/auth/*`, `/pair/*`, a `whoami` endpoint and static assets are served.
2. **7b: API and shared UI.**
   - The command allowlist, `spawn_blocking` with a concurrency limit, `config-changed` and
     optimistic concurrency.
   - The transport abstraction, the remote screens, reconnecting, and clean-up on logout.
   - The phone layout, except for its terminal parts.
3. **7c: terminals.** Origin-aware subscribers, WebSocket tickets and multiplexing, the
   attachment tables, the byte-bounded `WsSink`, slow-client disconnects, the control model,
   size broadcasts and viewer mode, including the phone viewer and key bar.
4. **7d: operations.** Tray and close-to-tray (the tray also gets Emergency disconnect),
   optional direct TLS, and docs: `architecture.md`, `decisions.md`, `testing.md` checklist,
   and moving remote access from SPEC §12 into the schedule.

## Verification

### Rust unit tests

- Allowlist coverage.
- Every pairing state transition and every rejected transition.
- Token, continuation-secret, challenge and ticket reuse and expiry, using an injected clock.
- Idle and absolute expiry.
- The rate limiter, and `proxyHops` parsing, including spoofed left-hand entries.
- Origin, Content-Type and CSRF rejection on bootstrap and authenticated routes.
- Control transitions:
  - desktop and remote take-over;
  - a generated reply not reclaiming control, while a user-intent keystroke both reclaims
    control and is written;
  - release on disconnect.
- Device signatures: the wrong purpose, origin, context or nonce is rejected; so is a reused
  nonce, a DER-encoded or wrong-length signature, and a WebAuthn signature presented as a
  device signature.
- Rate-limit maps stay at their fixed size under 100k distinct keys, and fall back to the
  global bucket when full.
- Ticket, challenge and waiting-request caps return the specified errors.
- Version conflicts.
- Audit rows contain no secrets or payloads.

### Real WebAuthn ceremony tests

These use the software authenticator from `webauthn-authenticator-rs`, with no session
injector. Each of these must be rejected:

- a replayed assertion and a reused challenge;
- the wrong origin and the wrong RP ID;
- UV not set;
- a passkey from device A with device B's key, and a passkey with no device signature;
- a duplicate credential ID;
- completion after deny, cancel, expiry, revocation or emergency disconnect.

### Integration tests (`src-tauri/tests/remote.rs`)

These start the server on an ephemeral loopback port with real terminal sessions.

- Unauthenticated `/api/*` and WebSocket requests get 401/403, and a bad `Origin` is rejected.
- Ticket reuse is rejected.
- An attached WebSocket receives replay frames from a `cmd`/`sh` session.
- A viewer's input is rejected.
- Another socket's `attachId` can't be used.
- A desktop page reload leaves remote subscribers attached.
- **Revocation races.** Barrier-driven loops race revocation against login finish, WebSocket
  upgrade and an input stream. Afterwards, no authenticated request or message succeeds, and
  the socket is closed.
- An HTTP keep-alive connection loses access on its next request after revocation.
- **Queued operations.** With all 4 slots occupied by slow operations, a queued
  `start_agent` from a session that is then revoked never runs and gets 401. With HTTP
  timeouts forced, at most 4 operations ever run at once.
- **Revoke all during pairing.** A pairing approved but still registering, and one in
  `Finishing`, both fail after "Revoke all devices", and no device row ends up active.
- **Remote input budget.** A child that never reads stdin (for example `sleep`) receives
  repeated remote input. Admitted bytes stop at 64 KiB, and further messages get
  `input-backpressure`. Revocation while input is waiting admits nothing more, and process
  memory stays flat.
- **Persistence failures.** The database is made read-only, or its write lock is held by
  another connection. Emergency disconnect, revoke device and disable still cut off access
  immediately, and the desktop shows that the change wasn't saved. Emergency disconnect
  returns well before the 5 s busy timeout. After a restart with the failed write, the
  warning was accurate.
- **Slow client.** A socket that stops reading during a 100k-line flood is disconnected
  within its byte budget. Process memory stays bounded, and other views and sessions keep
  streaming.
- Oversized messages and too many attachments or sockets are rejected.
- **Emergency disconnect** closes every socket and persists `enabled = false`, and all
  sessions keep `running`. A restarted app doesn't serve remote access.
- A remote server that fails to start leaves the desktop commands working.

### Frontend and gates

- vitest for transport selection, WebSocket frame demultiplexing, and the reconnect state
  machine (discards input, never replays it).
- **Browser tests** (headless Chromium via Playwright, a new dev dependency recorded in
  `decisions.md`, run against the real server):
  - The bundle loads under the production CSP with no violations.
  - A real `WebSocket` connects with the subprotocol ticket and receives frames. A reused
    ticket or a cross-origin page fails.
  - Pairing and login work with Chromium's virtual WebAuthn authenticator, over CDP.
  - After a reload, the page gets its CSRF token from `/auth/session`.
  - A page cut off from the network clears itself once its local deadline passes.
  - At 390×844 with touch emulation: the page never scrolls sideways; the drawer, tree row menus,
    dialogs and Changes pane all work; and CodeMirror's chunk isn't requested until the highlighted
    view is chosen.
- `npm run check`, `npm run lint`, `npm run test`, `cargo fmt`,
  `cargo clippy -- -D warnings` and `cargo test`.

### Manual (recorded in `docs/testing.md`)

1. Expose the server with `tailscale serve --bg http://127.0.0.1:47821`.
2. Pair a phone from the QR code, compare match codes, approve on the desktop, and log in with
   Face ID or Touch ID. Do the same with Windows Hello on a second PC.
3. Confirm that a passkey synced to a third, unpaired browser can't log in.
4. Watch one Claude session from the phone and the desktop at once. Take control on the
   phone, then take it back by typing on the desktop. Check that the phone renders at the
   desktop's size after each resize.
5. Leave the browser idle for more than 20 minutes. It should be logged out, its view should
   be cleared, and the agent should still be running.
6. Revoke the device while its terminal is open; the socket should close at once.
7. Use Emergency disconnect. Agents should keep running, and remote access should stay off
   after restarting the app.
8. Close the window and check that the tray keeps the app and server running.
9. On a real phone: review a diff as Git output, send a hunk to an agent after taking control, add
   a request using the on-screen keyboard and the key bar, and create an agent from a tree row menu.
