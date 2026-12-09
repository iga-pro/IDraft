// Builds the idraft-mcp bridge and puts it where Tauri's `externalBin`
// expects it (`src-tauri/binaries/idraft-mcp-<target triple>[.exe]`), so every
// installer ships it next to idraft. Run by tauri.release.conf.json's
// beforeBuildCommand; Tauri sets TAURI_ENV_TARGET_TRIPLE and TAURI_ENV_DEBUG.

import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/** What to build and where to copy it. Pure, for tests. */
export function sidecarPlan({ root, host, target = host, debug, targetDir = join(root, 'target') }) {
  const exe = target.includes('windows') ? '.exe' : '';
  const profile = debug ? 'debug' : 'release';
  const cargoArgs = ['build', '--locked', '-p', 'idraft-mcp'];
  if (!debug) cargoArgs.push('--release');
  let out = join(targetDir, profile);
  if (target !== host) {
    cargoArgs.push('--target', target);
    out = join(targetDir, target, profile);
  }
  return {
    cargoArgs,
    from: join(out, `idraft-mcp${exe}`),
    to: join(root, 'apps', 'desktop', 'src-tauri', 'binaries', `idraft-mcp-${target}${exe}`),
  };
}

function hostTriple() {
  const line = execFileSync('rustc', ['-vV'], { encoding: 'utf8' })
    .split('\n')
    .find((l) => l.startsWith('host: '));
  if (!line) throw new Error('rustc -vV printed no host triple');
  return line.slice('host: '.length).trim();
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const root = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
  const host = hostTriple();
  const plan = sidecarPlan({
    root,
    host,
    target: process.env.TAURI_ENV_TARGET_TRIPLE || host,
    debug: process.env.TAURI_ENV_DEBUG === 'true',
    targetDir: process.env.CARGO_TARGET_DIR ? resolve(process.env.CARGO_TARGET_DIR) : undefined,
  });
  execFileSync('cargo', plan.cargoArgs, { cwd: root, stdio: 'inherit' });
  mkdirSync(dirname(plan.to), { recursive: true });
  copyFileSync(plan.from, plan.to);
  console.log(`sidecar: ${plan.to}`);
}
