<script setup lang="ts">
import { computed } from 'vue';

interface Props {
  values: readonly number[];
  color?: string | undefined;
  baseline?: number | undefined;
  baselineBand?: readonly [number, number] | undefined;
  width?: number | undefined;
  height?: number | undefined;
  ariaLabel?: string | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  color: 'var(--brand-primary)',
  baseline: undefined,
  baselineBand: undefined,
  width: 140,
  height: 36,
  ariaLabel: undefined,
});

const padding = 4;

const geometry = computed(() => {
  const valid = props.values.filter((v) => Number.isFinite(v));
  if (valid.length === 0) {
    return null;
  }

  let min = Math.min(...valid);
  let max = Math.max(...valid);
  if (props.baseline !== undefined && Number.isFinite(props.baseline)) {
    min = Math.min(min, props.baseline);
    max = Math.max(max, props.baseline);
  }
  if (props.baselineBand) {
    min = Math.min(min, props.baselineBand[0]);
    max = Math.max(max, props.baselineBand[1]);
  }

  const range = max - min || 1;
  const innerW = Math.max(1, props.width - padding * 2);
  const innerH = Math.max(1, props.height - padding * 2);

  const toX = (index: number): number => {
    if (valid.length === 1) return padding + innerW / 2;
    return padding + (index / (valid.length - 1)) * innerW;
  };
  const toY = (val: number): number => padding + (1 - (val - min) / range) * innerH;

  const points = valid.map((val, idx) => ({ x: toX(idx), y: toY(val) }));
  const linePoints = points.map((p) => `${p.x.toFixed(1)},${p.y.toFixed(1)}`).join(' ');
  const first = points[0];
  const last = points[points.length - 1];
  const baseLineBottom = props.height - padding;

  const areaPath =
    first && last && points.length > 1
      ? `M ${first.x.toFixed(1)} ${baseLineBottom.toFixed(1)} L ${points
          .map((p) => `${p.x.toFixed(1)} ${p.y.toFixed(1)}`)
          .join(' L ')} L ${last.x.toFixed(1)} ${baseLineBottom.toFixed(1)} Z`
      : '';

  const baselineY =
    props.baseline !== undefined && Number.isFinite(props.baseline)
      ? toY(props.baseline)
      : undefined;

  const bandRect = props.baselineBand
    ? {
        y: toY(Math.max(props.baselineBand[0], props.baselineBand[1])),
        height: Math.max(2, Math.abs(toY(props.baselineBand[0]) - toY(props.baselineBand[1]))),
      }
    : undefined;

  return {
    points,
    linePoints,
    areaPath,
    last,
    baselineY,
    bandRect,
    isSingle: points.length === 1,
  };
});
</script>

<template>
  <svg
    class="sb-spark"
    :viewBox="`0 0 ${width} ${height}`"
    :style="{ height: `${height}px` }"
    preserveAspectRatio="none"
    :role="ariaLabel ? 'img' : undefined"
    :aria-label="ariaLabel"
    :aria-hidden="ariaLabel ? undefined : 'true'"
  >
    <template v-if="geometry">
      <rect
        v-if="geometry.bandRect"
        :x="padding"
        :y="geometry.bandRect.y"
        :width="width - padding * 2"
        :height="geometry.bandRect.height"
        :fill="color"
        fill-opacity="0.08"
      />

      <line
        v-if="geometry.baselineY !== undefined"
        :x1="padding"
        :y1="geometry.baselineY"
        :x2="width - padding"
        :y2="geometry.baselineY"
        stroke="var(--border-strong)"
        stroke-width="1"
        stroke-dasharray="2 3"
        vector-effect="non-scaling-stroke"
      />

      <path v-if="geometry.areaPath" :d="geometry.areaPath" :fill="color" fill-opacity="0.1" />

      <polyline
        v-if="!geometry.isSingle"
        :points="geometry.linePoints"
        fill="none"
        :stroke="color"
        stroke-width="1.75"
        stroke-linecap="round"
        stroke-linejoin="round"
        vector-effect="non-scaling-stroke"
      />

      <circle
        v-if="geometry.last"
        :cx="geometry.last.x"
        :cy="geometry.last.y"
        r="2.75"
        :fill="color"
        stroke="var(--bg-surface)"
        stroke-width="1.5"
      />
    </template>

    <line
      v-else
      :x1="padding"
      :y1="height / 2"
      :x2="width - padding"
      :y2="height / 2"
      stroke="var(--border-hairline)"
      stroke-width="1"
      stroke-dasharray="3 3"
    />
  </svg>
</template>

<style scoped>
.sb-spark {
  display: block;
  width: 100%;
  overflow: visible;
}
</style>
