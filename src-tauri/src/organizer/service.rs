//! The organizer's backend: resolves the caller's scope from its token (never from arguments),
//! checks every referenced ID against it, and calls the same `SessionManager` operations the UI
//! does, so lifecycle locks and validation still apply. Only the tools in `tools.rs` exist.
//!
//! Scope: the project of the caller's workspace (its repo's project, or its feature's project), or
//! just that repo when the repo has no project. Out-of-scope and missing IDs fail identically.

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::protocol::{Call, Reply, UNAUTHORIZED};
use super::token::Caller;
use super::tools::{self, *};
use super::{limits, text};
use crate::agents::configuration::{NewAgent, StartMode};
use crate::agents::hierarchy::NewFeature;
use crate::agents::session_manager::Delivery;
use crate::agents::worktrees::NewWorktree;
use crate::agents::{SessionError, SessionManager};
use crate::domain::{
    Agent, Feature, ProviderId, Repo, SessionInfo, SessionStatus, Tree, Workspace,
};

/// Serializes `start_agent` calls, so concurrent ones can't both pass the running-agent limit.
static STARTS: Mutex<()> = Mutex::new(());
const DEFAULT_OUTPUT_BYTES: usize = 16 * 1024;

/// A message for the calling model.
#[derive(Debug)]
struct ToolError(String);

impl From<SessionError> for ToolError {
    fn from(e: SessionError) -> Self {
        Self(e.to_string())
    }
}

type ToolResult = Result<Value, ToolError>;

fn fail<T>(message: impl Into<String>) -> Result<T, ToolError> {
    Err(ToolError(message.into()))
}

/// Runs one authenticated call.
pub fn dispatch(manager: &SessionManager, caller: &Caller, call: Call) -> Reply {
    tracing::info!(agent = %caller.agent_id, tool = %call.tool, "organizer call");
    match run(manager, caller, &call) {
        Ok(result) => Reply::Ok { result },
        Err(ToolError(message)) => Reply::Error { message },
    }
}

fn run(manager: &SessionManager, caller: &Caller, call: &Call) -> ToolResult {
    let context = Context::load(manager, caller)?;
    let arguments = &call.arguments;
    match call.tool.as_str() {
        tools::GET_CONTEXT => {
            parse::<NoArgs>(arguments)?;
            context.get_context()
        }
        tools::LIST_TREE => {
            parse::<NoArgs>(arguments)?;
            Ok(context.list_tree())
        }
        tools::CREATE_FEATURE => context.create_feature(parse(arguments)?),
        tools::ADD_REPO_TO_FEATURE => context.add_repo_to_feature(parse(arguments)?),
        tools::CREATE_WORKTREE => context.create_worktree(parse(arguments)?),
        tools::START_AGENT => context.start_agent(parse(arguments)?),
        tools::GET_AGENT_STATUS => context.get_agent_status(parse(arguments)?),
        tools::READ_AGENT_OUTPUT => context.read_agent_output(parse(arguments)?),
        tools::SEND_PROMPT => context.send_prompt(parse(arguments)?),
        tools::STOP_AGENT => context.stop_agent(parse(arguments)?),
        other => fail(format!("Unknown tool: {other}")),
    }
}

fn parse<T: DeserializeOwned>(arguments: &Value) -> Result<T, ToolError> {
    let arguments = if arguments.is_null() {
        &json!({})
    } else {
        arguments
    };
    serde_json::from_value(arguments.clone())
        .map_err(|e| ToolError(format!("Invalid arguments: {e}")))
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Scope {
    Project(String),
    /// A repo outside any project: only it, its workspaces and agents. No features.
    Repo(String),
}

struct Context<'a> {
    manager: &'a SessionManager,
    caller: &'a Caller,
    tree: Tree,
    sessions: Vec<SessionInfo>,
    me: Agent,
    my_workspace: Workspace,
    scope: Scope,
}

