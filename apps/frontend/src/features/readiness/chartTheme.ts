import type { ChartOptions, Plugin } from 'chart.js';

/** Resolved CSS custom property palette for Chart.js canvases in active light/dark theme. */
export interface ChartThemePalette {
  readonly textPrimary: string;
  readonly textSecondary: string;
  readonly textMuted: string;
  readonly bgSurface: string;
  readonly bgElevated: string;
  readonly borderStrong: string;
  readonly chartGrid: string;
  readonly chartAxisLine: string;
  readonly brandPrimary: string;
  readonly seriesRun: string;
  readonly seriesBike: string;
  readonly seriesSwim: string;
  readonly seriesStrength: string;
  readonly seriesOther: string;
  readonly seriesCtl: string;
  readonly seriesAtl: string;
  readonly seriesTsb: string;
  readonly seriesHrv: string;
  readonly seriesRhr: string;
  readonly signalReady: string;
  readonly signalReadyText: string;
  readonly signalCaution: string;
  readonly signalCautionText: string;
  readonly signalRest: string;
  readonly signalRestText: string;
  readonly signalInfoText: string;
  readonly bandUnderload: string;
  readonly bandSweet: string;
  readonly bandCaution: string;
  readonly bandDanger: string;
  readonly fontDisplay: string;
  readonly fontBody: string;
  readonly fontMono: string;
  readonly animationDurationMs: number;
}

function readCssVar(styles: CSSStyleDeclaration | null, name: string, fallback: string): string {
  if (!styles) return fallback;
  const value = styles.getPropertyValue(name).trim();
  return value || fallback;
}

/** Detects whether the user has requested reduced motion. */
export function prefersReducedMotion(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return false;
  }
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/**
 * Reads computed CSS custom properties from `document.documentElement` so Chart.js
 * canvases repaint accurately when Switchback switches between light and dark themes.
 */
export function readChartThemePalette(_isDark?: boolean): ChartThemePalette {
  const styles =
    typeof document !== 'undefined' && typeof window !== 'undefined'
      ? window.getComputedStyle(document.documentElement)
      : null;

  return {
    textPrimary: readCssVar(styles, '--text-primary', '#182026'),
    textSecondary: readCssVar(styles, '--text-secondary', '#4a5660'),
    textMuted: readCssVar(styles, '--text-muted', '#606b74'),
    bgSurface: readCssVar(styles, '--bg-surface', '#ffffff'),
    bgElevated: readCssVar(styles, '--bg-elevated', '#ffffff'),
    borderStrong: readCssVar(styles, '--border-strong', '#cbd1d8'),
    chartGrid: readCssVar(styles, '--chart-grid', '#eceae4'),
    chartAxisLine: readCssVar(styles, '--chart-axis-line', '#d5d9df'),
    brandPrimary: readCssVar(styles, '--brand-primary', '#1f5e4b'),
    seriesRun: readCssVar(styles, '--series-run', '#1f5e4b'),
    seriesBike: readCssVar(styles, '--series-bike', '#2b628a'),
    seriesSwim: readCssVar(styles, '--series-swim', '#1b7a8c'),
    seriesStrength: readCssVar(styles, '--series-strength', '#6b584a'),
    seriesOther: readCssVar(styles, '--series-other', '#636d76'),
    seriesCtl: readCssVar(styles, '--series-ctl', '#1f5e4b'),
    seriesAtl: readCssVar(styles, '--series-atl', '#c97a16'),
    seriesTsb: readCssVar(styles, '--series-tsb', '#4a6fa5'),
    seriesHrv: readCssVar(styles, '--series-hrv', '#267365'),
    seriesRhr: readCssVar(styles, '--series-rhr', '#b84740'),
    signalReady: readCssVar(styles, '--signal-ready', '#1f7a5a'),
    signalReadyText: readCssVar(styles, '--signal-ready-text', '#165e44'),
    signalCaution: readCssVar(styles, '--signal-caution', '#c97a16'),
    signalCautionText: readCssVar(styles, '--signal-caution-text', '#8e5207'),
    signalRest: readCssVar(styles, '--signal-rest', '#c2413b'),
    signalRestText: readCssVar(styles, '--signal-rest-text', '#9a2e29'),
    signalInfoText: readCssVar(styles, '--signal-info-text', '#204b6b'),
    bandUnderload: readCssVar(styles, '--chart-band-underload', 'rgba(74, 111, 165, 0.08)'),
    bandSweet: readCssVar(styles, '--chart-band-sweet', 'rgba(31, 122, 90, 0.09)'),
    bandCaution: readCssVar(styles, '--chart-band-caution', 'rgba(201, 122, 22, 0.1)'),
    bandDanger: readCssVar(styles, '--chart-band-danger', 'rgba(194, 65, 59, 0.1)'),
    fontDisplay: readCssVar(styles, '--font-display', "'Instrument Sans', sans-serif"),
    fontBody: readCssVar(styles, '--font-body', "'Plus Jakarta Sans', sans-serif"),
    fontMono: readCssVar(styles, '--font-mono', "'JetBrains Mono', monospace"),
    animationDurationMs: prefersReducedMotion() ? 0 : 320,
  };
}

