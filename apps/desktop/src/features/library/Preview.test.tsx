import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { initI18n } from '../../i18n';
import { arcPath, Preview, viewBox } from './Preview';
import { footprintDetails, symbolDetails } from './testData';

beforeAll(() => initI18n('en'));
afterEach(cleanup);

describe('Preview', () => {
  it('preview_viewbox_from_bbox', () => {
    // 10 % of the larger side on every edge.
    expect(viewBox([0, 0, 10, 4])).toBe('-1 -1 12 6');
    expect(viewBox([-2, -1, 2, 1])).toBe('-2.4 -1.4 4.8 2.8');
    render(<Preview view={footprintDetails.view} kind="footprint" testId="pv" />);
    const svg = screen.getByTestId('pv');
    expect(svg.getAttribute('viewBox')).toBe(viewBox(footprintDetails.view.bbox));
  });

  it('draws pads as copper and silk lines as silk', () => {
    const { container } = render(<Preview view={footprintDetails.view} kind="footprint" />);
    expect(container.querySelectorAll('[data-role="copper"]')).toHaveLength(2);
    expect(container.querySelectorAll('[data-role="silk"]')).toHaveLength(1);
  });

  it('draws symbol pins with their numbers', () => {
    const { container } = render(<Preview view={symbolDetails().views[0].view} kind="symbol" />);
    expect(container.querySelector('[data-role="pin"]')).not.toBeNull();
    expect(container.textContent).toContain('1');
  });

  it('shows a placeholder for an empty view', () => {
    render(<Preview view={{ bbox: [0, 0, 0, 0], items: [] }} kind="symbol" testId="pv" />);
    expect(screen.queryByTestId('pv')).toBeNull();
    expect(screen.getByTestId('preview-empty')).toBeTruthy();
  });

  it('arcPath picks sweep and size from the middle point', () => {
    // Quarter circle of radius 1 around the origin, y down: (1,0) → (0,1) passing (0.707,0.707).
    expect(arcPath([1, 0], [Math.SQRT1_2, Math.SQRT1_2], [0, 1])).toBe('M 1 0 A 1 1 0 0 1 0 1');
    // Same ends, the long way round.
    expect(arcPath([1, 0], [-Math.SQRT1_2, -Math.SQRT1_2], [0, 1])).toBe('M 1 0 A 1 1 0 1 0 0 1');
    // Collinear points: a straight line.
    expect(arcPath([0, 0], [1, 0], [2, 0])).toBe('M 0 0 L 2 0');
  });
});