impl<'a> Context<'a> {
    fn load(manager: &'a SessionManager, caller: &'a Caller) -> Result<Self, ToolError> {
        let tree = manager.tree()?;
        // A deleted agent, or one whose setting was turned off, has no access (the token should
        // already be revoked; this is the second check).
        let Some(me) = tree
            .agents
            .iter()
            .find(|a| a.id == caller.agent_id && a.organizer_mcp_enabled)
            .cloned()
        else {
            return fail(UNAUTHORIZED);
        };
        let Some(my_workspace) = tree
            .workspaces
            .iter()
            .find(|w| w.id == me.workspace_id)
            .cloned()
        else {
            return fail(UNAUTHORIZED);
        };
        let scope = match (&my_workspace.repo_id, &my_workspace.feature_id) {
            (Some(repo), _) => match tree.repos.iter().find(|r| &r.id == repo) {
                Some(Repo {
                    project_id: Some(project),
                    ..
                }) => Scope::Project(project.clone()),
                Some(repo) => Scope::Repo(repo.id.clone()),
                None => return fail(UNAUTHORIZED),
            },
            (None, Some(feature)) => match tree.features.iter().find(|f| &f.id == feature) {
                Some(feature) => Scope::Project(feature.project_id.clone()),
                None => return fail(UNAUTHORIZED),
            },
            (None, None) => return fail(UNAUTHORIZED),
        };
        Ok(Self {
            manager,
            caller,
            tree,
            sessions: manager.list(),
            me,
            my_workspace,
            scope,
        })
    }

    // Scope checks. Every lookup goes through these.

    fn repo_in_scope(&self, repo: &Repo) -> bool {
        match &self.scope {
            Scope::Project(p) => repo.project_id.as_ref() == Some(p),
            Scope::Repo(r) => &repo.id == r,
        }
    }

    fn feature_in_scope(&self, feature: &Feature) -> bool {
        matches!(&self.scope, Scope::Project(p) if &feature.project_id == p)
    }

    fn workspace_in_scope(&self, workspace: &Workspace) -> bool {
        match (&workspace.repo_id, &workspace.feature_id) {
            (Some(repo), _) => self
                .tree
                .repos
                .iter()
                .any(|r| &r.id == repo && self.repo_in_scope(r)),
            (None, Some(feature)) => self
                .tree
                .features
                .iter()
                .any(|f| &f.id == feature && self.feature_in_scope(f)),
            (None, None) => false,
        }
    }

    fn agent_in_scope(&self, agent: &Agent) -> bool {
        self.tree
            .workspaces
            .iter()
            .any(|w| w.id == agent.workspace_id && self.workspace_in_scope(w))
    }

    fn not_found<T>(&self, kind: &str, id: &str) -> Result<T, ToolError> {
        fail(format!(
            "No {kind} with ID '{id}' is in your scope. Use list_tree for IDs."
        ))
    }

    fn repo(&self, id: &str) -> Result<&Repo, ToolError> {
        match self.tree.repos.iter().find(|r| r.id == id) {
            Some(repo) if self.repo_in_scope(repo) => Ok(repo),
            _ => self.not_found("repo", id),
        }
    }

    fn feature(&self, id: &str) -> Result<&Feature, ToolError> {
        match self.tree.features.iter().find(|f| f.id == id) {
            Some(feature) if self.feature_in_scope(feature) => Ok(feature),
            _ => self.not_found("feature", id),
        }
    }

    fn workspace(&self, id: &str) -> Result<&Workspace, ToolError> {
        match self.tree.workspaces.iter().find(|w| w.id == id) {
            Some(workspace) if self.workspace_in_scope(workspace) => Ok(workspace),
            _ => self.not_found("workspace", id),
        }
    }

    fn agent(&self, id: &str) -> Result<&Agent, ToolError> {
        match self.tree.agents.iter().find(|a| a.id == id) {
            Some(agent) if self.agent_in_scope(agent) => Ok(agent),
            _ => self.not_found("agent", id),
        }
    }

    /// An in-scope agent this caller started (send prompt, stop).
    fn my_agent(&self, id: &str) -> Result<&Agent, ToolError> {
        let agent = self.agent(id)?;
        if agent.created_by_agent_id.as_deref() != Some(&*self.me.id) {
            return fail(format!(
                "'{}' wasn't started by you. You can only send prompts to and stop agents you started.",
                agent.name
            ));
        }
        Ok(agent)
    }

    fn project_id(&self) -> Result<&str, ToolError> {
        match &self.scope {
            Scope::Project(p) => Ok(p),
            Scope::Repo(_) => fail(
                "Features need a project, and your workspace's repo isn't in one. The user can add it to a project.",
            ),
        }
    }

