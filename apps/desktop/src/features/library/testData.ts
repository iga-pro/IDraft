// Test data shared by the library view tests.
import type { FootprintDetails, SearchHit, SymbolDetails } from '../../lib/ipc';

export const partHit: SearchHit = {
  kind: 'part',
  symbol_id: 'Device:R',
  footprint_id: 'Resistor_SMD:R_0603_1608Metric',
  value: '10k',
  title: 'R / R_0603_1608Metric',
  description: 'Resistor',
  library: 'Device',
  package: '0603',
  params: ['10kΩ'],
};

export function symbolDetails(over: { datasheet?: string; units?: number } = {}): SymbolDetails {
  const units = over.units ?? 1;
  const pin = (n: string, name: string, unit: number) => ({
    unit,
    body_style: 1,
    pins: [
      {
        electrical: 'passive',
        shape: 'line',
        at: [0, 3.81, 270] as [number, number, number],
        length: 1.27,
        name,
        number: n,
        hidden: false,
      },
    ],
  });
  return {
    id: 'Device:R',
    library: 'Device',
    symbol: {
      name: 'R',
      extends: null,
      power: false,
      properties: [
        { key: 'Reference', value: 'R', at: null, hidden: false },
        { key: 'Value', value: 'R', at: null, hidden: false },
        { key: 'Footprint', value: '', at: null, hidden: true },
        { key: 'Datasheet', value: over.datasheet ?? '~', at: null, hidden: true },
        { key: 'Description', value: 'Resistor', at: null, hidden: true },
        { key: 'ki_keywords', value: 'R res resistor', at: null, hidden: true },
      ],
      units: Array.from({ length: units }, (_, i) => pin(String(i + 1), `P${i + 1}`, i + 1)),
    },
    views: Array.from({ length: units }, (_, i) => ({
      unit: i + 1,
      body_style: 1,
      view: {
        bbox: [-1, -4, 1, 4] as [number, number, number, number],
        items: [
          {
            type: 'rect' as const,
            a: [-1, -2.5] as [number, number],
            b: [1, 2.5] as [number, number],
            width: 0.254,
            fill: 'none' as const,
            role: 'body',
          },
          {
            type: 'pin' as const,
            a: [0, -3.81] as [number, number],
            b: [0, -2.54] as [number, number],
            number: String(i + 1),
            name: `P${i + 1}`,
            number_visible: true,
            name_visible: false,
            role: 'pin',
          },
        ],
      },
    })),
  };
}

export const footprintDetails: FootprintDetails = {
  id: 'Resistor_SMD:R_0603_1608Metric',
  library: 'Resistor_SMD',
  footprint: {
    name: 'R_0603_1608Metric',
    description: 'Resistor SMD 0603 (1608 Metric)',
    tags: 'resistor',
    attributes: ['smd'],
    properties: [],
    pads: [
      { number: '1', kind: 'smd', shape: 'roundrect' },
      { number: '2', kind: 'smd', shape: 'roundrect' },
    ],
  },
  view: {
    bbox: [-1.48, -0.73, 1.48, 0.73],
    items: [
      {
        type: 'pad',
        at: [-0.825, 0],
        size: [0.8, 0.95],
        angle: 0,
        shape: 'roundrect',
        number: '1',
        drill: null,
        role: 'F.Cu',
      },
      {
        type: 'pad',
        at: [0.825, 0],
        size: [0.8, 0.95],
        angle: 0,
        shape: 'roundrect',
        number: '2',
        drill: null,
        role: 'F.Cu',
      },
      { type: 'line', a: [-0.24, -0.5], b: [0.24, -0.5], width: 0.12, role: 'F.SilkS' },
    ],
  },
  model: { state: 'downloadable' },
};
