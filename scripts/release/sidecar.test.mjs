// Run with: node --test scripts/release
import assert from 'node:assert/strict';
import { join } from 'node:path';
import { test } from 'node:test';
import { sidecarPlan } from './sidecar.mjs';

const root = '/repo';

test('sidecar for the host, release build', () => {
  const p = sidecarPlan({ root, host: 'x86_64-unknown-linux-gnu', debug: false });
  assert.deepEqual(p.cargoArgs, ['build', '--locked', '-p', 'idraft-mcp', '--release']);
  assert.equal(p.from, join(root, 'target', 'release', 'idraft-mcp'));
  assert.equal(p.to, join(root, 'apps', 'desktop', 'src-tauri', 'binaries', 'idraft-mcp-x86_64-unknown-linux-gnu'));
});

test('sidecar for windows keeps the .exe and uses the debug profile', () => {
  const p = sidecarPlan({ root, host: 'x86_64-pc-windows-msvc', debug: true });
  assert.deepEqual(p.cargoArgs, ['build', '--locked', '-p', 'idraft-mcp']);
  assert.equal(p.from, join(root, 'target', 'debug', 'idraft-mcp.exe'));
  assert.equal(p.to, join(root, 'apps', 'desktop', 'src-tauri', 'binaries', 'idraft-mcp-x86_64-pc-windows-msvc.exe'));
});

test('sidecar for another target builds into its target folder', () => {
  const p = sidecarPlan({
    root,
    host: 'x86_64-unknown-linux-gnu',
    target: 'aarch64-unknown-linux-gnu',
    debug: false,
    targetDir: '/cache/target',
  });
  assert.deepEqual(p.cargoArgs, [
    'build', '--locked', '-p', 'idraft-mcp', '--release', '--target', 'aarch64-unknown-linux-gnu',
  ]);
  assert.equal(p.from, join('/cache/target', 'aarch64-unknown-linux-gnu', 'release', 'idraft-mcp'));
  assert.equal(p.to, join(root, 'apps', 'desktop', 'src-tauri', 'binaries', 'idraft-mcp-aarch64-unknown-linux-gnu'));
});