    /// The agent's newest session (live or finished).
    fn session_of(&self, agent_id: &str) -> Option<&SessionInfo> {
        self.sessions
            .iter()
            .filter(|s| s.agent_id.as_deref() == Some(agent_id))
            .max_by_key(|s| s.id)
    }

    fn live_session_of(&self, agent_id: &str) -> Option<&SessionInfo> {
        self.session_of(agent_id)
            .filter(|s| !matches!(s.status, SessionStatus::Exited { .. }))
    }

    fn reserve_workspaces(&self, count: u32) -> Result<(), ToolError> {
        let reserved = self.manager.organizer_registry().is_some_and(|r| {
            r.reserve_workspaces(self.caller.session, count, limits::WORKSPACES_PER_SESSION)
        });
        if !reserved {
            return fail(format!(
                "Limit reached: a session can create at most {} workspaces through the organizer.",
                limits::WORKSPACES_PER_SESSION
            ));
        }
        Ok(())
    }

    fn release_workspaces(&self, count: u32) {
        if let Some(registry) = self.manager.organizer_registry() {
            registry.release_workspaces(self.caller.session, count);
        }
    }

    // Views. Agents never expose executable, arguments or environment (they may hold secrets).

    fn workspace_json(workspace: &Workspace) -> Value {
        json!({
            "id": workspace.id,
            "name": workspace.name,
            "path": workspace.path,
            "kind": workspace.kind,
            "branch": workspace.branch,
            "repoId": workspace.repo_id,
            "featureId": workspace.feature_id,
            "missing": workspace.missing,
        })
    }

    fn status_json(&self, agent_id: &str) -> Value {
        let Some(session) = self.session_of(agent_id) else {
            return json!({ "state": "stopped" });
        };
        match session.status {
            SessionStatus::Running => json!({
                "state": "running",
                "activity": session.activity,
                "attention": session.attention.as_ref().map(|a| json!({
                    "reason": a.reason,
                    "message": a.message,
                })),
            }),
            SessionStatus::Stopping => json!({ "state": "stopping" }),
            SessionStatus::Exited { code, stopped } => json!({
                "state": "exited",
                "exitCode": code,
                "stoppedByRequest": stopped,
            }),
        }
    }

    fn agent_json(&self, agent: &Agent) -> Value {
        json!({
            "id": agent.id,
            "name": agent.name,
            "provider": agent.provider,
            "workspaceId": agent.workspace_id,
            "isYou": agent.id == self.me.id,
            "startedByYou": agent.created_by_agent_id.as_deref() == Some(&*self.me.id),
            "status": self.status_json(&agent.id),
        })
    }

    fn scope_json(&self) -> Value {
        match &self.scope {
            Scope::Project(id) => json!({
                "kind": "project",
                "id": id,
                "name": self.tree.projects.iter().find(|p| &p.id == id).map(|p| &p.name),
            }),
            Scope::Repo(id) => json!({
                "kind": "repo",
                "id": id,
                "name": self.tree.repos.iter().find(|r| &r.id == id).map(|r| &r.name),
            }),
        }
    }

    // Tools.

    fn get_context(&self) -> ToolResult {
        let providers: Vec<Value> = self
            .manager
            .providers()
            .into_iter()
            .filter(|p| p.id != ProviderId::Custom)
            .map(|p| json!({ "id": p.id, "name": p.display_name }))
            .collect();
        Ok(json!({
            "agent": { "id": self.me.id, "name": self.me.name, "provider": self.me.provider },
            "workspace": Self::workspace_json(&self.my_workspace),
            "scope": self.scope_json(),
            "providers": providers,
            "limits": {
                "runningAgentsYouStarted": limits::RUNNING_AGENTS_PER_CALLER,
                "workspacesPerSession": limits::WORKSPACES_PER_SESSION,
                "promptBytes": limits::PROMPT_BYTES,
                "outputBytesPerRead": limits::OUTPUT_BYTES,
            },
        }))
    }

