// End-to-end tests: drive the real desktop app through tauri-driver (Linux).
import { spawn, type ChildProcess } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { startKicadServer } from './support/kicadServer';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const application = path.join(root, 'target', 'debug', process.platform === 'win32' ? 'idraft.exe' : 'idraft');
const tauriDriver = path.join(os.homedir(), '.cargo', 'bin', process.platform === 'win32' ? 'tauri-driver.exe' : 'tauri-driver');

let driver: ChildProcess | undefined;
let kicad: { close(): void } | undefined;

export const config: WebdriverIO.Config = {
  runner: 'local',
  // In this order: smoke expects a first run; agent and library run after it.
  specs: process.env.E2E_SPEC
    ? [process.env.E2E_SPEC]
    : [
        './specs/smoke.e2e.ts',
        './specs/agent.e2e.ts',
        './specs/library.e2e.ts',
        './specs/schematic.e2e.ts',
        './specs/perf.e2e.ts',
      ],
  maxInstances: 1,
  hostname: '127.0.0.1',
  port: 4444,
  capabilities: [{ 'tauri:options': { application } } as WebdriverIO.Capabilities],
  logLevel: 'warn',
  framework: 'mocha',
  reporters: ['spec'],
  mochaOpts: { ui: 'bdd', timeout: 120_000 },
  waitforTimeout: 15_000,

  async onPrepare() {
    // A fresh profile per run: first-run dialog shows, no recent projects.
    const home = mkdtempSync(path.join(os.tmpdir(), 'idraft-e2e-'));
    process.env.XDG_CONFIG_HOME = path.join(home, 'config');
    process.env.XDG_DATA_HOME = path.join(home, 'data');
    process.env.IDRAFT_E2E_DIR = home;
    // A known MCP port and token, in the app data dir the app reads.
    const port = 17000 + Math.floor(Math.random() * 2000);
    const token = `e2e-${Math.random().toString(36).slice(2)}`;
    const appData = path.join(home, 'data', 'ru.iga-pro.idraft');
    mkdirSync(appData, { recursive: true });
    writeFileSync(path.join(appData, 'mcp.json'), JSON.stringify({ enabled: true, port, token }));
    process.env.IDRAFT_E2E_MCP_URL = `http://127.0.0.1:${port}/mcp`;
    process.env.IDRAFT_E2E_MCP_TOKEN = token;
    process.env.LANG = 'en_US.UTF-8';
    // "Download the official KiCad libraries" fetches from this local server.
    const fixtures = path.join(root, 'crates', 'idraft-library', 'tests', 'fixtures', 'search');
    const server = await startKicadServer(fixtures);
    process.env.IDRAFT_KICAD_LIBRARY_URL = server.url;
    kicad = server;
  },

  onComplete() {
    kicad?.close();
  },

  beforeSession() {
    driver = spawn(tauriDriver, [], { stdio: [null, process.stdout, process.stderr], env: process.env });
  },

  afterSession() {
    driver?.kill();
  },
};
