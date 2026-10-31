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

/** The inverse of `splitArgs`, for editing: quotes only where needed. */
export function joinArgs(args: string[]): string {
  return args.map(quoteArg).join(" ");
}

function quoteArg(arg: string): string {
  if (arg !== "" && !/[\s"']/.test(arg)) return arg;
  // Double quotes around everything except '"' itself, which goes in single quotes. Adjacent
  // quoted parts join into one argument.
  let out = "";
  let open: '"' | "'" | null = null;
  for (const ch of arg) {
    const want = ch === '"' ? "'" : '"';
    if (open !== want) {
      out += (open ?? "") + want;
      open = want;
    }
    out += ch;
  }
  return open ? out + open : '""';
}