    fn list_tree(&self) -> Value {
        let project = match &self.scope {
            Scope::Project(id) => self.tree.projects.iter().find(|p| &p.id == id),
            Scope::Repo(_) => None,
        };
        json!({
            "project": project,
            "repos": self.tree.repos.iter().filter(|r| self.repo_in_scope(r)).map(|r| json!({
                "id": r.id,
                "name": r.name,
                "rootPath": r.root_path,
                "defaultBranch": r.default_branch,
            })).collect::<Vec<_>>(),
            "features": self.tree.features.iter().filter(|f| self.feature_in_scope(f)).map(|f| json!({
                "id": f.id,
                "name": f.name,
                "branch": f.branch,
                "folder": f.folder,
            })).collect::<Vec<_>>(),
            "workspaces": self.tree.workspaces.iter().filter(|w| self.workspace_in_scope(w))
                .map(Self::workspace_json).collect::<Vec<_>>(),
            "agents": self.tree.agents.iter().filter(|a| self.agent_in_scope(a))
                .map(|a| self.agent_json(a)).collect::<Vec<_>>(),
        })
    }

    fn create_feature(&self, args: CreateFeatureArgs) -> ToolResult {
        let project_id = self.project_id()?.to_string();
        for id in &args.repo_ids {
            self.repo(id)?;
        }
        // The feature folder is a workspace too.
        let count = 1 + args.repo_ids.len() as u32;
        self.reserve_workspaces(count)?;
        let created = self.manager.create_feature(NewFeature {
            project_id,
            name: args.name,
            branch: args.branch,
            repo_ids: args.repo_ids,
            folder: None,
        });
        let created = match created {
            Ok(created) => created,
            Err(e) => {
                self.release_workspaces(count);
                return Err(e.into());
            }
        };
        self.release_workspaces(created.warnings.len() as u32);
        self.manager.notify_tree_changed();
        let tree = self.manager.tree()?;
        Ok(json!({
            "feature": created.feature,
            "workspaces": tree.workspaces.iter()
                .filter(|w| w.feature_id.as_deref() == Some(&*created.feature.id))
                .map(Self::workspace_json).collect::<Vec<_>>(),
            "warnings": created.warnings,
        }))
    }

    fn add_repo_to_feature(&self, args: AddRepoArgs) -> ToolResult {
        self.project_id()?;
        let feature = self.feature(&args.feature_id)?;
        let repo = self.repo(&args.repo_id)?;
        self.reserve_workspaces(1)?;
        match self.manager.add_repo_to_feature(&feature.id, &repo.id) {
            Ok(workspace) => {
                self.manager.notify_tree_changed();
                Ok(json!({ "workspace": Self::workspace_json(&workspace) }))
            }
            Err(e) => {
                self.release_workspaces(1);
                Err(e.into())
            }
        }
    }

    fn create_worktree(&self, args: CreateWorktreeArgs) -> ToolResult {
        let repo = self.repo(&args.repo_id)?;
        let feature_id = match args.feature_id.as_deref().filter(|f| !f.is_empty()) {
            Some(id) => Some(self.feature(id)?.id.clone()),
            None => None,
        };
        self.reserve_workspaces(1)?;
        let created = self.manager.create_worktree(NewWorktree {
            repo_id: repo.id.clone(),
            feature_id,
            name: args.name,
            branch: args.branch,
            new_branch: args.new_branch,
            base_branch: args.base_branch,
            // Always the app's default location.
            path: None,
        });
        match created {
            Ok(workspace) => {
                self.manager.notify_tree_changed();
                Ok(json!({ "workspace": Self::workspace_json(&workspace) }))
            }
            Err(e) => {
                self.release_workspaces(1);
                Err(e.into())
            }
        }
    }

