import { readdirSync } from 'node:fs';
import { join, relative } from 'node:path';
import { describe, expect, it } from 'vitest';

// Windows and macOS file systems ignore letter case: two files whose names
// differ only in case cannot both exist there, and imports resolve wrongly.
function caseCollisions(root: string): string[] {
  const out: string[] = [];
  const walk = (dir: string) => {
    const seen = new Map<string, string>();
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const stem = entry.name.replace(/\.(tsx?|jsx?|json|css)$/, '').toLowerCase();
      const prev = seen.get(stem);
      if (prev)
        out.push(`${relative(root, join(dir, prev))} ~ ${relative(root, join(dir, entry.name))}`);
      else seen.set(stem, entry.name);
      if (entry.isDirectory()) walk(join(dir, entry.name));
    }
  };
  walk(root);
  return out;
}

describe('source file names', () => {
  it('no two modules in a folder differ only in letter case', () => {
    expect(caseCollisions(join(__dirname))).toEqual([]);
  });
});
