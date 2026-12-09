// Serves the official KiCad library archives for e2e tests, the way GitLab
// does, built from the library crate's hand-written test fixtures.
import { execFileSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import os from 'node:os';
import path from 'node:path';

export const KICAD_VERSION = '10.0.8';

/** `tar.gz` of the fixture libraries whose folder ends in `suffix`, under `<repo>-<version>/`. */
function archive(fixtures: string, repo: string, suffix: string): Buffer {
  const work = mkdtempSync(path.join(os.tmpdir(), 'idraft-kicad-'));
  const top = path.join(work, `${repo}-${KICAD_VERSION}`);
  mkdirSync(top);
  writeFileSync(path.join(top, 'LICENSE.md'), `Test license for ${repo} ${KICAD_VERSION}\n`);
  for (const name of readdirSync(fixtures)) {
    if (name.endsWith(suffix)) cpSync(path.join(fixtures, name), path.join(top, name), { recursive: true });
  }
  const out = path.join(work, 'out.tar.gz');
  execFileSync('tar', ['-czf', out, '-C', work, `${repo}-${KICAD_VERSION}`]);
  return readFileSync(out);
}

/** Starts the server on a free port; returns its base URL (the app's `IDRAFT_KICAD_LIBRARY_URL`). */
export async function startKicadServer(fixtures: string): Promise<{ url: string; close(): void }> {
  const files = new Map<string, Buffer>();
  for (const [repo, suffix] of [
    ['kicad-symbols', '.kicad_symdir'],
    ['kicad-footprints', '.pretty'],
  ] as const) {
    files.set(
      `/kicad/libraries/${repo}/-/archive/${KICAD_VERSION}/${repo}-${KICAD_VERSION}.tar.gz`,
      archive(fixtures, repo, suffix),
    );
  }
  const server = http.createServer((req, res) => {
    const body = files.get((req.url ?? '').split('?')[0]);
    if (!body) {
      res.writeHead(404).end();
      return;
    }
    res.writeHead(200, { 'Content-Type': 'application/gzip', 'Content-Length': body.length }).end(body);
  });
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address() as AddressInfo;
  return { url: `http://127.0.0.1:${port}`, close: () => server.close() };
}
