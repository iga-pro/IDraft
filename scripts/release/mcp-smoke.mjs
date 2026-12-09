// Smoke test of an installed stdio MCP entry point: runs
// `node mcp-smoke.mjs <program> [args...]`, does an MCP initialize and
// tools/list over its stdin/stdout, and checks that IDraft's tools are there.
// The program starts headless IDraft itself when none is running.

import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';

const [program, ...args] = process.argv.slice(2);
if (!program) {
  console.error('usage: node mcp-smoke.mjs <program> [args...]');
  process.exit(2);
}

const child = spawn(program, args, {
  stdio: ['pipe', 'pipe', 'inherit'],
  env: { IDRAFT_MCP_IDLE_EXIT: '5', ...process.env },
});
const fail = (msg) => {
  console.error(`mcp-smoke: ${msg}`);
  child.kill();
  process.exit(1);
};
const timer = setTimeout(() => fail('no answer within 60 s'), 60_000);
child.on('error', (e) => fail(`cannot start ${program}: ${e.message}`));
child.on('exit', (code) => {
  if (!done) fail(`${program} exited with ${code} before answering`);
});

const waiting = new Map();
createInterface({ input: child.stdout }).on('line', (line) => {
  let msg;
  try {
    msg = JSON.parse(line);
  } catch {
    fail(`not JSON on stdout: ${line}`);
  }
  waiting.get(msg.id)?.(msg);
});
const send = (msg) => child.stdin.write(`${JSON.stringify(msg)}\n`);
const request = (id, method, params) =>
  new Promise((resolve) => {
    waiting.set(id, resolve);
    send({ jsonrpc: '2.0', id, method, params });
  });

let done = false;
const init = await request(1, 'initialize', {
  protocolVersion: '2025-06-18',
  capabilities: {},
  clientInfo: { name: 'mcp-smoke', version: '1' },
});
if (init.error) fail(`initialize failed: ${JSON.stringify(init.error)}`);
if (init.result?.serverInfo?.name !== 'idraft') fail(`unexpected server: ${JSON.stringify(init.result?.serverInfo)}`);
send({ jsonrpc: '2.0', method: 'notifications/initialized' });

const list = await request(2, 'tools/list', {});
const names = (list.result?.tools ?? []).map((t) => t.name);
if (!names.includes('project_new')) fail(`tools/list has no project_new: ${JSON.stringify(list)}`);

done = true;
clearTimeout(timer);
console.log(`mcp-smoke: ok, ${names.length} tools (${init.result.serverInfo.name} ${init.result.serverInfo.version})`);
child.stdin.end();
