import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import { ExportDialog } from './ExportDialog';

beforeAll(() => initI18n('en'));
afterEach(cleanup);

describe('ExportDialog', () => {
  it('sends the chosen format and sheets', () => {
    const onExport = vi.fn();
    render(<ExportDialog open current="T" onClose={() => {}} onExport={onExport} />);
    // PDF of every sheet by default.
    fireEvent.click(screen.getByRole('button', { name: 'Export…' }));
    expect(onExport).toHaveBeenLastCalledWith({ format: 'pdf', sheets: null, monochrome: false });
    fireEvent.click(screen.getByLabelText('Only the shown sheet'));
    fireEvent.click(screen.getByLabelText('Black on white, for printing'));
    fireEvent.click(screen.getByRole('button', { name: 'Export…' }));
    expect(onExport).toHaveBeenLastCalledWith({ format: 'pdf', sheets: ['T'], monochrome: true });
    // SVG is one sheet: the shown one.
    fireEvent.click(screen.getByLabelText('SVG (one sheet)'));
    fireEvent.click(screen.getByRole('button', { name: 'Export…' }));
    expect(onExport).toHaveBeenLastCalledWith({ format: 'svg', sheets: ['T'], monochrome: false });
  });
});
