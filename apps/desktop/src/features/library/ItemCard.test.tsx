import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import { ItemCard } from './ItemCard';
import { footprintDetails, partHit, symbolDetails } from './testData';

vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));

beforeAll(() => initI18n('en'));
afterEach(cleanup);

describe('ItemCard', () => {
  it('card_shows_previews_and_pins', () => {
    render(
      <ItemCard
        hit={partHit}
        details={{
          symbol: symbolDetails({ units: 2 }),
          footprint: footprintDetails,
          loading: false,
        }}
        fetching={null}
        onFetchModel={() => {}}
      />,
    );
    expect(screen.getByTestId('preview-symbol')).toBeTruthy();
    expect(screen.getByTestId('preview-footprint')).toBeTruthy();
    expect(screen.getByTestId('card-title').textContent).toContain('R');
    expect(screen.getByTestId('card-value').textContent).toBe('10k');
    // Two units: a switcher, and the pins of the chosen unit.
    const units = screen.getAllByTestId('unit-tab');
    expect(units).toHaveLength(2);
    expect(screen.getAllByTestId('pin-row').map((r) => r.textContent)).toEqual(['1P1passive']);
    fireEvent.click(units[1]);
    expect(screen.getAllByTestId('pin-row').map((r) => r.textContent)).toEqual(['2P2passive']);
    expect(screen.getByTestId('card-pads').textContent).toContain('2');
  });

  it('datasheet_tilde_shows_no_link', () => {
    const props = { hit: partHit, fetching: null, onFetchModel: () => {} };
    render(
      <ItemCard
        {...props}
        details={{ symbol: symbolDetails(), footprint: null, loading: false }}
      />,
    );
    expect(screen.queryByTestId('card-datasheet')).toBeNull();
    cleanup();
    render(
      <ItemCard
        {...props}
        details={{
          symbol: symbolDetails({ datasheet: 'file:///etc/passwd' }),
          footprint: null,
          loading: false,
        }}
      />,
    );
    expect(screen.queryByTestId('card-datasheet')).toBeNull();
    cleanup();
    render(
      <ItemCard
        {...props}
        details={{
          symbol: symbolDetails({ datasheet: 'https://example.com/r.pdf' }),
          footprint: null,
          loading: false,
        }}
      />,
    );
    expect(screen.getByTestId('card-datasheet').getAttribute('href')).toBe(
      'https://example.com/r.pdf',
    );
  });

  it('offers to download a 3D model, then shows progress', () => {
    const onFetch = vi.fn();
    const details = { symbol: null, footprint: footprintDetails, loading: false };
    const hit = { ...partHit, kind: 'footprint' as const, symbol_id: null };
    render(<ItemCard hit={hit} details={details} fetching={null} onFetchModel={onFetch} />);
    fireEvent.click(screen.getByTestId('model-fetch'));
    expect(onFetch).toHaveBeenCalledWith('Resistor_SMD:R_0603_1608Metric');
    cleanup();
    render(
      <ItemCard
        hit={hit}
        details={details}
        fetching={footprintDetails.id}
        onFetchModel={onFetch}
      />,
    );
    expect(screen.getByTestId('model-fetch').hasAttribute('disabled')).toBe(true);
    cleanup();
    render(
      <ItemCard
        hit={hit}
        details={{
          ...details,
          footprint: { ...footprintDetails, model: { state: 'available', path: '/m/R.step' } },
        }}
        fetching={null}
        onFetchModel={onFetch}
      />,
    );
    expect(screen.queryByTestId('model-fetch')).toBeNull();
    expect(screen.getByTestId('model-state').textContent).toContain('/m/R.step');
  });

  it('places the part on the schematic with its value and footprint', () => {
    const onPlace = vi.fn();
    render(
      <ItemCard
        hit={partHit}
        details={{
          symbol: symbolDetails({ units: 2 }),
          footprint: footprintDetails,
          loading: false,
        }}
        fetching={null}
        onFetchModel={() => {}}
        onPlace={onPlace}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Place on schematic' }));
    expect(onPlace).toHaveBeenCalledWith(
      expect.objectContaining({ libId: partHit.symbol_id, units: 2 }),
    );
  });
});
