# Plan: per-agent Organizer MCP and review automation (2026-11-05)

Status: proposed design; no implementation in this change. This plan is independent of phase
numbering. It complements [the architecture](architecture.md), [the Git review plan](phase8-plan.md),
and [the remote access plan](phase7-plan.md). Decisions become entries in `decisions.md` when implemented.

## Outcome and recommended defaults

An ordinary agent can optionally coordinate work through organizer tools: create feature groups,
create worktrees, start workers, send prompts, inspect progress, and request reviews. There is no
coordinator role, preset, or distinct agent type. Organizer MCP is an optional capability of any agent,
controlled per agent by the app and disabled by default.

The app owns lifecycle, authorization, task records, and automation. The agent supplies planning
and judgment. Manual actions, MCP requests, and automation invoke the same backend operations.

Recommended first release:

- Local, app-launched agents only. MCP over stdio through a bundled bridge to the live app.
- **Organizer MCP** defaults to off for every agent; disabled launches receive no organizer server
  configuration, tools, bridge, or credential.
- A fresh, private credential for each MCP-enabled launch, supplied automatically by the app.
- Project-scoped grants and desktop-controlled worker presets; no generic shell/terminal-write tool.
- Manual **Start review agent** first, followed by explicit agent requests and opt-in automatic reviews.
- No remote MCP, global shared key, automatic credential inheritance, or automatic fix/review loops.

These defaults permit drafting without further product decisions. Remote clients, protection from
malicious processes running as the same OS user, or unrestricted terminal control would require
additional design discussion before implementing those extensions.

## Per-agent setting and runtime behavior

Add **Organizer MCP** to each agent's app-side settings. Persist an `organizer_mcp_enabled`
boolean (default `false`) separately from grant policy and runtime credentials. Migrate existing
agents to off. New agents, duplicated agents, preset-created workers, and reviewers start with
it off regardless of the source or parent's setting. Only the desktop user may enable it for
that individual agent; MCP creation requests and presets cannot opt children in.

| User action/state | Behavior |
| --- | --- |
| Launch or resume with MCP off | Omit the organizer MCP server entry and bootstrap secrets entirely; do not launch its bridge or advertise its tools |
| Enable while stopped | Save the setting and approved scope; configure MCP and issue a fresh grant at next launch |
| Enable while running | Save the setting; show **Enable on next launch**; do not restart or interrupt the agent automatically |
| Disable while running | Persist off, immediately revoke its MCP grants, disconnect its bridge, and cancel pending MCP effects; show **Access revoked — restart to remove tools** |
| Disable then re-enable in the same session | Keep the old grant revoked; enable only on next launch with a fresh credential |
| Stop/exit or app restart | Invalidate live credentials; retain the saved setting for the next explicit launch |

V1 configures MCP at launch only. Live enabling can be added later per provider if it reliably
supports server registration and tool refresh; do not infer this from generic MCP support.
Show saved preference separately from effective runtime state (off, pending launch, active,
expired, revoked, or unsupported). Permission edits revoke the old grant and apply on next launch.

Turning off access is immediate, but tool definitions already seen by a running session may
remain in its context until restart. Prior conversation history can retain them even after
resume; no claim that toggling off erases context. A fresh conversation launched with MCP off
receives no app-injected organizer tool definitions. This setting controls only Organizer MCP,
not other MCP servers the user has configured. Never modify global provider configuration;
verify configuration precedence so a stale app-owned entry cannot restore disabled access.

Manual review quick actions and desktop-configured automatic review rules work with MCP off.
Their app-owned authority and narrowly scoped hook credentials are independent of MCP grants.
Revoking MCP still cancels pending work derived from that grant; it does not disable unrelated
user-configured review rules or stop already-running workers.

## Existing foundation and gaps

- `agents/session_manager.rs` owns live sessions; configuration and worktree operations already
  coordinate with lifecycle locks. Tauri commands are thin adapters to these operations.
