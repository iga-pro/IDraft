import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { initI18n } from '../../i18n';
import { ImportReportDialog } from './ImportReport';

beforeAll(() => initI18n('en'));
afterEach(cleanup);

describe('ImportReportDialog', () => {
  it('import_report_lists_skipped', () => {
    render(
      <ImportReportDialog
        report={{
          sheets: 3,
          symbols: 42,
          wires: 120,
          skipped: [{ file: 'power.kicad_sch', kind: 'image', count: 2, note: 'not imported' }],
          duplicated_sheets: [{ file: 'channel.kicad_sch', copies: 4 }],
          warnings: ['Symbol Foo:Bar has no library copy'],
        }}
        onClose={() => {}}
      />,
    );
    expect(screen.getByText('Sheets: 3, parts: 42, wires: 120')).toBeTruthy();
    expect(screen.getByText('power.kicad_sch')).toBeTruthy();
    expect(screen.getByText(/image × 2/)).toBeTruthy();
    expect(screen.getByText(/channel\.kicad_sch.*4/)).toBeTruthy();
    expect(screen.getByText('Symbol Foo:Bar has no library copy')).toBeTruthy();
  });

  it('says when nothing was skipped', () => {
    render(
      <ImportReportDialog
        report={{
          sheets: 1,
          symbols: 2,
          wires: 3,
          skipped: [],
          duplicated_sheets: [],
          warnings: [],
        }}
        onClose={() => {}}
      />,
    );
    expect(screen.getByText('Everything was imported.')).toBeTruthy();
  });
});
