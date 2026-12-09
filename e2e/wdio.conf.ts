// End-to-end tests: drive the real desktop app through tauri-driver (Linux).
import { spawn, type ChildProcess } from 'node:child_process';
import { mkdtempSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const application = path.join(root, 'target', 'debug', process.platform === 'win32' ? 'idraft.exe' : 'idraft');
const tauriDriver = path.join(os.homedir(), '.cargo', 'bin', process.platform === 'win32' ? 'tauri-driver.exe' : 'tauri-driver');

let driver: ChildProcess | undefined;

export const config: WebdriverIO.Config = {
  runner: 'local',
  specs: ['./specs/**/*.e2e.ts'],
  maxInstances: 1,
  hostname: '127.0.0.1',
  port: 4444,
  capabilities: [{ 'tauri:options': { application } } as WebdriverIO.Capabilities],
  logLevel: 'warn',
  framework: 'mocha',
  reporters: ['spec'],
  mochaOpts: { ui: 'bdd', timeout: 120_000 },
  waitforTimeout: 15_000,

  onPrepare() {
    // A fresh profile per run: first-run dialog shows, no recent projects.
    const home = mkdtempSync(path.join(os.tmpdir(), 'idraft-e2e-'));
    process.env.XDG_CONFIG_HOME = path.join(home, 'config');
    process.env.XDG_DATA_HOME = path.join(home, 'data');
    process.env.IDRAFT_E2E_DIR = home;
    process.env.LANG = 'en_US.UTF-8';
  },

  beforeSession() {
    driver = spawn(tauriDriver, [], { stdio: [null, process.stdout, process.stderr], env: process.env });
  },

  afterSession() {
    driver?.kill();
  },
};
