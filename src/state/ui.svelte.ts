// Pane layout and selection, open dialog, context menu and collapsed tree nodes.

import { SvelteSet } from "svelte/reactivity";
import type { Agent } from "../services/agents";
import type { Feature, Project, Repo, Workspace } from "../services/projects";
import { errorMessage } from "../services/sessions";
import { reconcileReview, type Review } from "../features/git/workspaceList";
import { parseMode, type DiffMode } from "../features/git/viewMode";
import { applyDrop, type DockSource, type DropTarget } from "../features/layout/dock";
import * as panes from "../features/layout/layout";
import { readStorage, writeStorage } from "./storage";
import { treeStore } from "./tree.svelte";

/** Phase 3–5 remembered one selected agent; it seeds the first layout. */
const LEGACY_SELECTED_KEY = "selected-agent";
const LAYOUT_KEY = "pane-layout";
const COLLAPSED_KEY = "collapsed-nodes";
const DIFF_MODE_KEY = "diff-mode";

export type DialogSpec =
  | { kind: "project" }
  | { kind: "repo"; repo?: Repo; projectId?: string | null }
  | { kind: "feature"; projectId: string; repoIds?: string[] }
  | { kind: "add-to-feature"; feature: Feature; repo: Repo }
  | { kind: "workspace"; repoId: string; featureId: string | null; workspace?: Workspace }
  | { kind: "agent"; workspaceId: string; agent?: Agent }
  | { kind: "rename"; target: RenameTarget }
  | { kind: "delete"; target: DeleteTarget }
  | { kind: "remove-worktree"; workspace: Workspace }
  | { kind: "prune-worktrees"; repoId: string; paths: string[] }
  | { kind: "shortcuts" };

export type RenameTarget =
  | { kind: "project"; project: Project }
  | { kind: "repo"; repo: Repo }
  | { kind: "feature"; feature: Feature }
  | { kind: "workspace"; workspace: Workspace }
  | { kind: "agent"; agent: Agent };
export type DeleteTarget = RenameTarget;

export type MenuItem =
  /** `checked` makes the item one of a set of choices, ticked when true. */
  | { label: string; action: () => void; disabled?: boolean; title?: string; danger?: boolean; checked?: boolean }
  | "separator";

export interface MenuSpec {
  x: number;
  y: number;
  items: MenuItem[];
}

class UiStore {
  /** Kept across webview reloads and app restarts; agent IDs are stable. */
  layout = $state<panes.Layout>(panes.parseLayout(readStorage("local", LAYOUT_KEY), readStorage("local", LEGACY_SELECTED_KEY)));
  /** A workspace clicked in the sidebar, until an agent is selected. */
  selectedWorkspaceId = $state<string | null>(null);
  /** Set while the Git tab shows. Per run: the app always comes back to its agents. */
  review = $state<Review | null>(null);
  /** What the Git tab showed when it was left, so returning to it loses nothing. */
  private lastReview: Review | null = null;
  /** Set while the Settings tab shows. Per run, like the Git tab. */
  settingsOpen = $state(false);
  readonly collapsed = new SvelteSet<string>(parseList(readStorage("local", COLLAPSED_KEY)));
  /** The view chosen for changes; null follows the pane's width (`viewMode.ts`). */
  diffMode = $state<DiffMode | null>(parseMode(readStorage("local", DIFF_MODE_KEY)));
  dialog = $state<DialogSpec | null>(null);
  menu = $state<MenuSpec | null>(null);
  /** The last failed action outside a dialog, shown in the app's error bar. */
  error = $state<string | null>(null);

  /**
   * The agent the user is looking at: the "focused terminal" for attention (Spec §7). The Git tab
   * hides the panes, so only its docked agent counts.
   */
  get selectedAgentId(): string | null {
    return this.review ? this.review.agentId : panes.focusedAgent(this.layout);
  }

  /** The Agents tab shows; its panes stay mounted but hidden in the other tabs. */
  get panesVisible(): boolean {
    return !this.review && !this.settingsOpen;
  }

  /** The workspace in focus without going through an agent: under review, or clicked. */
  get focusedWorkspaceId(): string | null {
    return this.review?.workspaceId ?? this.selectedWorkspaceId;
  }

  /** Shows an agent in the Agents tab: focuses the pane showing it, or the focused pane. */
  select(agentId: string | null): void {
    this.selectedWorkspaceId = null;
    this.closeReview();
    this.setLayout(panes.showAgent(this.layout, agentId, treeStore.placeOf));
  }

  selectWorkspace(id: string): void {
    this.selectedWorkspaceId = id;
  }

  /** Opens the Git tab on this workspace, expanding the tree down to it. Agents in the panes keep running. */
  openReview(workspace: Workspace): void {
    this.selectedWorkspaceId = null;
    this.settingsOpen = false;
    // The Git tab shows workspaces by repo, the Agents tab by feature: both paths open.
    const { project, repo } = treeStore.ancestorsOf(workspace);
    this.reveal([project, repo, ...treeStore.pathTo(workspace)]);
    this.review = { workspaceId: workspace.id, agentId: null };
  }

  /** Opens the Git tab where it was left, or else on the given workspace. */
  openGit(workspace: Workspace | undefined): void {
    this.settingsOpen = false;
    if (this.lastReview?.workspaceId) this.review = this.lastReview;
    else if (workspace) this.openReview(workspace);
    else this.review = { workspaceId: null, agentId: null };
  }

