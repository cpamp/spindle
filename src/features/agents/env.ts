/** One NAME=value per line. Values (including spaces and '=') are preserved. */
export function parseEnv(text: string): Record<string, string> {
  const result: Record<string, string> = Object.create(null);
  for (const line of text.split(/\r?\n/)) {
    if (!line.trim()) continue;
    const equal = line.indexOf("=");
    const key = line.slice(0, equal).trim();
    if (equal < 1 || !key || line.includes("\0")) {
      throw new Error("Environment overrides must use NAME=value, one per line.");
    }
    result[key] = line.slice(equal + 1);
  }
  return result;
}

/** The inverse of `parseEnv`, for editing. */
export function formatEnv(env: Record<string, string>): string {
  return Object.entries(env).map(([key, value]) => `${key}=${value}`).join("\n");
}