- `domain/mod.rs` separates saved agent configuration from runtime sessions. Keep that separation;
  Organizer MCP credentials never belong in the saved `Agent.env_overrides` map.
- `agents/providers/mod.rs` centralizes provider launches. Extend this boundary for session-local
  MCP configuration, initial prompts, and supported delivery behavior.
- `notifications/events.rs` normalizes completion and attention hooks. It currently discards
  useful event identifiers; completion events are not proof of task completion.
- `platform/ipc.rs` is a one-message attention channel, not an authenticated command channel.
  It has a message-size cap, but currently starts a thread per connection without read deadlines.
  Unix sockets use a temporary path without an explicit private parent directory; Windows uses
  default security attributes. Do not repurpose this transport as privileged RPC without redesign.
- The existing **Review changes** UI displays diffs. Call the new action **Start review agent**
  so the two remain distinguishable.

## Security boundary and threat model

Protect against other OS users, unauthorized local clients, accidental exposure to browsers or
networks, stolen or stale credentials, cross-project object references, prompt-driven misuse,
spoofed automation events, and resource exhaustion. Protect session output as sensitive data:
reading another terminal can disclose source, credentials, and private conversation content.

The desktop app is the root of trust. Only its local UI can enable access, approve grants,
select executable/preset policy, change limits, or revoke access. MCP cannot grant itself more
authority, change security settings, enable MCP for another agent, or approve its own requests.

Authentication proves possession of a credential; it does not prove that a request represents
the user's intent. Repository files, terminal output, tool results, and review findings are
untrusted content. An authenticated agent can be misled by them. Enforce permissions in Rust on
every operation, regardless of tool descriptions or instructions given to the model.

**Project scope limits organizer API access, not filesystem or network access by CLI agents.**
Prompting an agent capable of shell execution can have the effective privileges of the desktop
user. Launching a trusted executable in an untrusted repository can also execute project hooks,
configuration, or scripts. A reviewer instructed not to edit is not technically read-only.
Tokens and worktrees do not change these facts. Strong isolation would require a separate OS
identity, sandbox/container, filesystem policy, and network policy; that is a separate project.

An administrator, compromised app/provider executable, or sufficiently privileged same-user
process is outside the first release's protection boundary. In particular, same-user processes
may inspect environment, memory, or private configuration. State this limitation in the design
and access setup; do not market a private key as isolation from arbitrary local malware.

## Transport and direct credential handoff

```text
Desktop UI ── grant policy ──> Rust authorization + orchestration service
                                      ^
                                      | authenticated private local RPC
Agent CLI       ── MCP stdio ──> bundled organizer MCP bridge
```

The enabled agent's MCP client launches the app's bundled bridge by absolute executable path.
The bridge exposes MCP tools over stdin/stdout and forwards a narrowly defined RPC protocol to
the running app. It does not spawn another organizer instance or open the database directly.
No shell wrapper, PATH lookup, project-provided bridge, TCP listener, or browser endpoint is needed.
Keep diagnostics on stderr and credentials out of both streams.

