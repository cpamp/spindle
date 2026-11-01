// Pane layout and selection, open dialog, context menu and collapsed tree nodes.

import { SvelteSet } from "svelte/reactivity";
import type { Agent } from "../services/agents";
import type { Feature, Project, Workspace } from "../services/projects";
import { errorMessage } from "../services/sessions";
import * as panes from "../features/layout/layout";
import { readStorage, writeStorage } from "./storage";

/** Phase 3–5 remembered one selected agent; it seeds the first layout. */
const LEGACY_SELECTED_KEY = "selected-agent";
const LAYOUT_KEY = "pane-layout";
const COLLAPSED_KEY = "collapsed-nodes";

export type DialogSpec =
  | { kind: "project"; project?: Project }
  | { kind: "feature"; projectId: string; feature?: Feature }
  | { kind: "workspace"; projectId: string; featureId: string | null; workspace?: Workspace }
  | { kind: "agent"; workspaceId: string; agent?: Agent }
  | { kind: "rename"; target: RenameTarget }
  | { kind: "delete"; target: DeleteTarget }
  | { kind: "remove-worktree"; workspace: Workspace }
  | { kind: "prune-worktrees"; projectId: string; paths: string[] }
  | { kind: "settings" }
  | { kind: "shortcuts" };

export type RenameTarget =
  | { kind: "project"; project: Project }
  | { kind: "feature"; feature: Feature }
  | { kind: "workspace"; workspace: Workspace }
  | { kind: "agent"; agent: Agent };
export type DeleteTarget = RenameTarget;

export type MenuItem =
  | { label: string; action: () => void; disabled?: boolean; title?: string; danger?: boolean }
  | "separator";

export interface MenuSpec {
  x: number;
  y: number;
  items: MenuItem[];
}

class UiStore {
  /** Kept across webview reloads and app restarts; agent IDs are stable. */
  layout = $state<panes.Layout>(panes.parseLayout(readStorage("local", LAYOUT_KEY), readStorage("local", LEGACY_SELECTED_KEY)));
  /** A workspace clicked in the sidebar (drives the Git panel until an agent is selected). */
  selectedWorkspaceId = $state<string | null>(null);
  readonly collapsed = new SvelteSet<string>(parseList(readStorage("local", COLLAPSED_KEY)));
  dialog = $state<DialogSpec | null>(null);
  menu = $state<MenuSpec | null>(null);
  /** The last failed action outside a dialog, shown in the app's error bar. */
  error = $state<string | null>(null);

  /** The agent in the focused pane: the "focused terminal" for attention (Spec §7). */
  get selectedAgentId(): string | null {
    return panes.focusedAgent(this.layout);
  }

  /** Shows an agent: focuses the pane already showing it, or puts it in the focused pane. */
  select(agentId: string | null): void {
    this.selectedWorkspaceId = null;
    this.setLayout(panes.showAgent(this.layout, agentId));
  }

  selectWorkspace(id: string): void {
    this.selectedWorkspaceId = id;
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

  arrange(arrangement: panes.Arrangement, count: number): void {
    this.setLayout(panes.arrange(this.layout, arrangement, count));
  }

  toggleSplit(): void {
    this.setLayout(panes.toggleSplit(this.layout));
  }

  closePane(index: number): void {
    this.setLayout(panes.closePane(this.layout, index));
  }

  /** Empties panes whose agent was deleted. */
  forgetMissingAgents(known: ReadonlySet<string>): void {
    const next = panes.forgetMissingAgents(this.layout, known);
    if (next !== this.layout) this.setLayout(next);
  }

  private setLayout(layout: panes.Layout): void {
    this.layout = layout;
    writeStorage("local", LAYOUT_KEY, panes.serializeLayout(layout));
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