/** Converts a CSS color (hex or rgb) into an `rgba(..., alpha)` string for chart washes. */
export function colorWithAlpha(color: string, alpha: number): string {
  const trimmed = color.trim();
  if (trimmed.startsWith('#')) {
    const hex = trimmed.slice(1);
    const fullHex =
      hex.length === 3
        ? hex
            .split('')
            .map((ch) => `${ch}${ch}`)
            .join('')
        : hex;
    if (fullHex.length === 6) {
      const r = Number.parseInt(fullHex.slice(0, 2), 16);
      const g = Number.parseInt(fullHex.slice(2, 4), 16);
      const b = Number.parseInt(fullHex.slice(4, 6), 16);
      if (Number.isFinite(r) && Number.isFinite(g) && Number.isFinite(b)) {
        return `rgba(${r}, ${g}, ${b}, ${alpha})`;
      }
    }
  }
  const rgbMatch = /^rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/.exec(trimmed);
  if (rgbMatch && rgbMatch[1] && rgbMatch[2] && rgbMatch[3]) {
    return `rgba(${rgbMatch[1]}, ${rgbMatch[2]}, ${rgbMatch[3]}, ${alpha})`;
  }
  return trimmed;
}

/** Shared Alpine-Survey Chart.js options baseline (hairline horizontal gridlines, zero vertical gridlines). */
export function buildBaseTooltipAndScales(palette: ChartThemePalette): {
  tooltip: NonNullable<NonNullable<ChartOptions['plugins']>['tooltip']>;
  xScale: {
    grid: { display: false };
    border: { display: false };
    ticks: {
      color: string;
      font: { family: string; size: number; weight: number };
      maxTicksLimit: number;
      maxRotation: number;
    };
  };
  yTickStyle: {
    color: string;
    font: { family: string; size: number; weight: number };
  };
  yGridStyle: {
    color: string;
    lineWidth: number;
  };
} {
  return {
    tooltip: {
      backgroundColor: palette.bgElevated,
      borderColor: palette.borderStrong,
      borderWidth: 1,
      cornerRadius: 8,
      padding: 10,
      titleColor: palette.textPrimary,
      bodyColor: palette.textSecondary,
      titleFont: { family: palette.fontDisplay, size: 12, weight: 600 },
      bodyFont: { family: palette.fontMono, size: 12, weight: 500 },
      displayColors: true,
      boxWidth: 8,
      boxHeight: 8,
    },
    xScale: {
      grid: { display: false },
      border: { display: false },
      ticks: {
        color: palette.textMuted,
        font: { family: palette.fontBody, size: 11, weight: 500 },
        maxTicksLimit: 6,
        maxRotation: 0,
      },
    },
    yTickStyle: {
      color: palette.textMuted,
      font: { family: palette.fontMono, size: 11, weight: 500 },
    },
    yGridStyle: {
      color: palette.chartGrid,
      lineWidth: 1,
    },
  };
}

interface AcwrBandSpec {
  readonly yTop: number;
  readonly yBottom: number;
  readonly fill: string;
  readonly label: string;
  readonly labelColor: string;
}

