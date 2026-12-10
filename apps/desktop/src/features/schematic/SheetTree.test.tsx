import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import type { SheetInfo } from '../../lib/ipc';
import { childSheetOf, parentOf, SheetTree } from './SheetTree';

beforeAll(() => initI18n('en'));
afterEach(cleanup);

const sheet = (id: string, name: string, page: number, parent: string | null, depth: number) =>
  ({ id, name, page, parent, depth, frame: 'A4' }) as SheetInfo;

// Given out of order: the tree puts children under their parent, by page.
const SHEETS = [
  sheet('P', 'Power', 3, 'R', 1),
  sheet('R', 'Root', 1, null, 0),
  sheet('L', 'LDO', 4, 'P', 2),
  sheet('M', 'MCU', 2, 'R', 1),
];

describe('SheetTree', () => {
  it('sheet_tree_navigates', () => {
    const onOpen = vi.fn();
    const { rerender } = render(<SheetTree sheets={SHEETS} current="R" onOpen={onOpen} />);
    const items = screen.getAllByRole('treeitem');
    expect(items.map((i) => i.textContent)).toEqual(['Root', 'MCU', 'Power', 'LDO']);
    expect(items[0].getAttribute('aria-selected')).toBe('true');
    // Double-click opens a sheet.
    fireEvent.doubleClick(screen.getByText('LDO'));
    expect(onOpen).toHaveBeenLastCalledWith('L');
    // Backspace goes to the parent of the shown sheet.
    rerender(<SheetTree sheets={SHEETS} current="L" onOpen={onOpen} />);
    fireEvent.keyDown(screen.getByRole('tree'), { key: 'Backspace' });
    expect(onOpen).toHaveBeenLastCalledWith('P');
    // The root has no parent: nothing happens.
    onOpen.mockClear();
    rerender(<SheetTree sheets={SHEETS} current="R" onOpen={onOpen} />);
    fireEvent.keyDown(screen.getByRole('tree'), { key: 'Backspace' });
    expect(onOpen).not.toHaveBeenCalled();
  });
});

describe('sheet navigation helpers', () => {
  it('a sheet box opens its child sheet; other objects open nothing', () => {
    expect(childSheetOf({ type: 'sheet_symbol', entity: { child: 'L' } })).toBe('L');
    expect(childSheetOf({ type: 'symbol', entity: {} })).toBeNull();
    expect(childSheetOf(null)).toBeNull();
  });

  it('the parent of a sheet, none for the root', () => {
    expect(parentOf(SHEETS, 'L')).toBe('P');
    expect(parentOf(SHEETS, 'R')).toBeNull();
    expect(parentOf(SHEETS, null)).toBeNull();
  });
});
