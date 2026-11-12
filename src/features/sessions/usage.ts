// Formatting for the agent pane's usage footer.

/** 15500 → "15.5k", 200000 → "200k", 1000000 → "1M". */
export function tokens(count: number): string {
  const short = (n: number, unit: string) => `${n >= 100 ? Math.round(n) : Number(n.toFixed(1))}${unit}`;
  if (count >= 1_000_000) return short(count / 1_000_000, "M");
  if (count >= 1_000) return short(count / 1_000, "k");
  return String(count);
}

export function percent(value: number): string {
  return `${Math.round(value)}%`;
}

/** How close to a limit: 80% warns, 95% is critical. */
export function level(value: number | null): "ok" | "warn" | "critical" {
  if (value === null) return "ok";
  return value >= 95 ? "critical" : value >= 80 ? "warn" : "ok";
}
