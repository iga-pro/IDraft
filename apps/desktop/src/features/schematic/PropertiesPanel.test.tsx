import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { initI18n } from '../../i18n';
import { schematicStore } from '../../stores/schematic';
import { PropertiesPanel } from './PropertiesPanel';

beforeAll(() => initI18n('en'));
afterEach(cleanup);

const symbol = {
  id: 'R1',
  type: 'symbol',
  entity: {
    type: 'symbol',
    fields: [
      { key: 'Reference', value: 'R1' },
      { key: 'Value', value: '10k' },
      { key: 'Footprint', value: '' },
    ],
  },
};

describe('PropertiesPanel', () => {
  it('properties_panel_edits_fields', async () => {
    const execute = vi.fn(async (id: string) => (id === 'sch_get' ? symbol : {}));
    schematicStore.setState({ selection: new Set(['R1']) });
    render(<PropertiesPanel execute={execute} />);
    const value = (await screen.findByLabelText('Value')) as HTMLInputElement;
    expect(value.value).toBe('10k');
    fireEvent.change(value, { target: { value: '4k7' } });
    fireEvent.keyDown(value, { key: 'Enter' });
    await waitFor(() =>
      expect(execute).toHaveBeenCalledWith('sch_set_property', {
        id: 'R1',
        key: 'Value',
        value: '4k7',
      }),
    );
    // Leaving a field unchanged sends nothing.
    const reference = screen.getByLabelText('Reference');
    fireEvent.blur(reference);
    expect(execute.mock.calls.filter(([id]) => id === 'sch_set_property')).toHaveLength(1);
  });

  it('edits the text of a label', async () => {
    const label = {
      id: 'N1',
      type: 'label',
      entity: { type: 'label', text: 'SDA', kind: 'local' },
    };
    const execute = vi.fn(async (id: string) => (id === 'sch_get' ? label : {}));
    schematicStore.setState({ selection: new Set(['N1']) });
    render(<PropertiesPanel execute={execute} />);
    const text = await screen.findByLabelText('Net name');
    fireEvent.change(text, { target: { value: 'SCL' } });
    fireEvent.blur(text);
    await waitFor(() =>
      expect(execute).toHaveBeenCalledWith('sch_set_label', { id: 'N1', text: 'SCL' }),
    );
  });

  it('says how many objects are selected when there are several', () => {
    schematicStore.setState({ selection: new Set(['R1', 'R2']) });
    render(<PropertiesPanel execute={vi.fn()} />);
    expect(screen.getByTestId('properties').textContent).toContain('2 objects selected');
  });
});
