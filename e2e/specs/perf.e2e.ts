import { appendFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { browser, $ } from '@wdio/globals';

// Frames per second while zooming a 500-part, 3000-wire sheet in the real
// window. Report only: under xvfb with software GL the number says more about
// the machine than about IDraft, so it never fails the run (the spec's hard
// budgets are the core's scene tests, run in release).

const byId = (id: string) => $(`[data-testid="${id}"]`);

/** A KiCad 9 schematic generated here: a grid of resistors with short wires. */
function bigSheet(): string {
  const font = '(effects (font (size 1.27 1.27)))';
  const out = [
    '(kicad_sch (version 20250114) (generator "idraft_e2e") (uuid "a0000000-0000-0000-0000-000000000000") (paper "A2")',
    '(lib_symbols (symbol "Gen:R" (pin_numbers (hide yes)) (pin_names (offset 0)) (in_bom yes) (on_board yes)',
    `(property "Reference" "R" (at 2.032 0 90) ${font}) (property "Value" "R" (at 0 0 90) ${font})`,
    '(symbol "R_0_1" (rectangle (start -1.016 -2.54) (end 1.016 2.54) (stroke (width 0.254) (type default)) (fill (type none))))',
    `(symbol "R_1_1" (pin passive line (at 0 3.81 270) (length 1.27) (name "~" ${font}) (number "1" ${font}))`,
    `(pin passive line (at 0 -3.81 90) (length 1.27) (name "~" ${font}) (number "2" ${font}))))) `,
  ];
  const hex = (n: number) => n.toString(16).padStart(12, '0');
  let n = 0;
  for (let row = 0; row < 20; row++) {
    for (let col = 0; col < 25; col++) {
      const x = 25.4 + col * 20.32;
      const y = 25.4 + row * 15.24;
      n++;
      out.push(
        `(symbol (lib_id "Gen:R") (at ${x.toFixed(2)} ${y.toFixed(2)} 0) (unit 1) (in_bom yes) (on_board yes)`,
        `(uuid "b0000000-0000-0000-0000-${hex(n)}")`,
        `(property "Reference" "R${n}" (at ${(x + 2.54).toFixed(2)} ${y.toFixed(2)} 0) ${font})`,
        `(property "Value" "10k" (at ${x.toFixed(2)} ${y.toFixed(2)} 0) ${font}))`,
      );
      // Six short wires beside each part, clear of its pins.
      for (let k = 0; k < 6; k++) {
        const wy = (y - 3.81 + k * 1.27).toFixed(2);
        out.push(
          `(wire (pts (xy ${(x + 3.81).toFixed(2)} ${wy}) (xy ${(x + 12.7).toFixed(2)} ${wy})) (stroke (width 0) (type default)) (uuid "c0000000-0000-0000-${k.toString().padStart(4, '0')}-${hex(n)}"))`,
        );
      }
    }
  }
  out.push('(sheet_instances (path "/" (page "1"))))');
  return out.join('\n');
}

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

describe('Schematic canvas speed (report only)', () => {
  it('measures frames per second while zooming a large sheet', async () => {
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
    const dir = process.env.IDRAFT_E2E_DIR ?? '/tmp';
    const file = path.join(dir, 'big.kicad_sch');
    writeFileSync(file, bigSheet());
    const t0 = Date.now();
    const imported = await core<{ report: { symbols: number; wires: number } }>(
      'import_kicad_schematic',
      { path: file },
    );
    await byId('schematic-host').waitForDisplayed();
    await browser.waitUntil(
      async () =>
        (await browser.execute(
          () =>
            (document.querySelector('[data-testid="schematic-host"]') as HTMLElement).dataset
              .view ?? '',
        )) !== '0,0,1',
      { timeoutMsg: 'the canvas never drew' },
    );

    console.log(`Large sheet imported and drawn in ${Date.now() - t0} ms`);
    await browser.setTimeout({ script: 60_000 });
    const result = await browser.execute(async () => {
      const host = document.querySelector('[data-testid="schematic-host"]') as HTMLElement;
      const r = host.getBoundingClientRect();
      const frame = () => new Promise((done) => requestAnimationFrame(done));
      await frame();
      // Five seconds of zooming in and out, a frame per wheel step.
      const t0 = performance.now();
      let steps = 0;
      for (let i = 0; performance.now() - t0 < 5000; i++, steps++) {
        host.dispatchEvent(
          new WheelEvent('wheel', {
            deltaY: i % 60 < 30 ? -40 : 40,
            clientX: r.left + r.width / 2,
            clientY: r.top + r.height / 2,
            bubbles: true,
          }),
        );
        await frame();
      }
      return { frames: steps, seconds: (performance.now() - t0) / 1000 };
    });
    const fps = result.frames / result.seconds;
    const line = `Schematic canvas: ${fps.toFixed(1)} frames/s zooming ${imported.report.symbols} parts and ${imported.report.wires} wires (software GL under xvfb, report only)`;
    console.log(line);
    writeFileSync(
      path.join(dir, 'perf.json'),
      JSON.stringify({ fps, ...result, ...imported.report }),
    );
    if (process.env.GITHUB_STEP_SUMMARY)
      appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${line}\n`);
  });
});
