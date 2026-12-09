#!/usr/bin/env node
// Release helper CLI used by .github/workflows/release.yml.
//
//   node scripts/release/cli.mjs manifest --version 0.0.1 --out SHA256SUMS.json entries-*.tsv
//   node scripts/release/cli.mjs latest --version 0.0.1 --dir assets --notes-file notes.md \
//        --nsis IDraft-Setup-0.0.1.exe --msi IDraft-0.0.1-x64.msi \
//        --appimage IDraft-0.0.1-x86_64.AppImage --repo iga-pro/IDraft --out latest.json
import { readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { buildLatestJson, buildManifest, parseEntries } from './release.mjs';

const [command, ...rest] = process.argv.slice(2);

function write(file, value) {
  writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`);
  console.log(`wrote ${file}`);
}

if (command === 'manifest') {
  const { values, positionals } = parseArgs({
    args: rest,
    allowPositionals: true,
    options: { version: { type: 'string' }, out: { type: 'string' } },
  });
  if (!values.version || !values.out || positionals.length === 0) {
    throw new Error('usage: manifest --version V --out FILE entries.tsv...');
  }
  const entries = positionals.flatMap((f) => parseEntries(readFileSync(f, 'utf8')));
  write(values.out, buildManifest(values.version, entries));
} else if (command === 'latest') {
  const { values } = parseArgs({
    args: rest,
    options: {
      version: { type: 'string' },
      dir: { type: 'string' },
      'notes-file': { type: 'string' },
      nsis: { type: 'string' },
      msi: { type: 'string' },
      appimage: { type: 'string' },
      repo: { type: 'string' },
      out: { type: 'string' },
    },
  });
  for (const k of ['version', 'dir', 'nsis', 'msi', 'appimage', 'repo', 'out']) {
    if (!values[k]) throw new Error(`latest: --${k} is required`);
  }
  const sig = (file) => readFileSync(path.join(values.dir, `${file}.sig`), 'utf8').trim();
  write(
    values.out,
    buildLatestJson({
      version: values.version,
      notes: values['notes-file'] ? readFileSync(values['notes-file'], 'utf8') : '',
      pubDate: new Date().toISOString(),
      downloadBase: `https://github.com/${values.repo}/releases/download/v${values.version}`,
      updaters: {
        nsis: { file: values.nsis, signature: sig(values.nsis) },
        msi: { file: values.msi, signature: sig(values.msi) },
        appimage: { file: values.appimage, signature: sig(values.appimage) },
      },
    }),
  );
} else {
  console.error('usage: cli.mjs manifest|latest ...');
  process.exit(2);
}