    fn start_agent(&self, args: StartAgentArgs) -> ToolResult {
        let workspace = self.workspace(&args.workspace_id)?;
        let provider = args.provider.unwrap_or(self.me.provider);
        if provider == ProviderId::Custom {
            return fail("Only claude_code, codex and cursor agents can be started.");
        }
        let prompt = text::sanitize_prompt(&args.prompt);
        if prompt.trim().is_empty() {
            return fail("Give the new agent a prompt.");
        }
        if prompt.len() > limits::PROMPT_BYTES {
            return fail(format!(
                "The prompt is too long (at most {} KiB).",
                limits::PROMPT_BYTES / 1024
            ));
        }
        let _starting = STARTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Re-read under the lock: another call may just have started one.
        let tree = self.manager.tree()?;
        let sessions = self.manager.list();
        let mine: Vec<&Agent> = tree
            .agents
            .iter()
            .filter(|a| a.created_by_agent_id.as_deref() == Some(&*self.me.id))
            .collect();
        let running = mine
            .iter()
            .filter(|a| {
                sessions.iter().any(|s| {
                    s.agent_id.as_deref() == Some(&*a.id)
                        && !matches!(s.status, SessionStatus::Exited { .. })
                })
            })
            .count();
        if running >= limits::RUNNING_AGENTS_PER_CALLER {
            return fail(format!(
                "Limit reached: at most {} agents you started can run at once. Stop one first.",
                limits::RUNNING_AGENTS_PER_CALLER
            ));
        }
        let name = args
            .name
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("{} worker {}", self.me.name, mine.len() + 1));
        let agent = self.manager.create_agent_by(
            NewAgent {
                name,
                provider,
                workspace_id: workspace.id.clone(),
                executable: None,
                extra_args: Vec::new(),
                env_overrides: BTreeMap::new(),
                organizer_mcp_enabled: false,
            },
            Some(self.me.id.clone()),
        )?;
        let started = self
            .manager
            .start_agent_with(&agent.id, StartMode::New, Some(prompt));
        if let Err(e) = started {
            if let Err(cleanup) = self.manager.remove_agent(&agent.id) {
                tracing::warn!(error = %cleanup, "removing an agent that failed to start failed");
            }
            self.manager.notify_tree_changed();
            return Err(e.into());
        }
        self.manager.notify_tree_changed();
        Ok(json!({
            "agentId": agent.id,
            "name": agent.name,
            "provider": agent.provider,
            "workspaceId": agent.workspace_id,
            "status": { "state": "running" },
        }))
    }

    fn get_agent_status(&self, args: AgentArgs) -> ToolResult {
        let agent = self.agent(&args.agent_id)?;
        Ok(json!({
            "agentId": agent.id,
            "name": agent.name,
            "startedByYou": agent.created_by_agent_id.as_deref() == Some(&*self.me.id),
            "status": self.status_json(&agent.id),
        }))
    }

    fn read_agent_output(&self, args: ReadOutputArgs) -> ToolResult {
        let agent = self.agent(&args.agent_id)?;
        let Some(session) = self.session_of(&agent.id) else {
            return fail(format!(
                "'{}' has no output: it hasn't run since the app started.",
                agent.name
            ));
        };
        let max = args
            .max_bytes
            .unwrap_or(DEFAULT_OUTPUT_BYTES)
            .clamp(1, limits::OUTPUT_BYTES);
        let read = self.manager.read_output(session.id, args.cursor, max)?;
        Ok(json!({
            "text": text::strip_terminal(&read.bytes),
            "cursor": read.next,
            // Output between the requested cursor and what's returned was dropped from history.
            "skippedBytes": args.cursor.map_or(0, |c| read.from.saturating_sub(c)),
            "moreAvailable": read.next < read.end,
            "status": self.status_json(&agent.id),
        }))
    }

    fn send_prompt(&self, args: SendPromptArgs) -> ToolResult {
        let agent = self.my_agent(&args.agent_id)?;
        if args.text.trim().is_empty() {
            return fail("The prompt is empty.");
        }
        if args.text.len() > limits::PROMPT_BYTES {
            return fail(format!(
                "The prompt is too long (at most {} KiB).",
                limits::PROMPT_BYTES / 1024
            ));
        }
        let delivery = match self.live_session_of(&agent.id) {
            Some(session) => self.manager.deliver_prompt(session.id, &args.text)?,
            None => Delivery::NotRunning,
        };
        let reason = match delivery {
            Delivery::Delivered => return Ok(json!({ "result": "delivered" })),
            Delivery::NotRunning => "it isn't running",
            Delivery::NeedsPermission => "it is waiting for the user to answer a permission prompt",
            Delivery::UserTyping => "the user typed into its terminal moments ago",
            Delivery::Working => "it is working on a turn",
            Delivery::NotReady => {
                "its CLI hasn't reported being back at its prompt since it started or since its last prompt"
            }
        };
        Ok(json!({
            "result": "busy",
            "reason": reason,
            "status": self.status_json(&agent.id),
        }))
    }

    fn stop_agent(&self, args: AgentArgs) -> ToolResult {
        let agent = self.my_agent(&args.agent_id)?;
        match self.live_session_of(&agent.id) {
            Some(session) => {
                self.manager.stop(session.id)?;
                Ok(json!({ "result": "stopping" }))
            }
            None => Ok(json!({ "result": "not_running" })),
        }
    }
}
