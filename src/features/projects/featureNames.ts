// Suggestions for a new feature's branch and folder, from its name.

/** `feature/<slug>`, or empty while the name has nothing usable. */
export function branchFor(name: string): string {
  const slug = name
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9._-]+/g, "-")
    .replace(/^[-.]+|[-.]+$/g, "");
  return slug ? `feature/${slug}` : "";
}

/** What the backend picks when no folder is given (`folder_slug` in hierarchy.rs), for the placeholder. */
export function folderFor(base: string, name: string): string {
  const separator = base.includes("\\") ? "\\" : "/";
  const slug = name.trim().replace(/[^\p{L}\p{N}._-]/gu, "-").replace(/^[-.]+|[-.]+$/g, "");
  return `${base}${separator}${slug || "name"}`;
}
