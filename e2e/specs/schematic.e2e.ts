import path from 'node:path';
import { browser, $, $$, expect } from '@wdio/globals';

// A person draws a small schematic in the window: two parts placed from
// library cards, wired with the wire tool, checked with ERC, saved and
// opened again. Clicks land where the parts' pins are on screen; the core is
// only read (pin positions, the scene), never told what to draw.

const byId = (id: string) => $(`[data-testid="${id}"]`);
type Mm = [number, number];

interface Chunk {
  owner: string;
}
interface Pin {
  number: string;
  at: Mm;
}

/** Reads from the core through the window's own command bridge. */
async function core<T>(id: string, params: object = {}): Promise<T> {
  return (await browser.execute(
    (id: string, params: object) =>
      (
        window as unknown as {
          __TAURI_INTERNALS__: {
            invoke(cmd: string, args: object): Promise<unknown>;
          };
        }
      ).__TAURI_INTERNALS__.invoke('execute_command', { id, params }),
    id,
    params,
  )) as T;
}

/** Where a sheet point (mm) is on the screen, from the canvas's camera. */
async function screenOf(mm: Mm): Promise<[number, number]> {
  return browser.execute(
    (x: number, y: number) => {
      const host = document.querySelector('[data-testid="schematic-host"]') as HTMLElement;
      const [vx, vy, scale] = host.dataset.view!.split(',').map(Number);
      const r = host.getBoundingClientRect();
      const NM = 1_000_000;
      return [r.left + ((x * NM - vx) * scale) / NM, r.top + ((y * NM - vy) * scale) / NM] as [
        number,
        number,
      ];
    },
    mm[0],
    mm[1],
  );
}

async function clickAt([x, y]: [number, number]) {
  await browser
    .action('pointer', { parameters: { pointerType: 'mouse' } })
    .move({ x: Math.round(x), y: Math.round(y), origin: 'viewport' })
    .down({ button: 0 })
    .up({ button: 0 })
    .perform();
  await browser.releaseActions();
}

async function clickMm(mm: Mm) {
  await clickAt(await screenOf(mm));
}

/** A spot inside the canvas, as a share of its width and height. */
async function canvasSpot(fx: number, fy: number): Promise<[number, number]> {
  const host = byId('schematic-host');
  const loc = await host.getLocation();
  const size = await host.getSize();
  return [loc.x + size.width * fx, loc.y + size.height * fy];
}

async function runInPalette(commandId: string, params: Record<string, string> = {}) {
  await byId('palette-open').click();
  await byId('palette-input').setValue(commandId);
  await byId(`palette-item-${commandId}`).click();
  const form = byId('palette-form');
  if (await form.isExisting()) {
    for (const [name, value] of Object.entries(params)) await byId(`param-${name}`).setValue(value);
    await byId('palette-run').click();
  }
  await browser.waitUntil(
    () =>
      byId('palette')
        .isExisting()
        .then(
          (e) => !e,
          () => false,
        ),
    {
      timeoutMsg: 'command palette did not close',
    },
  );
}

/** Finds a part in the library and places it on the sheet at a canvas spot. */
async function placeFromLibrary(query: string, title: string, spot: [number, number]) {
  await byId('rail-library').click();
  if (await byId('empty-libraries').isExisting()) await byId('install-official').click();
  await byId('library-search').waitForExist({ timeout: 60_000 });
  await byId('library-search').setValue(query);
  // The list keeps the last query's results until the new ones arrive.
  await browser.waitUntil(
    async () => {
      const titles = await $$('[data-testid="result-title"]');
      return titles.length > 0 && (await titles[0].getProperty('textContent')) === title;
    },
    { timeoutMsg: `${query}: the first result never became ${title}` },
  );
  await $$('[data-testid="result-row"]')[0].click();
  await byId('card-place').waitForClickable();
  await byId('card-place').click();
  await byId('schematic-host').waitForDisplayed();
  // The canvas has its camera once it has drawn the sheet.
  await browser.waitUntil(
    async () => {
      const view = await byId('schematic-host').getAttribute('data-view');
      return view !== null && view !== '0,0,1';
    },
    { timeoutMsg: 'the canvas never drew' },
  );
  const before = (await core<{ parts: unknown[] }>('sch_get_netlist')).parts.length;
  await clickAt(await canvasSpot(...spot));
  await browser.waitUntil(
    async () => (await core<{ parts: unknown[] }>('sch_get_netlist')).parts.length > before,
    { timeoutMsg: `${query} was not placed` },
  );
  await browser.keys('Escape');
}

