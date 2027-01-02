import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Chart } from 'chart.js';
import {
  buildBaseTooltipAndScales,
  colorWithAlpha,
  createAcwrRiskBandsPlugin,
  prefersReducedMotion,
  readChartThemePalette,
} from './chartTheme';

function createMockCanvasContext() {
  return {
    save: vi.fn(),
    restore: vi.fn(),
    fillRect: vi.fn(),
    fillText: vi.fn(),
    setLineDash: vi.fn(),
    beginPath: vi.fn(),
    moveTo: vi.fn(),
    lineTo: vi.fn(),
    stroke: vi.fn(),
    fillStyle: '',
    strokeStyle: '',
    font: '',
    textAlign: 'left' as CanvasTextAlign,
    textBaseline: 'alphabetic' as CanvasTextBaseline,
    lineWidth: 1,
  };
}

describe('chartTheme', () => {
  afterEach(() => {
    vi.restoreAllMocks();
    for (const token of [
      '--series-ctl',
      '--brand-primary',
      '--series-run',
      '--series-bike',
      '--series-swim',
      '--series-strength',
      '--series-other',
    ]) {
      document.documentElement.style.removeProperty(token);
    }
  });

  it('should detect reduced motion preference via matchMedia', () => {
    Object.defineProperty(window, 'matchMedia', {
      configurable: true,
      writable: true,
      value: vi.fn().mockReturnValue({ matches: true }),
    });
    expect(prefersReducedMotion()).toBe(true);
    expect(readChartThemePalette(true).animationDurationMs).toBe(0);

    Object.defineProperty(window, 'matchMedia', {
      configurable: true,
      writable: true,
      value: vi.fn().mockReturnValue({ matches: false }),
    });
    expect(prefersReducedMotion()).toBe(false);
    expect(readChartThemePalette(false).animationDurationMs).toBe(320);
  });

  it('should read CSS variables with sensible fallbacks', () => {
    document.documentElement.style.setProperty('--series-ctl', '#123456');
    document.documentElement.style.setProperty('--brand-primary', '#112233');
    document.documentElement.style.setProperty('--series-run', '#223344');
    document.documentElement.style.setProperty('--series-bike', '#334455');
    document.documentElement.style.setProperty('--series-swim', '#445566');
    document.documentElement.style.setProperty('--series-strength', '#556677');
    document.documentElement.style.setProperty('--series-other', '#667788');
    const palette = readChartThemePalette();
    expect(palette.seriesCtl).toBe('#123456');
    expect(palette.brandPrimary).toBe('#112233');
    expect(palette.seriesRun).toBe('#223344');
    expect(palette.seriesBike).toBe('#334455');
    expect(palette.seriesSwim).toBe('#445566');
    expect(palette.seriesStrength).toBe('#556677');
    expect(palette.seriesOther).toBe('#667788');
    expect(palette.textPrimary.length).toBeGreaterThan(0);

    const base = buildBaseTooltipAndScales(palette);
    expect(base.tooltip.backgroundColor).toBe(palette.bgElevated);
    expect(base.xScale.grid.display).toBe(false);
    expect(base.yGridStyle.color).toBe(palette.chartGrid);
  });

  it('should convert 3-digit hex, 6-digit hex, rgb, and rgba colors with alpha', () => {
    expect(colorWithAlpha('#0f8', 0.25)).toBe('rgba(0, 255, 136, 0.25)');
    expect(colorWithAlpha('#1f5e4b', 0.5)).toBe('rgba(31, 94, 75, 0.5)');
    expect(colorWithAlpha('rgb(10, 20, 30)', 0.4)).toBe('rgba(10, 20, 30, 0.4)');
    expect(colorWithAlpha('rgba(10, 20, 30, 0.9)', 0.1)).toBe('rgba(10, 20, 30, 0.1)');
    expect(colorWithAlpha('transparent', 0.5)).toBe('transparent');
  });

  it('should render ACWR risk zones and dashed thresholds via canvas plugin', () => {
    const palette = readChartThemePalette();
    const plugin = createAcwrRiskBandsPlugin(() => palette);
    const ctx = createMockCanvasContext();
    const yMap = new Map<number, number>([
      [0.8, 160],
      [1.3, 100],
      [1.5, 60],
    ]);

    const chartStub = {
      scales: {
        y: { getPixelForValue: (val: number) => yMap.get(val) ?? 200 },
      },
      chartArea: { left: 20, right: 320, top: 20, bottom: 200 },
      ctx,
    } as unknown as Chart<'line'>;

    plugin.beforeDatasetsDraw?.(chartStub, { cancelable: true }, {});

    expect(ctx.save).toHaveBeenCalledTimes(1);
    expect(ctx.fillRect).toHaveBeenCalledTimes(4);
    expect(ctx.fillText).toHaveBeenCalledWith('UNDERLOAD', 312, 164);
    expect(ctx.fillText).toHaveBeenCalledWith('SWEET SPOT', 312, 104);
    expect(ctx.fillText).toHaveBeenCalledWith('CAUTION', 312, 64);
    expect(ctx.fillText).toHaveBeenCalledWith('DANGER', 312, 24);
    expect(ctx.setLineDash).toHaveBeenCalledWith([4, 4]);
    expect(ctx.stroke).toHaveBeenCalledTimes(3);
    expect(ctx.restore).toHaveBeenCalledTimes(1);
  });

  it('should skip drawing when y scale is missing or skip tiny labels and out-of-bounds thresholds', () => {
    const palette = readChartThemePalette();
    const plugin = createAcwrRiskBandsPlugin(() => palette);
    const ctx = createMockCanvasContext();

    const noScaleChart = {
      scales: {},
      chartArea: { left: 0, right: 100, top: 0, bottom: 100 },
      ctx,
    } as unknown as Chart<'line'>;
    plugin.beforeDatasetsDraw?.(noScaleChart, { cancelable: true }, {});
    expect(ctx.save).not.toHaveBeenCalled();

    const tightChart = {
      scales: {
        y: { getPixelForValue: () => 5 },
      },
      chartArea: { left: 10, right: 200, top: 20, bottom: 100 },
      ctx,
    } as unknown as Chart<'line'>;
    plugin.beforeDatasetsDraw?.(tightChart, { cancelable: true }, {});
    expect(ctx.fillRect).toHaveBeenCalledTimes(1);
    expect(ctx.stroke).not.toHaveBeenCalled();
  });
});
