import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import { AnnotateDialog } from './AnnotateDialog';

beforeAll(() => initI18n('en'));
afterEach(cleanup);

describe('AnnotateDialog', () => {
  it('annotate_dialog_sends_options', async () => {
    const execute = vi.fn(async () => ({ changed: [{ id: 'R1', from: 'R?', to: 'R1' }] }));
    const onDone = vi.fn();
    render(<AnnotateDialog open execute={execute} onClose={() => {}} onDone={onDone} />);
    fireEvent.click(screen.getByLabelText('Renumber every part'));
    fireEvent.click(screen.getByLabelText('Top to bottom, then left to right'));
    fireEvent.click(screen.getByLabelText('Sheet 1 from 101, sheet 2 from 201, …'));
    fireEvent.click(screen.getByRole('button', { name: 'Number parts' }));
    await waitFor(() =>
      expect(execute).toHaveBeenCalledWith('sch_annotate', {
        scope: 'all',
        order: 'y_then_x',
        per_sheet_hundreds: true,
      }),
    );
    await waitFor(() => expect(onDone).toHaveBeenCalledWith(1));
  });

  it('numbers only new parts by default', async () => {
    const execute = vi.fn(async () => ({ changed: [] }));
    render(<AnnotateDialog open execute={execute} onClose={() => {}} onDone={() => {}} />);
    fireEvent.click(screen.getByRole('button', { name: 'Number parts' }));
    await waitFor(() =>
      expect(execute).toHaveBeenCalledWith('sch_annotate', {
        scope: 'unannotated',
        order: 'x_then_y',
        per_sheet_hundreds: false,
      }),
    );
  });
});