interface ChartBounds {
  readonly left: number;
  readonly right: number;
  readonly top: number;
  readonly bottom: number;
}

function buildAcwrZones(
  bounds: ChartBounds,
  palette: ChartThemePalette,
  getY: (val: number) => number,
): AcwrBandSpec[] {
  const y08 = getY(0.8);
  const y13 = getY(1.3);
  const y15 = getY(1.5);
  return [
    {
      yTop: y08,
      yBottom: bounds.bottom,
      fill: palette.bandUnderload,
      label: 'UNDERLOAD',
      labelColor: palette.signalInfoText,
    },
    {
      yTop: y13,
      yBottom: y08,
      fill: palette.bandSweet,
      label: 'SWEET SPOT',
      labelColor: palette.signalReadyText,
    },
    {
      yTop: y15,
      yBottom: y13,
      fill: palette.bandCaution,
      label: 'CAUTION',
      labelColor: palette.signalCautionText,
    },
    {
      yTop: bounds.top,
      yBottom: y15,
      fill: palette.bandDanger,
      label: 'DANGER',
      labelColor: palette.signalRestText,
    },
  ];
}

function drawAcwrZones(
  ctx: CanvasRenderingContext2D,
  bounds: ChartBounds,
  palette: ChartThemePalette,
  zones: readonly AcwrBandSpec[],
): void {
  const width = bounds.right - bounds.left;
  for (const zone of zones) {
    const bandHeight = zone.yBottom - zone.yTop;
    if (bandHeight <= 0) continue;
    ctx.fillStyle = zone.fill;
    ctx.fillRect(bounds.left, zone.yTop, width, bandHeight);
    if (bandHeight >= 14) {
      ctx.font = `600 9px ${palette.fontBody}`;
      ctx.fillStyle = zone.labelColor;
      ctx.textAlign = 'right';
      ctx.textBaseline = 'top';
      ctx.fillText(zone.label, bounds.right - 8, zone.yTop + 4);
    }
  }
}

function drawAcwrThresholds(
  ctx: CanvasRenderingContext2D,
  bounds: ChartBounds,
  palette: ChartThemePalette,
  getPixel: (val: number) => number,
): void {
  const thresholds = [
    { value: 0.8, color: colorWithAlpha(palette.seriesTsb, 0.45) },
    { value: 1.3, color: colorWithAlpha(palette.signalReady, 0.5) },
    { value: 1.5, color: colorWithAlpha(palette.signalCaution, 0.55) },
  ];
  ctx.lineWidth = 1;
  ctx.setLineDash([4, 4]);
  for (const threshold of thresholds) {
    const yPx = getPixel(threshold.value);
    if (yPx >= bounds.top && yPx <= bounds.bottom) {
      ctx.strokeStyle = threshold.color;
      ctx.beginPath();
      ctx.moveTo(bounds.left, yPx);
      ctx.lineTo(bounds.right, yPx);
      ctx.stroke();
    }
  }
}

/**
 * Chart.js plugin rendering shaded ACWR risk zones (`<0.8` Underload, `0.8–1.3` Sweet Spot,
 * `1.3–1.5` Caution, `>1.5` Danger) with dashed threshold hairlines and AA-legible zone labels.
 */
export function createAcwrRiskBandsPlugin(getPalette: () => ChartThemePalette): Plugin<'line'> {
  return {
    id: 'switchbackAcwrRiskBands',
    beforeDatasetsDraw(chart) {
      const yScale = chart.scales['y'];
      if (!yScale) return;

      const palette = getPalette();
      const bounds: ChartBounds = chart.chartArea;
      const clampY = (val: number): number =>
        Math.min(bounds.bottom, Math.max(bounds.top, yScale.getPixelForValue(val)));

      const { ctx } = chart;
      ctx.save();
      drawAcwrZones(ctx, bounds, palette, buildAcwrZones(bounds, palette, clampY));
      drawAcwrThresholds(ctx, bounds, palette, (val) => yScale.getPixelForValue(val));
      ctx.restore();
    },
  };
}
