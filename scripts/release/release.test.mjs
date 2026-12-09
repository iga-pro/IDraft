// Run with: node --test scripts/release
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { buildLatestJson, buildManifest, parseEntries } from './release.mjs';

const H = (c) => c.repeat(64);

const tsv = [
  ['windows-x86_64', 'nsis', 'binary', 'idraft.exe', H('a')],
  ['windows-x86_64', 'msi', 'binary', 'idraft.exe', H('b')],
  ['windows-x86_64', 'nsis', 'package', 'IDraft-Setup-0.0.1.exe', H('c')],
  ['windows-x86_64', 'msi', 'package', 'IDraft-0.0.1-x64.msi', H('d')],
  ['linux-x86_64', 'deb', 'binary', 'idraft', H('e')],
  ['linux-x86_64', 'rpm', 'binary', 'idraft', H('f')],
  ['linux-x86_64', 'appimage', 'package', 'IDraft-0.0.1-x86_64.AppImage', H('1')],
  ['linux-x86_64', 'deb', 'package', 'idraft_0.0.1_amd64.deb', H('2')],
  ['linux-x86_64', 'rpm', 'package', 'idraft-0.0.1-1.x86_64.rpm', H('3')],
]
  .map((r) => r.join('\t'))
  .join('\n');

test('parseEntries reads TSV and skips blank and comment lines', () => {
  const e = parseEntries(`# comment\n\n${tsv}\n`);
  assert.equal(e.length, 9);
  assert.deepEqual(e[0], {
    platform: 'windows-x86_64',
    package: 'nsis',
    kind: 'binary',
    name: 'idraft.exe',
    sha256: H('a'),
  });
});

test('parseEntries lowercases hashes and rejects malformed lines', () => {
  assert.equal(parseEntries(`linux-x86_64\tdeb\tbinary\tidraft\t${H('A')}`)[0].sha256, H('a'));
  assert.throws(() => parseEntries('linux-x86_64\tdeb\tbinary\tidraft'), /line 1/);
  assert.throws(() => parseEntries(`linux-x86_64\tdeb\tweird\tidraft\t${H('a')}`), /kind/);
  assert.throws(() => parseEntries(`linux-x86_64\tdeb\tbinary\tidraft\tnothex`), /sha256/);
});

test('buildManifest sorts entries deterministically', () => {
  const m = buildManifest('0.0.1', parseEntries(tsv).reverse());
  assert.equal(m.version, '0.0.1');
  assert.deepEqual(
    m.files.map((f) => `${f.platform}/${f.package}/${f.kind}`),
    [
      'linux-x86_64/appimage/package',
      'linux-x86_64/deb/binary',
      'linux-x86_64/deb/package',
      'linux-x86_64/rpm/binary',
      'linux-x86_64/rpm/package',
      'windows-x86_64/msi/binary',
      'windows-x86_64/msi/package',
      'windows-x86_64/nsis/binary',
      'windows-x86_64/nsis/package',
    ],
  );
});

test('buildManifest refuses a release missing a required entry', () => {
  const lines = tsv.split('\n').filter((l) => !l.includes('\tmsi\tbinary'));
  assert.throws(() => buildManifest('0.0.1', parseEntries(lines.join('\n'))), /windows-x86_64 msi binary/);
});

test('buildManifest refuses duplicates', () => {
  const dup = `${tsv}\nlinux-x86_64\tdeb\tbinary\tidraft\t${H('9')}`;
  assert.throws(() => buildManifest('0.0.1', parseEntries(dup)), /duplicate/);
});

test('buildLatestJson maps installers to updater platform keys', () => {
  const j = buildLatestJson({
    version: '0.0.1',
    notes: 'Notes',
    pubDate: '2026-12-09T00:00:00Z',
    downloadBase: 'https://github.com/iga-pro/IDraft/releases/download/v0.0.1',
    updaters: {
      nsis: { file: 'IDraft-Setup-0.0.1.exe', signature: 'sig-nsis' },
      msi: { file: 'IDraft-0.0.1-x64.msi', signature: 'sig-msi' },
      appimage: { file: 'IDraft-0.0.1-x86_64.AppImage', signature: 'sig-ai' },
    },
  });
  const url = (f) => `https://github.com/iga-pro/IDraft/releases/download/v0.0.1/${f}`;
  assert.deepEqual(j, {
    version: '0.0.1',
    notes: 'Notes',
    pub_date: '2026-12-09T00:00:00Z',
    platforms: {
      'windows-x86_64-nsis': { signature: 'sig-nsis', url: url('IDraft-Setup-0.0.1.exe') },
      'windows-x86_64-msi': { signature: 'sig-msi', url: url('IDraft-0.0.1-x64.msi') },
      'windows-x86_64': { signature: 'sig-nsis', url: url('IDraft-Setup-0.0.1.exe') },
      'linux-x86_64-appimage': { signature: 'sig-ai', url: url('IDraft-0.0.1-x86_64.AppImage') },
      'linux-x86_64': { signature: 'sig-ai', url: url('IDraft-0.0.1-x86_64.AppImage') },
    },
  });
});

test('buildLatestJson requires all three updater artifacts', () => {
  assert.throws(
    () =>
      buildLatestJson({
        version: '0.0.1',
        notes: '',
        pubDate: 'x',
        downloadBase: 'https://x',
        updaters: { nsis: { file: 'a', signature: 's' } },
      }),
    /msi/,
  );
});
