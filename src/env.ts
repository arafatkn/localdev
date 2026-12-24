import type { EnvVar } from "./api";

/** Reads `KEY=value` lines, as found in a .env file. Other lines are skipped. */
export function parseEnv(text: string): EnvVar[] {
  const vars: EnvVar[] = [];
  for (const line of text.split(/\r?\n/)) {
    const match = line.match(/^\s*(?:export\s+)?([^\s=#]+)\s*=\s*(.*?)\s*$/);
    if (!match) continue;
    const [, key, raw] = match;
    const quoted = raw.match(/^(["'])(.*)\1(?:\s+#.*)?$/);
    // A # starts a comment only after a space, so URLs and colours survive.
    vars.push({ key, value: quoted ? quoted[2] : raw.replace(/\s+#.*$/, "") });
  }
  return vars;
}