  /** Back to the Agents tab. */
  closeReview(): void {
    if (this.review) this.lastReview = this.review;
    this.review = null;
    this.settingsOpen = false;
  }

  /** Opens the Settings tab. The Git tab is remembered, as when leaving it for the Agents tab. */
  openSettings(): void {
    this.closeReview();
    this.settingsOpen = true;
  }

  /** Selects a workspace in the Git tab. A docked agent stays with its own workspace. */
  reviewWorkspace(workspaceId: string): void {
    if (this.review && this.review.workspaceId !== workspaceId) this.review = { ...this.review, workspaceId, agentId: null };
  }

  /** Shows an agent beside the review's changes, or none. */
  dockAgent(agentId: string | null): void {
    if (this.review) this.review = { ...this.review, agentId };
  }

  /** Drops deleted workspaces and agents from the Git tab, showing or remembered. */
  forgetMissingReview(workspaces: ReadonlySet<string>, agents: ReadonlySet<string>): void {
    if (this.review) {
      const next = reconcileReview(this.review, workspaces, agents);
      if (next !== this.review) this.review = next;
    }
    if (this.lastReview) this.lastReview = reconcileReview(this.lastReview, workspaces, agents);
  }

  focusPane(index: number): void {
    if (index === this.layout.focused) return;
    this.selectedWorkspaceId = null;
    this.setLayout(panes.focusPane(this.layout, index));
  }

  cyclePane(delta: number): void {
    this.selectedWorkspaceId = null;
    this.setLayout(panes.cyclePane(this.layout, delta));
  }

  /** Opens an empty pane beside the focused one. */
  splitFocused(side: panes.Side): void {
    this.selectedWorkspaceId = null;
    this.setLayout(panes.splitFocused(this.layout, side));
  }

  /** Drops a dragged pane or sidebar agent. */
  dock(source: DockSource, target: DropTarget): void {
    const next = applyDrop(this.layout, source, target, treeStore.placeOf);
    if (next === this.layout) return;
    this.selectedWorkspaceId = null;
    this.setLayout(next);
  }

  /** Opens an agent beside the focused pane, or moves its pane there. */
  openBeside(agentId: string, side: panes.Side): void {
    const paneId = this.layout.panes[this.layout.focused]?.id;
    if (paneId) this.dock({ kind: "agent", agentId }, { kind: "edge", paneId, side });
  }

  /** Keeps the sizes from a finished divider drag or arrow key. */
  setSizes(layout: panes.Layout): void {
    if (layout !== this.layout) this.setLayout(layout);
  }

  toggleSplit(): void {
    this.setLayout(panes.toggleSplit(this.layout));
  }

  /** Locks a pane to its agent, or unlocks it; `canLock` says when locking is refused. */
  toggleLock(index: number): void {
    this.setLayout(panes.toggleLock(this.layout, index));
  }

  /** Locks a pane to its agent's workspace, feature, repo or project (or the agent itself), or unlocks it with null. */
  lockPane(index: number, scope: panes.LockScope | null): void {
    const agentId = this.layout.panes[index]?.agentId;
    const place = agentId ? treeStore.placeOf(agentId) : undefined;
    const lock = scope && place ? panes.lockFor(place, scope) : null;
    if (scope && !lock) return;
    this.setLayout(panes.setLock(this.layout, index, lock));
  }

  closePane(index: number): void {
    this.setLayout(panes.closePane(this.layout, index));
  }

  /** Before projects grouped repos, a "project" lock held what is now a repo (same ID): relabel it. */
  upgradeProjectLocks(repoIds: ReadonlySet<string>): void {
    const next = panes.upgradeProjectLocks(this.layout, repoIds);
    if (next !== this.layout) this.setLayout(next);
  }

  /** Empties panes whose agent was deleted. */
  forgetMissingAgents(known: ReadonlySet<string>): void {
    const next = panes.forgetMissingAgents(this.layout, known);
    if (next !== this.layout) this.setLayout(next);
  }

  private setLayout(layout: panes.Layout): void {
    const tracked = panes.trackFocus(layout);
    this.layout = tracked;
    writeStorage("local", LAYOUT_KEY, panes.serializeLayout(tracked));
  }

  setDiffMode(mode: DiffMode): void {
    this.diffMode = mode;
    writeStorage("local", DIFF_MODE_KEY, mode);
  }

  /** Expands the given tree nodes (ancestors of something to show). */
  reveal(nodeIds: (string | null)[]): void {
    for (const id of nodeIds) if (id) this.collapsed.delete(id);
    writeStorage("local", COLLAPSED_KEY, JSON.stringify([...this.collapsed]));
  }

  toggle(nodeId: string): void {
    if (!this.collapsed.delete(nodeId)) this.collapsed.add(nodeId);
    writeStorage("local", COLLAPSED_KEY, JSON.stringify([...this.collapsed]));
  }

  open(dialog: DialogSpec): void {
    this.menu = null;
    this.dialog = dialog;
  }

  close(): void {
    this.dialog = null;
  }

  /** Runs an action, reporting failure in `error`. */
  async run(action: () => Promise<unknown>): Promise<void> {
    this.error = null;
    try {
      await action();
    } catch (e) {
      this.error = errorMessage(e);
    }
  }
}

function parseList(value: string | null): string[] {
  try {
    const list: unknown = JSON.parse(value ?? "[]");
    return Array.isArray(list) ? list.filter((v) => typeof v === "string") : [];
  } catch {
    return [];
  }
}

export const ui = new UiStore();