async function rootScene(): Promise<string[]> {
  const { sheets } = await core<{
    sheets: { id: string; parent: string | null }[];
  }>('sch_list_sheets');
  const root = sheets.find((s) => s.parent === null);
  // A new project has no sheet until its first part.
  if (!root) return [];
  const scene = await core<{ chunks: Chunk[] }>('sch_scene', {
    sheet: root.id,
  });
  return scene.chunks.map((c) => c.owner).sort();
}

describe('Schematic', () => {
  const file = path.join(process.env.IDRAFT_E2E_DIR ?? '/tmp', 'schematic.idraft');

  it('places two parts, wires them, checks, saves and reopens', async () => {
    // Alone, this spec starts on a fresh profile: the first-run notice and the
    // donation request come first.
    await browser.waitUntil(
      async () => {
        if (await byId('first-run-ack').isExisting()) await byId('first-run-ack').click();
        if (await byId('donate-close').isEnabled().catch(() => false)) await byId('donate-close').click();
        return (
          (await byId('new-project').isClickable()) &&
          !(await byId('first-run').isExisting()) &&
          !(await byId('donate-dialog').isExisting())
        );
      },
      { timeoutMsg: 'the start screen never showed' },
    );
    await byId('new-project').click();
    await byId('schematic-host').waitForDisplayed();

    await placeFromLibrary('резистор 10к 0603', 'R / R_0603_1608Metric', [0.35, 0.45]);
    await placeFromLibrary('светодиод 0603', 'LED / LED_0603_1608Metric', [0.6, 0.45]);

    const { parts } = await core<{
      parts: { reference: string; symbol: string }[];
    }>('sch_get_netlist');
    const pins = async (ref: string) => {
      const part = parts.find((p) => p.reference.startsWith(ref))!;
      const got = await core<{ pins: Pin[] }>('sch_get', { id: part.symbol });
      return Object.fromEntries(got.pins.map((p) => [p.number, p.at])) as Record<string, Mm>;
    };
    const r = await pins('R');
    const d = await pins('D');

    // The wire tool: each run goes out of the resistor, across, and into the
    // LED pin from above or below, so neither run touches the other's pins.
    await byId('schematic-host').click();
    await browser.keys('w');
    const top = Math.min(r['1'][1], r['2'][1], d['1'][1], d['2'][1]) - 7.62;
    const bottom = Math.max(r['1'][1], r['2'][1], d['1'][1], d['2'][1]) + 7.62;
    const [rTop, rBottom] = r['1'][1] < r['2'][1] ? [r['1'], r['2']] : [r['2'], r['1']];
    for (const [from, y, to] of [
      [rTop, top, d['1']],
      [rBottom, bottom, d['2']],
    ] as [Mm, number, Mm][]) {
      await clickMm(from);
      await clickMm([from[0], y]);
      await clickMm([to[0], y]);
      await clickMm(to);
    }
    await browser.keys('Escape');

    const nets = await core<{
      nets: { pins: { reference: string; pin: string }[] }[];
    }>('sch_get_netlist');
    const joined = nets.nets.filter((n) => n.pins.length === 2);
    expect(joined).toHaveLength(2);

    // ERC finds no errors.
    await byId('sch-erc').click();
    await byId('erc-check').click();
    await browser.waitUntil(
      async () =>
        (await byId('erc-clean').isExisting()) ||
        (await $$('[data-testid^="erc-group-"]')).length > 0,
      { timeoutMsg: 'ERC never answered' },
    );
    expect(await byId('erc-group-error').isExisting()).toBe(false);

    // Saved and opened again: the same objects on the sheet.
    const before = await rootScene();
    await runInPalette('project_save', { path: file });
    await expect(byId('status-dirty')).not.toBeExisting();
    await runInPalette('project_new');
    await browser.waitUntil(async () => (await rootScene()).length < before.length, {
      timeoutMsg: 'a new project still shows the old sheet',
    });
    await runInPalette('project_open', { path: file });
    await browser.waitUntil(
      async () => JSON.stringify(await rootScene()) === JSON.stringify(before),
      { timeoutMsg: 'the reopened sheet differs' },
    );
  });
});
