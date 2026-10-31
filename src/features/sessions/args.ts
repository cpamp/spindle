// Splits the "arguments" field of the new-session form into an argument list.
// Whitespace separates arguments; "double" or 'single' quotes group text (no escapes).

export function splitArgs(input: string): string[] {
  const args: string[] = [];
  let current = "";
  let inArg = false;
  let quote: '"' | "'" | null = null;
  for (const ch of input) {
    if (quote) {
      if (ch === quote) quote = null;
      else current += ch;
    } else if (ch === '"' || ch === "'") {
      quote = ch;
      inArg = true;
    } else if (/\s/.test(ch)) {
      if (inArg) args.push(current);
      current = "";
      inArg = false;
    } else {
      current += ch;
      inArg = true;
    }
  }
  if (quote) throw new Error(`Unclosed ${quote} in arguments.`);
  if (inArg) args.push(current);
  return args;
}
