import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import type { SearchHit } from '../../lib/ipc';
import { ResultList, ROW_HEIGHT } from './ResultList';
import { partHit } from './testData';

beforeAll(() => initI18n('en'));
afterEach(cleanup);

const many = (n: number): SearchHit[] =>
  Array.from({ length: n }, (_, i) => ({ ...partHit, title: `R${i}`, symbol_id: `Device:R${i}` }));

describe('ResultList', () => {
  it('result_list_renders_only_visible_rows', () => {
    const hits = many(5000);
    render(
      <ResultList
        hits={hits}
        total={5000}
        selected={null}
        onSelect={() => {}}
        onEndReached={() => {}}
      />,
    );
    const rows = screen.getAllByTestId('result-row');
    expect(rows.length).toBeGreaterThan(5);
    expect(rows.length).toBeLessThan(60);
    expect(screen.getAllByTestId('result-title')[0].textContent).toBe('R0');

    const scroller = screen.getByTestId('result-list');
    scroller.scrollTop = ROW_HEIGHT * 3000;
    fireEvent.scroll(scroller);
    expect(screen.getAllByTestId('result-row').length).toBeLessThan(60);
    const titles = screen.getAllByTestId('result-title').map((e) => e.textContent);
    expect(titles).toContain('R3000');
    expect(titles).not.toContain('R0');
  });

  it('asks for more near the end and selects on click', () => {
    const onEnd = vi.fn();
    const onSelect = vi.fn();
    render(
      <ResultList
        hits={many(30)}
        total={300}
        selected={null}
        onSelect={onSelect}
        onEndReached={onEnd}
      />,
    );
    expect(onEnd).toHaveBeenCalled();
    fireEvent.click(screen.getAllByTestId('result-row')[2]);
    expect(onSelect).toHaveBeenCalledWith(expect.objectContaining({ title: 'R2' }));
  });

  it('shows the value and package of a part', () => {
    render(
      <ResultList
        hits={[partHit]}
        total={1}
        selected={partHit}
        onSelect={() => {}}
        onEndReached={() => {}}
      />,
    );
    const row = screen.getByTestId('result-row');
    expect(row.textContent).toContain('10k');
    expect(row.textContent).toContain('R_0603_1608Metric');
    expect(row.getAttribute('aria-selected')).toBe('true');
  });
});
