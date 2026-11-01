// Selection, open dialog, context menu and collapsed tree nodes.

import { SvelteSet } from "svelte/reactivity";
import type { Agent } from "../services/agents";
import type { Feature, Project, Workspace } from "../services/projects";
import { errorMessage } from "../services/sessions";
import { readStorage, writeStorage } from "./storage";

const SELECTED_KEY = "selected-agent";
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
  | { kind: "settings" };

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
  selectedWorkspaceId = $state<string | null>(null);
  selectedAgentId = $state<string | null>(readStorage("local", SELECTED_KEY));
  readonly collapsed = new SvelteSet<string>(parseList(readStorage("local", COLLAPSED_KEY)));
  dialog = $state<DialogSpec | null>(null);
  menu = $state<MenuSpec | null>(null);
  /** The last failed action outside a dialog. */
  error = $state<string | null>(null);

  select(agentId: string | null): void {
    this.selectedWorkspaceId = null;
    this.selectedAgentId = agentId;
    writeStorage("local", SELECTED_KEY, agentId);
  }

  selectWorkspace(id: string): void {
    this.select(null);
    this.selectedWorkspaceId = id;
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
