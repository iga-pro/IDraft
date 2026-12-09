// Pure helpers for the release pipeline: SHA256SUMS.json and the updater's latest.json.

/**
 * What every official release must contain, per platform: the installed
 * executables of each installer (the app and its MCP bridge) and the
 * installer files themselves.
 */
export const REQUIRED = {
  'windows-x86_64': {
    binary: { packages: ['nsis', 'msi'], names: ['idraft.exe', 'idraft-mcp.exe'] },
    package: ['nsis', 'msi'],
  },
  'linux-x86_64': {
    binary: { packages: ['deb', 'rpm'], names: ['idraft', 'idraft-mcp'] },
    package: ['appimage', 'deb', 'rpm'],
  },
};

// Binaries are identified by name (one installer ships several); an installer
// is identified by its type alone (its file name carries the version).
const entryId = (e) =>
  e.kind === 'binary' ? `${e.platform} ${e.package} binary ${e.name}` : `${e.platform} ${e.package} package`;

/** Parses `platform<TAB>package<TAB>kind<TAB>name<TAB>sha256` lines. */
export function parseEntries(text) {
  const entries = [];
  text.split(/\r?\n/).forEach((raw, i) => {
    const line = raw.trim();
    if (line === '' || line.startsWith('#')) return;
    const parts = line.split('\t');
    if (parts.length !== 5) throw new Error(`line ${i + 1}: expected 5 tab-separated fields`);
    const [platform, pkg, kind, name, sha] = parts;
    if (kind !== 'binary' && kind !== 'package') throw new Error(`line ${i + 1}: kind must be binary or package`);
    const sha256 = sha.toLowerCase();
    if (!/^[0-9a-f]{64}$/.test(sha256)) throw new Error(`line ${i + 1}: sha256 must be 64 hex chars`);
    entries.push({ platform, package: pkg, kind, name, sha256 });
  });
  return entries;
}

const key = (e) => [e.platform, e.package, e.kind, e.name];

/** Builds SHA256SUMS.json (same schema as crates/idraft-integrity Manifest). */
export function buildManifest(version, entries) {
  const seen = new Set();
  for (const e of entries) {
    const id = entryId(e);
    if (seen.has(id)) throw new Error(`duplicate entry: ${id}`);
    seen.add(id);
  }
  const required = [];
  for (const [platform, { binary, package: packages }] of Object.entries(REQUIRED)) {
    for (const pkg of binary.packages) {
      for (const name of binary.names) required.push(`${platform} ${pkg} binary ${name}`);
    }
    for (const pkg of packages) required.push(`${platform} ${pkg} package`);
  }
  for (const id of required) {
    if (!seen.has(id)) throw new Error(`missing entry: ${id}`);
  }
  const files = [...entries].sort((a, b) => {
    const ka = key(a);
    const kb = key(b);
    for (let i = 0; i < ka.length; i++) if (ka[i] !== kb[i]) return ka[i] < kb[i] ? -1 : 1;
    return 0;
  });
  return { version, files };
}

/**
 * Builds the Tauri updater's latest.json. Each installer type gets its own key
 * (`windows-x86_64-msi` …) so an MSI install updates with the MSI; the bare
 * platform key falls back to NSIS / AppImage.
 */
export function buildLatestJson({ version, notes, pubDate, downloadBase, updaters }) {
  for (const t of ['nsis', 'msi', 'appimage']) {
    if (!updaters[t]?.file || !updaters[t]?.signature) throw new Error(`missing updater artifact: ${t}`);
  }
  const entry = (t) => ({ signature: updaters[t].signature, url: `${downloadBase}/${updaters[t].file}` });
  return {
    version,
    notes,
    pub_date: pubDate,
    platforms: {
      'windows-x86_64-nsis': entry('nsis'),
      'windows-x86_64-msi': entry('msi'),
      'windows-x86_64': entry('nsis'),
      'linux-x86_64-appimage': entry('appimage'),
      'linux-x86_64': entry('appimage'),
    },
  };
}
