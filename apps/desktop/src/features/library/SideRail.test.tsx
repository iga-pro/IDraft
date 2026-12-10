import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import { SideRail } from './SideRail';

beforeAll(() => initI18n('en'));
afterEach(cleanup);

describe('SideRail', () => {
  it('marks the current view and switches', () => {
    const onChange = vi.fn();
    render(<SideRail view="schematic" onChange={onChange} />);
    expect(screen.getByTestId('rail-schematic').getAttribute('aria-current')).toBe('page');
    expect(screen.getByTestId('rail-library').getAttribute('aria-current')).toBeNull();
    fireEvent.click(screen.getByTestId('rail-library'));
    expect(onChange).toHaveBeenCalledWith('library');
  });
});
