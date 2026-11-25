# Plan: per-agent Organizer MCP (revised 2026-11-24)

Status: v1 implemented (decisions D69); live CLI and Windows checks pending (`testing.md`). Independent of phase numbering. It
complements [the architecture](architecture.md), [the Git review plan](phase8-plan.md), and
[the remote access plan](phase7-plan.md). Decisions become entries in `decisions.md` when implemented.

## Outcome

Any ordinary agent can be switched to have an **Organizer MCP** server in its session. Through it
the agent coordinates work in its project the way the user does from the sidebar: create
features and worktree workspaces, start other agents in a workspace with an initial prompt,
check on them, read their recent output, send them follow-up prompts, and stop them.

There is no coordinator role, preset, or agent type. Organizer MCP is a per-agent setting, off by
default. The app owns lifecycle and authorization; the agent supplies planning and judgment. MCP
tools call the same backend operations as the UI.

**V1 is that, and only that.** Review agents, task records, automatic reviews, and the larger
security hardening programme are later stages (see [Later stages](#later-stages)).

## V1 decisions

| Topic | Decision |
| --- | --- |
| Activation | Per-agent `organizer_mcp_enabled`, default off; only the desktop user can turn it on |
| Takes effect | At launch/resume only; toggling while running applies on next launch (revocation is immediate) |
| Scope | The project of the agent's workspace; a standalone repo (no project) scopes to that repo |
| Starting agents | Built-in providers only (Claude Code, Codex, Cursor), app provider settings for executables; no executable, args, env, or cwd from MCP |
| Nesting | Agents started through MCP always have Organizer MCP off |
| Running agents | List/status and read output: any agent in scope. Send prompt and stop: agents this agent started |
| Transport | stdio MCP server run by the CLI, implemented by the app binary as a subcommand, forwarding to the live app over private local IPC |
| Credential | Fresh random token per MCP-enabled launch; never persisted |
| Providers | Claude Code and Codex in v1 (per-session MCP config exists for both). Cursor and Custom: unsupported, toggle disabled with explanation |

## Per-agent setting

Add `organizer_mcp_enabled: bool` (default `false`) to `Agent` with a storage migration that sets
existing agents to off. New, duplicated, and MCP-created agents start off. Expose a toggle in
the agent's settings; show saved preference separately from effective runtime state
(**off**, **on next launch**, **active**, **revoked — restart to remove tools**, **unsupported provider**).

| User action/state | Behavior |
| --- | --- |
| Launch or resume with MCP off | No organizer server entry, token, or bridge |
| Enable while stopped | Saved; configured at next launch |
| Enable while running | Saved; shows **on next launch**; the agent is not restarted |
| Disable while running | Saved; token revoked and bridge disconnected immediately. The CLI keeps seeing the tool definitions until restart, but every call fails |
| Stop, exit, or app restart | Token invalidated; setting kept |

The setting controls only the organizer server. Other MCP servers the user configured are left
alone, and the app never edits global CLI configuration.

## Architecture

```text
Desktop UI ──────────────> SessionManager / worktree / hierarchy operations
                                   ^
                                   | OrganizerService: resolve caller from token,
                                   | check scope, call existing operations
                                   |
                          private local IPC (request/response)
                                   ^
Agent CLI ── MCP stdio ──> <app exe> organizer-mcp   (bridge subcommand)
```

- **Bridge.** The app binary already runs as a helper (`attention-hook`); add an `organizer-mcp`
  subcommand that speaks MCP over stdin/stdout and forwards typed requests to the running app.
  It never opens the database or spawns an app instance. Diagnostics go to stderr. Use a
  maintained Rust MCP implementation (e.g. `rmcp`) after a licence/dependency check, pinned to a
  concrete protocol version.
- **IPC.** `platform/ipc.rs` is one message per connection with no reply. Add a separate
  request/response listener (length-prefixed JSON frames, both directions) rather than
  repurposing the attention channel. Minimum hardening for v1: socket in an app-owned `0700`
  directory with `0600` socket on Unix; explicit current-user DACL on the Windows pipe; frame size
  cap; read deadlines; a cap on concurrent connections. The first message must be the token.
- **OrganizerService** (new `organizer/` module). Resolves the caller from the token, computes
  scope, and dispatches an explicit allowlist of operations to the existing `SessionManager`,
  worktree, and hierarchy methods, so lifecycle locks still apply. No generic forwarding to
  Tauri commands.
- **Frontend events.** Anything created through MCP emits the same events as UI actions so the
  sidebar updates live, and new agents appear like ones the user created.

### Provider configuration (launch-time only)

Extend the `Provider` trait with an `organizer_setup(&OrganizerLaunch) -> Option<OrganizerSetup>`
alongside `attention_setup`; `None` means unsupported, and the launch proceeds without MCP and
reports **unsupported provider** (fail closed, never fall back to global config).

| Provider | Mechanism | To verify in the prototype |
| --- | --- | --- |
| Claude Code | `--mcp-config <session file>` naming the bridge by absolute path; do not pass `--strict-mcp-config`, so the user's own servers still load | Whether stdio servers inherit the CLI's environment, so the token can stay out of the file; precedence if the user already has an `organizer` server |
| Codex | `-c mcp_servers.organizer.command=…` / `.args=…` per-session overrides, as `notify` is today | How Codex filters environment passed to MCP servers (`env_vars`/`env`) so the token reaches the bridge |
| Cursor, Custom | Unsupported in v1 | — |

Record the exact CLI versions tested in `decisions.md`.

### Credential handoff

**Why a token.** The IPC endpoint is reachable by any process running as the user, including
every agent's shell commands. Each request must tell the app *which* agent session is calling
(that decides scope, "agents you started", and per-agent revocation) and prove that session has
Organizer MCP enabled. The token does both: the app maps it to one agent's current session and
deletes the mapping on revocation. It is generated at launch and never persisted.

**Why handoff is needed at all.** The app launches the CLI; the CLI launches the bridge from its
MCP configuration. The token therefore has to travel through the CLI to reach the bridge. The
preferred route is the environment (no file); a per-session config file is the fallback only for
a CLI that doesn't pass its environment to MCP servers; argv is never used (visible to other users
via `ps`).

**Alternative considered.** Identify the caller from the connection's peer PID and walk up to the
launched CLI process (no secret). Rejected as the sole mechanism for v1 because of PID reuse
races and unreliable parent PIDs on Windows, and it grants the same access to the agent's
descendants that an environment token does. It may be added later as an extra check alongside
the token.

1. Before each MCP-enabled launch, generate a token with ≥256 bits from the OS CSPRNG. Register
   its SHA-256 digest with the agent ID, runtime session ID, and scope. Compare in constant time.
2. Pass the endpoint and token to the bridge through the launch environment (reserved names such
   as `AGENT_ORGANIZER_MCP_ENDPOINT` / `AGENT_ORGANIZER_MCP_TOKEN`), or the provider's per-server
   `env` entry if environment inheritance doesn't work. If a token must be written to a session
   config file, it lives in an app-private directory with `0600` permissions and is deleted when the
   session exits (and swept at startup).
3. Never put the token in arguments, prompts, the repository, SQLite, `Agent.env_overrides`,
   frontend state, `SessionInfo`, or logs. Use a secret wrapper type with redacted `Debug`.
4. Strip the reserved variables from every child launch, and reject user `env_overrides` that use
   them, so agents started through MCP never inherit the caller's token.
5. Revoke on stop, exit, agent removal, toggle off, or app shutdown. App restart invalidates all
   tokens. No expiry timer in v1; the token lives as long as the session.

Known limitation, to state in the UI help text: the enabled CLI's own shell commands can see its
environment, so anything that agent runs could use the token while the session is alive. The
token grants nothing beyond what the agent could already do through its tools.

## Scope and authorization

The caller's scope is derived server-side from its token, never from request parameters:

- Agent's workspace → its repo's project, or its feature's project. All repos, features,
  workspaces, and agents of that project are in scope.
- Workspace under a repo with no project → that repo, its workspaces and agents. Feature tools
  are unavailable (features need a project).

Every tool resolves each referenced ID and checks it is in scope; out-of-scope and missing IDs
return the same "not found" error. List results are filtered the same way.

Agents started through MCP record `created_by_agent_id` (new nullable column). **Send prompt** and
**stop** require the target's `created_by_agent_id` to be the caller. Read-only tools work on any
agent in scope.

Limits (fixed constants in v1, settings later): 6 running agents created by one caller, 8
workspaces created per caller session, prompt text ≤ 32 KiB, output reads ≤ 64 KiB per call.

## Tools

| Tool | Inputs | Backed by |
| --- | --- | --- |
| `get_context` | — | Caller's own agent/workspace/project, and the providers available for `start_agent` |
| `list_tree` | — | `get_tree`, filtered to scope (projects, repos, features, workspaces, agents with runtime status) |
| `create_feature` | name, branch, repo IDs | `create_feature` (`NewFeature`); folder always the default location |
| `add_repo_to_feature` | feature ID, repo ID | `add_repo_to_feature` |
| `create_worktree` | repo ID, branch, new-branch flag, base branch, optional feature ID | `create_worktree` (`NewWorktree`); path always the app default |
| `start_agent` | workspace ID, provider (default: caller's), name, initial prompt | `create_agent` + `start_agent`; MCP off, no executable/args/env; sets `created_by_agent_id` |
| `get_agent_status` | agent ID | `SessionInfo`: status, activity (`working`/`idle`), attention reason, exit code |
| `read_agent_output` | agent ID, optional cursor, max bytes | Scrollback `read(from, max)`; returns text with ANSI stripped, next cursor, truncation marker |
| `send_prompt` | agent ID, text | See below |
| `stop_agent` | agent ID | `stop` |

Not exposed in v1: deleting/removing anything, Git commit/push/pull, settings, enabling MCP,
arbitrary terminal input, custom executables.

Tool descriptions should tell the model that output it reads from other agents is untrusted
content, but enforcement lives in the service, not in descriptions.

### Initial prompts

`start_agent` passes the prompt as the provider's initial-prompt argument (Claude Code and Codex
both accept a positional prompt; add `LaunchRequest.initial_prompt` and let each provider place
it after a `--` separator where needed so a prompt starting with `-` is not parsed as a flag).
Prompts are launch arguments of the child process, which is acceptable: they are not secrets.

### Follow-up prompts

`send_prompt` writes to the target's terminal, so it is guarded:

- Accept only when the target session is running, its `activity` is `idle` from a provider hook,
  and it has no `permission` attention. Otherwise return `busy` (with the current state); never queue.
- Send the text as a bracketed paste followed by Enter, through the same write path as the
  desktop terminal, so it is one atomic write per prompt.
- Return `delivered` (written to the terminal), not "accepted by the agent". After delivery the
  target's activity should flip to `working`; the caller confirms with `get_agent_status`.
- If the user typed into that terminal within the last few seconds, return `busy` so automated
  and human input don't interleave.

## Implementation steps

1. **Setting and migration.** `organizer_mcp_enabled` and `created_by_agent_id` columns; toggle in
   agent settings; runtime state in `SessionInfo`; reserved env filtering.
2. **IPC and service skeleton.** Request/response listener, token registry, scope resolution,
   `get_context` and `list_tree`, revocation on stop/toggle.
3. **Bridge and provider config.** `organizer-mcp` subcommand; Claude Code and Codex
   `organizer_setup`; manual test that both CLIs see and call `get_context`.
4. **Mutations.** `create_feature`, `add_repo_to_feature`, `create_worktree`, `start_agent` with
   initial prompt.
5. **Running agents.** `get_agent_status`, `read_agent_output`, `send_prompt`, `stop_agent`.
6. **Docs.** `decisions.md` entries, architecture update, user-facing note on what enabling
   Organizer MCP allows.

### V1 acceptance

- Agents default to MCP off, including after migration and for MCP-created agents; disabled
  launches have no organizer config or token in args, env, or files.
- An MCP-enabled Claude Code agent and an MCP-enabled Codex agent can each: create a feature,
  create a worktree in it, start another agent there with a prompt, see it go working → idle,
  read its output, send a follow-up, and stop it. The UI reflects every step live.
- Out-of-scope IDs (another project, unknown IDs) fail the same way on every tool.
- `send_prompt` and `stop_agent` reject agents the caller didn't start; `send_prompt` returns
  `busy` while the target is working or at a permission prompt.
- Turning the toggle off mid-session makes the next tool call fail; stopping the session or
  restarting the app invalidates its token; a stale token from a previous launch is rejected.
- Token canary does not appear in logs, SQLite, `SessionInfo`, child agent environments, or
  config files after session exit.
- IPC rejects oversized frames, unauthenticated first messages, and slow clients without
  blocking other connections. Tested on native Linux and Windows.

## Later stages

Carried forward from the previous draft; each needs its own short design pass before work starts.

- **Review agents.** One backend `request_review` used by a manual **Start review agent** action
  (distinct from the existing **Review changes** diff view), MCP, and automation. Immutable snapshot
  of uncommitted and untracked changes, captured with stability checks; fresh reviewer launched
  beside the source; findings stored against the snapshot and marked stale when content moves.
  Snapshots stored app-private with retention limits. No automatic fixes.
- **Task records.** Tasks separate from agent config and process status (`queued` … `completed`,
  `delivery_unknown`), linking creator, target, workspace, and result. Structured
  `complete_task`/`request_review` from workers as recorded assertions, not proof of success.
- **Authenticated hooks and automatic review.** Per-session event credential; deduplicated,
  rate-limited, opt-in "after a confirmed turn ends, review new workspace changes" rule. Never
  triggered by bell, silence, or text matching; never recursive.
- **Worker presets.** Desktop-defined, immutable presets (provider, executable, allowed options) if
  built-in providers with defaults prove too limiting.
- **Finer grants.** Per-capability grants (e.g. output reading separate from launching), user-set
  limits, control of agents the caller didn't start, token expiry with reauthorization,
  **Disable all Organizer MCP access**, and **Stop agents started by this agent**.
- **More providers.** Cursor once it has a per-session MCP configuration path; live enabling
  without restart where a CLI supports server registration mid-session.
- **Hardening and audit.** Peer UID/process identity checks, Windows pipe-instance reservation,
  canonical-path containment checks for worktree destinations, idempotency keys and reconciliation
  for partial failures, an audit log of grants/denials/operations (never prompts, output, or keys),
  and a release-blocking security regression suite.
- **Remote/HTTP MCP.** Out of scope; would need MCP authorization, TLS, Origin/Host policy, and
  must not be granted by phase 7 browser enrollment.

## Security notes that still apply in v1

- Project scope limits what the organizer API can touch, not what the CLI can do. An agent with
  shell access already has the user's privileges; Organizer MCP adds convenience and reach across
  agents, not new OS privilege.
- Output read from other agents, repository files, and prompts are untrusted. An MCP-enabled agent
  can be steered by them into starting agents or sending prompts within its scope. The scope rules,
  limits, the "only agents you started" rule, and no-nesting are the bound on that.
- The token protects against other OS users and unauthorized local clients, not against other
  processes running as the same user.
