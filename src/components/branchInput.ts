/** Branches containing the query, ignoring case, in their original order. */
export function filterBranches(branches: string[], query: string): string[] {
  const needle = query.trim().toLowerCase();
  return needle ? branches.filter((b) => b.toLowerCase().includes(needle)) : branches;
}

/** What typed text settles to: a real branch, nothing if cleared, else the previous value. */
export function resolveBranch(branches: string[], text: string, current: string): string {
  const typed = text.trim();
  if (!typed) return "";
  if (branches.includes(typed)) return typed;
  return branches.find((b) => b.toLowerCase() === typed.toLowerCase()) ?? current;
}
