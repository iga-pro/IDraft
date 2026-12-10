import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import { AddSymbolDialog } from './AddSymbolDialog';
import { Toolbar } from './Toolbar';

beforeAll(() => initI18n('en'));
afterEach(cleanup);

const hits = [
  {
    kind: 'bundle',
    symbol_id: 'Device:R',
    footprint_id: 'Resistor_SMD:R_0603_1608Metric',
    value: '10k',
    title: 'Resistor 10k 0603',
    description: '',
    library: 'Device',
    package: '0603',
    params: [],
  },
  {
    kind: 'footprint',
    symbol_id: null,
    footprint_id: 'Resistor_SMD:R_0805_2012Metric',
    value: null,
    title: 'R_0805_2012Metric',
    description: '',
    library: 'Resistor_SMD',
    package: '0805',
    params: [],
  },
];

describe('AddSymbolDialog', () => {
  it('searches the libraries and hands back the part to place', async () => {
    const execute = vi.fn(async (id: string) => {
      if (id === 'library_search') return { hits, total: 2, parsed: null };
      if (id === 'library_get_symbol') return { id: 'Device:R', views: [{ unit: 1 }] };
      return {};
    });
    const onPick = vi.fn();
    render(<AddSymbolDialog open execute={execute} onPick={onPick} onClose={() => {}} />);
    fireEvent.change(screen.getByRole('searchbox'), { target: { value: 'resistor 10k 0603' } });
    const first = await screen.findByText('Resistor 10k 0603');
    expect(execute).toHaveBeenCalledWith(
      'library_search',
      expect.objectContaining({ query: 'resistor 10k 0603' }),
    );
    // A footprint alone cannot go on a schematic.
    expect(screen.getByText('R_0805_2012Metric').closest('button')!.disabled).toBe(true);
    fireEvent.click(first);
    await waitFor(() =>
      expect(onPick).toHaveBeenCalledWith({
        libId: 'Device:R',
        units: 1,
        properties: { Value: '10k', Footprint: 'Resistor_SMD:R_0603_1608Metric' },
      }),
    );
  });
});

describe('Toolbar', () => {
  it('starts a tool and shows its key', () => {
    const onAction = vi.fn();
    render(<Toolbar tool="select" preset="blender" onAction={onAction} onSelect={() => {}} />);
    const wire = screen.getByRole('button', { name: /Wire/ });
    expect(wire.getAttribute('title')).toContain('W');
    fireEvent.click(wire);
    expect(onAction).toHaveBeenCalledWith('wire');
    expect(screen.getByRole('button', { name: /Select/ }).getAttribute('aria-pressed')).toBe(
      'true',
    );
  });

  it('shows the KiCad keys with the KiCad set', () => {
    render(<Toolbar tool="wire" preset="kicad" onAction={() => {}} onSelect={() => {}} />);
    expect(
      screen.getByRole('button', { name: /Hierarchical label/ }).getAttribute('title'),
    ).toContain('H');
    expect(screen.getByRole('button', { name: /Wire/ }).getAttribute('aria-pressed')).toBe('true');
  });
});