Use a maintained MCP implementation after a dependency/license/security review. Select and test
a concrete protocol version at implementation time. MCP's HTTP authorization flow is distinct
from stdio credential provisioning; the specification recommends environment-based credentials
for stdio. The app-private RPC authentication below is not an implementation of MCP OAuth.
See [MCP authorization](https://modelcontextprotocol.io/specification/2025-11-25/basic/authorization).

### Key lifecycle

1. User enables organizer access for an agent and selects a project and capability preset.
   Persist policy, never a reusable secret. Starting that approved agent needs no repeated pairing.
2. Before each MCP-enabled launch, Rust generates an opaque token with at least 256 random bits from the OS
   CSPRNG. Register its verifier with an app-instance ID, runtime session ID, grant ID, scope,
   policy generation, issuance time, and expiry. Do not use sequential IDs or UUIDs as credentials.
3. Supply the endpoint and credential through a dedicated session-launch path to the CLI/MCP
   bridge. Prefer provider support for private MCP subprocess environment configuration. A
   launch-only environment variable is the compatibility fallback, with its inheritance risk
   documented. Never put the key in the prompt, CLI arguments, repository, global CLI config,
   SQLite, frontend state, terminal output, telemetry, or ordinary saved environment settings.
4. The bridge authenticates to the private endpoint before receiving app data. Validate the
   token against the intended app instance and live session. A caller-supplied agent/project ID
   cannot replace the identity resolved from the grant. Store only a cryptographic token digest
   in the app registry and compare verifiers in constant time. This remains a bearer credential:
   possession allows use within its validity and scope; hashing does not prevent replay of theft.
5. Default expiry: eight hours, additionally bounded by session lifetime. On expiry, stop new
   access and show a desktop reauthorization action; do not silently extend expired grants.
   Restart/resume creates a fresh token only if Organizer MCP is enabled. Revoke on stop, exit, removal, permission change, app
   shutdown, or explicit desktop revocation. App restart invalidates every previous token.
6. Disconnect active bridge connections on revocation. Recheck authorization on every request
   and immediately before queued effects execute. Cancel pending work for revoked grants.
   An already-running process or completed filesystem effect cannot be undone by key revocation.
7. Desktop **Disable all Organizer MCP access** revokes all MCP grants and stops the command listener.
   The per-agent toggle revokes only that agent's access. Separately offer **Stop agents started by
   this agent**; list affected agents before stopping them. Revocation alone must not imply that previously delegated work has stopped.

Never expose credentials through general agent inspection DTOs or debug formatting. Use a secret
type with redacted Debug/serialization, minimize copies, and clear temporary bootstrap material
after use. Disable MCP payload logging by default. If a provider requires a transient config
file, use an app-private directory with explicit permissions and remove it after its required
lifetime; crash cleanup must remove stale files without following attacker-controlled links.

Workers launched through the organizer default to MCP off and receive no parent token. Explicitly filter reserved
variables from every child launch, reject user overrides of those variables, and remove the key
from the bridge's environment after ingestion where practical. An MCP-enabled CLI may still pass
its own environment to shell children; test each provider and disclose this limitation. Do not
promise that environment injection keeps the key inaccessible to that CLI or its descendants.
Unsupported providers fail closed rather than silently using global configuration or unauthenticated access.

### Local RPC hardening

- Unix: create a unique socket under an app-owned directory with mode `0700`, socket mode `0600`,
  and verify owner and peer UID where supported. Reject symlink/path substitution. Clean up only
  endpoints owned by the current instance.
- Windows: explicit pipe DACL for the intended user/logon context, reject remote clients,
  reserve the first pipe instance, and verify peer identity where supported. Do not rely on a
  random pipe name or default DACL as authentication. Validate server identity before releasing
  a key, using OS peer/process identity and the expected app instance where available.
- Authenticate before dispatch; strict framing/schema/version validation; bounded frames,
  connections, concurrent requests, output buffers, and per-grant queues. Set handshake/read/write
  deadlines and reject slow or oversized clients. No thread-per-client without a hard limit.
- The bridge is not a general RPC tunnel. Rust dispatches an explicit allowlist with typed
  requests. No reflection over all Tauri commands, arbitrary method names, URL proxying, or paths.
- Disable connections across OS boundaries in v1 (including Windows-host/WSL-client bridging).
  Support native Windows and native Linux separately; do not add a network fallback implicitly.

If HTTP MCP is later needed, design it separately: explicit desktop enablement, proper MCP
authorization/discovery, audience validation, TLS for remote use, exact Host/Origin policy,
DNS-rebinding protection, and no token passthrough. Remote browser enrollment from phase 7 must
not automatically grant MCP access. See [MCP security best practices](https://modelcontextprotocol.io/docs/2025-11-25/tutorials/security/security_best_practices).

## Authorization and tools

Grants are bound to a project and explicit capabilities. Object IDs are selectors, never secrets.
Resolve each object server-side and verify its project, current ownership, and allowed operation.
Default worker control covers agents created by this grant; controlling existing agents requires
desktop selection. Filter lists, errors, output reads, and subscriptions consistently so unauthorized
objects cannot leak through secondary APIs. Tool visibility is convenience, not enforcement.

| Tool group | Initial policy |
| --- | --- |
| List project context, workspaces, permitted agents and tasks | Only granted project and authorized objects; redact launch secrets |
| Read agent output | Separate explicit read grant; bounded cursor-based output with truncation markers; no global transcript search |
| Create feature group | Project-local metadata only |
| Create worktree | Approved repository and app-managed destination root; app selects path, validates branch and collisions |
| Create/start worker | Desktop-approved preset IDs; no arbitrary executable, extra args, environment, cwd, or sandbox bypass flags |
| Send prompt | Permitted worker session and task; bounded delivery queue; never a raw terminal write |
| Request review | Authorized workspace/snapshot and approved reviewer preset |
| Stop worker | Agents created by this grant; permission checked again before stop |
| Delete worktrees, arbitrary shell/input, change settings, push/merge, grant access | Not exposed in v1 |

Presets are immutable versions selected by the desktop. They describe provider, executable,
allowed options, permissions, and task role. MCP can choose an allowed preset but cannot edit it.
This reduces unintended authority; it does not confine what an authorized coding CLI can execute.
Validate worktree containment using canonical physical paths and existing parent identity,
including Windows junctions, case aliases, symlinks, and UNC paths. Recheck before creation under
the lifecycle guard. Do not assume a string prefix prevents path traversal or filesystem races.

Set finite per-grant limits: initial defaults of four concurrent workers, one active review per
workspace, eight new worktrees per grant, ten queued prompts per worker, and a maximum delegation
depth of one. Keep total app limits as well. The desktop can adjust policy; MCP cannot. Do not
describe process limits as a hard model-spend budget when the provider supplies no spend data.

Use idempotency keys for mutations, scoped to grant and operation; persist operation results
where needed to reconcile retries. Return operation IDs for long-running work. A worktree created
before a database failure must be reported for reconciliation, never retried by destructive cleanup.
No automatic replay of uncertain prompt delivery after a crash.

## Prompt delivery and task lifecycle

Add task records separate from agent configurations and OS process status. Proposed task states:
`queued`, `dispatching`, `active`, `waiting_for_input`, `completed`, `failed`, `cancelled`,
and `delivery_unknown`. Record the creator/grant, target agent and runtime session, purpose,
workspace, parent task, timestamps, and linked review or result.

Provider adapters declare whether they support initial prompts, structured follow-up delivery,
completion identifiers, and readiness detection. Start with initial prompts for new workers.
If safe follow-up delivery cannot be established, return an unsupported/busy result; do not type
into an arbitrary PTY and assume it is a prompt. Never deliver into permission dialogs or into
a shell left after provider exit. Queue only against the intended runtime session and expire
entries when it exits. Desktop typing and automated delivery need one input-ownership mechanism,
compatible with phase 7 terminal control.

Report accepted/queued separately from delivered, and delivered separately from task completed.
A process being alive, silent, or producing a completion hook does not establish task success.
Structured `complete_task`/`request_review` may be added with task-specific authority; these are
agent assertions recorded as such, not proofs that tests passed. Workers must not need the
parent agent's credential to report a result.

## Review workflow

One backend `request_review` operation serves the UI, MCP, and automation. Inputs identify the
workspace, source task/agent, approved reviewer preset, and scope. Default scope matches the
current UI: uncommitted changes. Branch comparison is a separate explicit scope if later added;
never silently reinstate it or infer a comparison base from an arbitrary branch name.

1. Resolve authorization, capture review scope, and produce an immutable snapshot ID.
2. Capture HEAD, index/working-tree changes, and included untracked files with content hashes.
   Exclude ignored files by default; show omissions, unsupported binary content, and size limits.
   Do not follow symlinks outside the workspace or silently include secret-bearing ignored files.
3. Read/check stability and retry or fail if relevant files change during capture. A lifecycle
   lock does not freeze external editors. Do not label a moving capture as an atomic snapshot.
4. Provide a private snapshot artifact and sufficient base context to the reviewer. A new Git
   worktree alone omits uncommitted changes. For v1, use an immutable patch/content artifact and
   no-edit review instructions; disclose that live-source reads and agent behavior are not OS-enforced.
   If a runnable checkout is later required, materialize the snapshot in a separate workspace
   with explicit handling of untracked files, submodules, symlinks, and binaries.
5. Launch a fresh reviewer, link it to the source task/workspace/snapshot, and open it beside the
   source. Supply the task objective and selected context, not the whole terminal history by default.
6. Store findings/result references against the snapshot. If current content differs, mark the
   review stale. Failed or interrupted reviews cannot appear as passed. No automatic fixes or merge.

Several agents may share a workspace. Label this as review of workspace changes; do not imply
Git can identify the authoring agent. Snapshot contents and task prompts are sensitive local data:
keep them outside the repo in app-private storage, set retention/size limits, and offer deletion.
Initial retention proposal: seven days for completed review artifacts, with explicit pinning.
Do not delete artifacts still used by an active review; mark unavailable history after cleanup.

## Hooks and automatic review

Offer manual launch first, explicit agent request second, and an opt-in per-agent automatic rule
third: **After a confirmed turn ends, review new workspace changes**. The label must not imply
that the whole feature is complete. No rules based on terminal silence, BEL, or text matching.

Before enabling automation, authenticate provider events with a separate per-session event
credential. It only authorizes reporting events for that runtime session; it cannot invoke MCP
tools or manage grants. Match provider/session/conversation where available, retain event IDs,
reject replay, and cap input. Existing unauthenticated attention events must never start agents.
Session IDs and endpoint names are not authentication. A compromised worker can still forge its
own events; event authentication establishes origin, not truthful task completion.

Automation runs through an app-owned rule grant, approved on the desktop, with its own limits
and revocation. Preserve originating task/grant lineage and charge automatic reviews to the same
total concurrency limits. An MCP-created worker cannot escape revocation by triggering
a privileged global rule. Revoking the originating grant cancels pending derived reviews.

Deduplicate using source session, event ID (or a bounded fallback), rule version, and snapshot
hash. Skip unchanged/empty snapshots and reviewer agents. Never enable the rule automatically on
spawned reviewers. Allow one active review per workspace and coalesce later events into at most
one pending review of the latest changes. Cap automatic launches per hour (initially six per
source agent) and show skipped, queued, failed, and disabled states. Never start fix/review recursion.

Persist rule policy and review/task history, but not live credentials. On restart reconcile
unfinished operations as interrupted/unknown; do not launch old queued reviews or repeat uncertain
prompts without a new valid authorization and explicit recovery action.

## Implementation layout and audit

Proposed modules:

- `orchestration/`: typed operations, tasks, review requests, presets, quotas, and idempotency.
- `access/`: grants, credentials, authorization, expiry/revocation, and audit events.
- `mcp/`: bundled stdio server/bridge and tool schemas; separate authenticated local RPC adapter.
- `automation/`: authenticated event consumption, rules, deduplication, and scheduler.
- Provider extensions and storage migrations for policy/task/review records; UI actions in
  agent menus, shortcuts, and an access/activity view.

Keep these above existing `SessionManager` operations so lifecycle guards remain effective.
The adapters must not bypass the access service by calling unrestricted manager methods directly.
Avoid holding global lifecycle locks while awaiting MCP, provider readiness, or user decisions.

Audit grant creation/revocation, authentication failures, authorization denials, operation IDs,
target IDs, preset versions, outcome, automation provenance, and timestamps. Do not log keys,
prompt bodies, environment, terminal output, patches, or raw request bodies. Bound/rotate logs;
record safe error codes rather than exception strings that could contain secrets. This local log
is for diagnosis and attribution, not tamper-proof evidence against the local OS user.

## Delivery sequence and acceptance gates

### A. Manual review action and reusable operation

Implement presets, task/review linkage, snapshot capture, **Start review agent**, and shortcut.
Gate: correct scope, dirty/untracked capture, stale-review display, concurrent edits detected,
failed starts surfaced, and no source-workspace mutations caused by snapshot construction.

### B. Authenticated local control foundation

Implement the default-off per-agent setting and migration, launch-only configuration, runtime
status, grants, secret lifecycle, bounded private RPC, revocation, and audit. Prototype one
provider's launch-only credential handoff and verify Windows/Linux isolation behavior before
exposing mutations. Document the exact provider versions and configuration precedence tested.
Gate: no key in argv, persisted agent configuration, logs, UI events, worker environment, or
repository files; no unverified fallback for unsupported providers. Document any unavoidable
inheritance into subprocesses created by the enabled CLI.

### C. Per-agent Organizer MCP tools

Ship discovery/read tools, then feature/worktree creation, preset worker launches, initial prompts,
status, stop, and review requests. Reuse backend authorization for every tool. Follow-up delivery
is enabled per provider only after its readiness/ownership contract is demonstrated.
Gate: an ordinary MCP-enabled agent creates isolated work, starts a worker, observes status, and requests
a review without broad settings access or cross-project data leakage.

### D. Authenticated hooks and opt-in automation

Harden the hook channel, add event identity and rule grants, then enable bounded review rules.
Gate: forged/duplicate/stale events, ordinary notification fallbacks, and reviewer completions
cannot cause uncontrolled launches. Restart/revocation cannot replay queued effects.

### E. Access visibility and product polish

Add access scope/status display, delegated-task links, activity/error views, and revocation/stop
controls to ordinary agents. Do not add a coordinator creation flow or role. Record implemented
decisions and operational limitations; update architecture and user docs.

### Security regression suite (release blocking)

- Existing/new/duplicated/preset-created agents and reviewers default to MCP off. Disabled launches
  have no organizer server entry, bridge, tools, or credential; unrelated MCP configuration survives.
- Enable/disable transitions while stopped and running, immediate revocation, disable/re-enable
  without grant resurrection, pending-launch UI, restart/resume behavior, and failed/unsupported
  provider configuration. Verify manual reviews and independent automation still work with MCP off.
- Missing, malformed, expired, wrong-instance, revoked, and old-launch tokens; connection reuse
  after revocation; queued request revocation races; authorization changes during worktree creation.
- Cross-project and unowned agent IDs on every tool, output cursor, subscription, and error path;
  attempts to edit presets, mint credentials, override executables/env, or reach unlisted RPC methods.
- Symlink/junction traversal, path alias/case/UNC handling, socket replacement/pipe squatting,
  hostile peer identity, other-user access, and remote named-pipe access on Windows.
- Oversized/malformed frames, slow clients, connection floods, excessive tool concurrency,
  spawn/worktree quotas, and app shutdown with blocked clients.
- Secret scanning of launch metadata/config/events/logs and child environments using canary keys;
  verify cleanup after failed launch, forced termination, bridge failure, and restart.
- Retry/idempotency and partial failures: worktree success/database failure, lost responses,
  uncertain prompt delivery, and review snapshot changes during capture.
- Prompt-injection fixtures requesting credential disclosure or unauthorized actions: verify the
  backend denies forbidden operations even when a valid client asks directly. Do not treat model
  refusal in a test as an authorization control.
- Automated review replay, duplicate completion, event spoofing, permission-prompt confusion,
  multiple agents sharing a workspace, review recursion, and originating-grant revocation.

Run existing frontend and Rust checks appropriate to each implementation slice. Include native
Windows and Linux integration tests; mocks cannot establish pipe ACL or socket permission safety.
Request a focused security review before shipping MCP mutations; per-agent MCP remains off by default. All implementation
gates above are future work; this planning change does not claim those checks have passed.
