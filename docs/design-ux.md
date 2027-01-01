# Switchback — Frozen UX & Design System Specification

> **Status:** FROZEN DESIGN CONTRACT (`DES-UX`)  
> **Brand:** **Switchback** — *Rise through every turn.*  
> **Target:** `apps/frontend/src/styles/tokens.css` (Tailwind v4 + Vue 3 `<script setup lang="ts">` + Chart.js)  
> **Accessibility Baseline:** WCAG 2.1 Level AA (all contrast ratios verified mathematically in §1.4)  
> **Source Authority:** [`docs/design-spec.md`](../docs/design-spec.md) & [`.agentwork/brief.md`](./brief.md)

Frontend builders (`SC-0-FE` and Wave 4 feature slices) **MUST** translate the exact token names and values in this document into `apps/frontend/src/styles/tokens.css` and consume **only** semantic CSS custom properties in components. Hardcoded hex colors, ad-hoc spacing values, non-tabular numerals on telemetry, or off-contract gradients will fail UX review.

---

## 1. Design Direction & Complete Color Palette

### 1.1 Aesthetic Direction — Editorial Alpine-Survey (Anti-"AI Slop")

Switchback feels like a modern Swiss topographic survey notebook crossed with a calm endurance-coaching brief:

- **Light-first canvas:** Warm mineral alabaster (`#FAF9F6`) with pure white (`#FFFFFF`) elevated sheets separated by crisp `1px` hairlines (`#E5E7EB`). Elevation uses whisper-quiet shadows only on floating overlays, modals, popovers, and the Coach drawer.
- **Restrained botanical ink:** Deep Alpine Pine (`#1F5E4B`) carries primary actions, active navigation markers, and brand identity. Recovery signals stay earthy and legible — never neon lime, electric amber, or fluorescent crimson.
- **Zero "AI slop":** Strictly **no** purple/indigo gradients, **no** glassmorphic card soup, **no** dark-mode-only cyber neon, **no** glowing borders, **no** intervals.icu chart walls. White space, hairline geometry, and tabular telemetry establish authority.
- **Subtle topographic motif:** Hairline elevation contour lines (`opacity <= 0.12` light / `<= 0.16` dark) ground the logo mark, login card backdrop, and empty states.
- **Calm, opinionated hierarchy:** Surface the single daily decision (ready / caution / rest + pending proposal diff) before secondary trends and deep splits.

### 1.2 Theme Activation Contract (Light-First + `.dark` + `prefers-color-scheme`)

- **Default:** Light palette in `:root`. `useTheme` initializes from `localStorage.getItem('switchback-theme')` defaulting to `'light'` (preserving Switchback's light-first brand identity). Allowed values: `'light' | 'dark' | 'system'`.
- **DOM classes on `<html>`:**
  - `'light'` → `<html class="light">` (forces light even when OS is dark)
  - `'dark'` → `<html class="dark">` (forces dark even when OS is light)
  - `'system'` → neither `.light` nor `.dark` on `<html>`; `@media (prefers-color-scheme: dark)` automatically activates the dark palette via `:root:not(.light)`.
- **Zero-FOUC bootstrap:** Place a synchronous inline script inside `apps/frontend/index.html` `<head>` before stylesheet mount to apply `.dark` / `.light` from `localStorage` immediately.
- **Tailwind v4 hook:** Add `@custom-variant dark (&:where(.dark, .dark *));` in `tokens.css` so any `dark:` utility stays synchronized with `.dark` (and advise binding Tailwind color utilities directly to `var(--*)` tokens so theme switching requires zero duplicated `dark:` classes).
- **Native form chrome:** Set `color-scheme: light;` on `:root` and `color-scheme: dark;` on `:root.dark` (and inside `@media (prefers-color-scheme: dark) { :root:not(.light) { ... } }`).

### 1.3 Complete Color Token Matrix (Light-First Default + Dark Alternate)

| Token Name | Light Value (Hex) | Light HSL | Dark Value (Hex) | Dark HSL | Semantic Role |
|---|---|---|---|---|---|
| **Surfaces & Canvas** | | | | | |
| `--bg-canvas` | `#FAF9F6` | `hsl(45, 29%, 97%)` | `#0F1412` | `hsl(156, 14%, 7%)` | App viewport & main scroll canvas |
| `--bg-surface` | `#FFFFFF` | `hsl(0, 0%, 100%)` | `#161D1A` | `hsl(154, 14%, 10%)` | Cards, sidebar, topbar, table panels |
| `--bg-subtle` | `#F3F1EC` | `hsl(43, 23%, 94%)` | `#1C2521` | `hsl(153, 14%, 13%)` | Grouped wells, code blocks, table headers, inactive tabs, diff "before" panel |
| `--bg-elevated` | `#FFFFFF` | `hsl(0, 0%, 100%)` | `#202B26` | `hsl(153, 15%, 15%)` | Modals, popovers, dropdowns, chart tooltips, toasts, Coach drawer |
| `--bg-muted` | `#ECEAE3` | `hsl(47, 19%, 91%)` | `#24302B` | `hsl(155, 14%, 16%)` | Disabled fills, skeleton base, progress tracks, badge neutral bg |
| `--bg-hover` | `#F0EEE8` | `hsl(45, 19%, 93%)` | `#222D28` | `hsl(153, 14%, 15%)` | Hover tint for ghost buttons, table rows, nav items |
| `--bg-active` | `#E7E4DC` | `hsl(44, 18%, 88%)` | `#293731` | `hsl(154, 15%, 19%)` | Pressed state for neutral controls |
| `--bg-backdrop` | `rgba(24, 32, 38, 0.36)` | — | `rgba(7, 10, 9, 0.68)` | — | Modal / mobile drawer scrim overlay |
| **Borders & Focus** | | | | | |
| `--border-hairline` | `#E5E7EB` | `hsl(220, 13%, 91%)` | `#283530` | `hsl(157, 14%, 18%)` | Default `1px` card, divider, table row & shell borders |
| `--border-strong` | `#CBD1D8` | `hsl(212, 13%, 82%)` | `#384A43` | `hsl(157, 14%, 25%)` | Emphasized card border, popover edge, hover outline |
| `--border-control` | `#8A949E` | `hsl(210, 9%, 58%)` | `#627870` | `hsl(158, 10%, 43%)` | Form input/select/checkbox stroke (meets 3:1 UI non-text contrast) |
| `--border-focus` | `#1F5E4B` | `hsl(162, 50%, 25%)` | `#67C4A5` | `hsl(160, 44%, 59%)` | Focused input border |
| `--focus-ring` | `#1F5E4B` | `hsl(162, 50%, 25%)` | `#67C4A5` | `hsl(160, 44%, 59%)` | `2px solid` `:focus-visible` outline |
| `--focus-ring-soft` | `rgba(31, 94, 75, 0.16)` | — | `rgba(103, 196, 165, 0.24)` | — | Subtle focus halo on inputs/toggles |
| `--focus-ring-offset` | `#FAF9F6` | — | `#0F1412` | — | `outline-offset` surface gap |
| **Typography Ink** | | | | | |
| `--text-primary` | `#182026` | `hsl(206, 23%, 12%)` | `#EDF0EE` | `hsl(140, 9%, 94%)` | Headings, hero metrics, primary body copy |
| `--text-secondary` | `#4A5660` | `hsl(207, 13%, 33%)` | `#B4BEB9` | `hsl(150, 7%, 73%)` | Descriptions, metadata, nav labels, table headers |
| `--text-muted` | `#606B74` | `hsl(207, 9%, 42%)` | `#8E9B95` | `hsl(152, 7%, 58%)` | Captions, timestamps, placeholders, unit suffixes (AA >= 4.5:1) |
| `--text-inverse` | `#FAF9F6` | `hsl(45, 29%, 97%)` | `#0F1412` | `hsl(156, 14%, 7%)` | Text on inverted tooltips / solid surfaces |
| `--text-on-brand` | `#FFFFFF` | `hsl(0, 0%, 100%)` | `#0F1412` | `hsl(156, 14%, 7%)` | Foreground on `--brand-primary` buttons |
| `--text-on-signal` | `#FFFFFF` | `hsl(0, 0%, 100%)` | `#0F1412` | `hsl(156, 14%, 7%)` | Foreground on solid ready/rest buttons |
| `--text-on-caution` | `#182026` | `hsl(206, 23%, 12%)` | `#0F1412` | `hsl(156, 14%, 7%)` | Foreground on solid `--signal-caution` buttons (AA >= 4.9:1) |
| **Brand (Deep Alpine Pine)** | | | | | |
| `--brand-primary` | `#1F5E4B` | `hsl(162, 50%, 25%)` | `#4DB391` | `hsl(160, 40%, 50%)` | Primary buttons, active tab bar, logo mark, links |
| `--brand-hover` | `#174839` | `hsl(162, 52%, 19%)` | `#67C4A5` | `hsl(160, 44%, 59%)` | Hover state for primary actions |
| `--brand-active` | `#12382C` | `hsl(161, 51%, 15%)` | `#3D997A` | `hsl(160, 43%, 42%)` | Pressed state for primary actions |
| `--brand-soft` | `#E6F0EC` | `hsl(156, 26%, 92%)` | `#183229` | `hsl(159, 35%, 15%)` | Active nav bg, soft pill bg, Coach user tint, diff "after" wash |
| `--brand-text` | `#1A503F` | `hsl(161, 51%, 21%)` | `#7AD0B3` | `hsl(160, 48%, 65%)` | Text inside `--brand-soft` badges/banners |
| **Semantic Recovery & Status Signals** | | | | | |
| `--signal-ready` | `#1F7A5A` | `hsl(159, 59%, 30%)` | `#48BA8D` | `hsl(156, 45%, 51%)` | Balanced / Ready dots, borders, icons, solid accept buttons |
| `--signal-ready-hover` | `#186449` | `hsl(159, 61%, 24%)` | `#63CCA2` | `hsl(156, 50%, 59%)` | Hover on solid ready button |
| `--signal-ready-soft` | `#E6F4EE` | `hsl(154, 41%, 93%)` | `#152F25` | `hsl(157, 38%, 13%)` | Ready badge/callout/diff-after background |
| `--signal-ready-text` | `#165E44` | `hsl(158, 62%, 23%)` | `#72D1AB` | `hsl(156, 51%, 63%)` | Text inside `--signal-ready-soft` (AA >= 6.8:1) |
| `--signal-caution` | `#C97A16` | `hsl(34, 80%, 44%)` | `#E3A143` | `hsl(35, 74%, 58%)` | Caution / Strain dots, borders, icons, chart bars (UI >= 3.1:1) |
| `--signal-caution-hover` | `#B06910` | `hsl(33, 83%, 38%)` | `#ECB25E` | `hsl(35, 79%, 65%)` | Hover on solid caution control |
| `--signal-caution-soft` | `#FDF2E3` | `hsl(35, 87%, 94%)` | `#332613` | `hsl(36, 46%, 14%)` | Caution badge/banner background |
| `--signal-caution-text` | `#8E5207` | `hsl(33, 91%, 29%)` | `#F0BE73` | `hsl(36, 80%, 70%)` | **Required** text color for caution labels & badges (AA >= 5.6:1) |
| `--signal-rest` | `#C2413B` | `hsl(3, 53%, 50%)` | `#E06C65` | `hsl(3, 66%, 64%)` | Overreaching / Rest / Danger indicators & solid destructive CTA |
| `--signal-rest-hover` | `#A83530` | `hsl(3, 56%, 42%)` | `#E9837C` | `hsl(4, 71%, 70%)` | Hover on solid danger/rest button |
| `--signal-rest-soft` | `#FBEAE9` | `hsl(4, 69%, 95%)` | `#361C1B` | `hsl(2, 33%, 16%)` | Rest/error/removed-diff background |
| `--signal-rest-text` | `#9A2E29` | `hsl(3, 58%, 38%)` | `#F09792` | `hsl(3, 75%, 76%)` | Text inside `--signal-rest-soft` (AA >= 6.4:1) |
| `--signal-info` | `#2B628A` | `hsl(205, 52%, 35%)` | `#6CA8D4` | `hsl(205, 55%, 63%)` | Syncing / neutral advisory icon & border |
| `--signal-info-soft` | `#E9F2F8` | `hsl(204, 52%, 94%)` | `#182A36` | `hsl(204, 38%, 15%)` | Info banner / neutral note background |
| `--signal-info-text` | `#204B6B` | `hsl(206, 54%, 27%)` | `#94C3E6` | `hsl(206, 62%, 74%)` | Text inside `--signal-info-soft` (AA >= 7.8:1) |
| **Sport Series Palette** | | | | | |
| `--series-run` | `#1F5E4B` | `hsl(162, 50%, 25%)` | `#4DB391` | `hsl(160, 40%, 50%)` | Running series & sport badge stroke |
| `--series-bike` | `#2B628A` | `hsl(205, 52%, 35%)` | `#6CA8D4` | `hsl(205, 55%, 63%)` | Cycling series & sport badge stroke |
| `--series-swim` | `#1B7A8C` | `hsl(190, 68%, 33%)` | `#4FBFD1` | `hsl(188, 59%, 56%)` | Swimming series & sport badge stroke |
| `--series-strength` | `#6B584A` | `hsl(25, 18%, 35%)` | `#B89E8A` | `hsl(26, 25%, 63%)` | Strength / mobility series |
| `--series-other` | `#636D76` | `hsl(208, 9%, 42%)` | `#9BA8A2` | `hsl(152, 8%, 63%)` | Other Garmin activity types |
| **Physiology & Load Chart Series** | | | | | |
| `--series-ctl` | `#1F5E4B` | `hsl(162, 50%, 25%)` | `#4DB391` | `hsl(160, 40%, 50%)` | Chronic Training Load (Fitness) |
| `--series-atl` | `#C97A16` | `hsl(34, 80%, 44%)` | `#E3A143` | `hsl(35, 74%, 58%)` | Acute Training Load (Fatigue) |
| `--series-tsb` | `#4A6FA5` | `hsl(216, 38%, 47%)` | `#7FA6DC` | `hsl(215, 57%, 68%)` | Training Stress Balance (Form) |
| `--series-hrv` | `#267365` | `hsl(169, 50%, 30%)` | `#56C2AC` | `hsl(168, 47%, 55%)` | HRV nightly / 7d trend |
| `--series-rhr` | `#B84740` | `hsl(4, 49%, 49%)` | `#E07870` | `hsl(4, 65%, 66%)` | Resting Heart Rate |
| **HR / Power Zones (Z1–Z5)** | | | | | |
| `--zone-1` | `#768794` | `hsl(206, 12%, 52%)` | `#7D8E99` | `hsl(204, 12%, 55%)` | Z1 Recovery (muted slate) |
| `--zone-2` | `#2F7D63` | `hsl(160, 45%, 34%)` | `#48BA8D` | `hsl(156, 45%, 51%)` | Z2 Aerobic / Endurance (alpine pine) |
| `--zone-3` | `#C97A16` | `hsl(34, 80%, 44%)` | `#E3A143` | `hsl(35, 74%, 58%)` | Z3 Tempo (warm ochre) |
| `--zone-4` | `#C95D2E` | `hsl(18, 63%, 48%)` | `#E38454` | `hsl(20, 72%, 61%)` | Z4 Threshold (terracotta) |
| `--zone-5` | `#B83630` | `hsl(3, 59%, 45%)` | `#E06C65` | `hsl(3, 66%, 64%)` | Z5 VO2 Max / Anaerobic (brick crimson) |
| **Chart Grid & ACWR Bands** | | | | | |
| `--chart-grid` | `#ECEAE4` | — | `#232E29` | — | Horizontal hairline gridlines (`1px`) |
| `--chart-axis-line` | `#D5D9DF` | — | `#33433C` | — | Baseline / zero reference line |
| `--chart-band-underload` | `rgba(74, 111, 165, 0.08)` | — | `rgba(127, 166, 220, 0.12)` | — | ACWR `< 0.8` Underload wash |
| `--chart-band-sweet` | `rgba(31, 122, 90, 0.09)` | — | `rgba(72, 186, 141, 0.12)` | — | ACWR `0.8 – 1.3` Sweet Spot wash |
| `--chart-band-caution` | `rgba(201, 122, 22, 0.10)` | — | `rgba(227, 161, 67, 0.14)` | — | ACWR `1.3 – 1.5` Caution wash |
| `--chart-band-danger` | `rgba(194, 65, 59, 0.10)` | — | `rgba(224, 108, 101, 0.14)` | — | ACWR `> 1.5` Danger wash |
| **Topographic Contour Motif** | | | | | |
| `--contour-stroke` | `#1F5E4B` | — | `#4DB391` | — | Hairline survey line ink |
| `--contour-opacity-backdrop` | `0.09` | — | `0.13` | — | Login / header motif (`<= 0.12` light / `<= 0.16` dark) |
| `--contour-opacity-empty` | `0.12` | — | `0.16` | — | Empty state illustration lines |

> **Caution Text Rule:** Never render `#C97A16` (`--signal-caution`) as small body/badge text on light surfaces (it is `3.34:1`, compliant for UI graphics/dots/bars per WCAG 1.4.11, **not** body text). Always pair `--signal-caution-soft` with `--signal-caution-text` (`#8E5207`, `5.65:1` AA).

### 1.4 Verified WCAG 2.1 AA Contrast Ratios

All ratios computed via relative luminance formula `(L1 + 0.05) / (L2 + 0.05)`.

| Pairing | Light Mode Ratio | Light Grade | Dark Mode Ratio | Dark Grade |
|---|---|---|---|---|
| `--text-primary` / `--bg-canvas` | `15.66:1` | AAA | `16.21:1` | AAA |
| `--text-primary` / `--bg-surface` | `16.49:1` | AAA | `14.94:1` | AAA |
| `--text-primary` / `--bg-subtle` | `14.61:1` | AAA | — (elevated `12.75:1`) | AAA |
| `--text-secondary` / `--bg-canvas` | `7.15:1` | AAA | `9.75:1` | AAA |
| `--text-secondary` / `--bg-surface` | `7.52:1` | AAA | `8.99:1` | AAA |
| `--text-secondary` / `--bg-subtle` | `6.67:1` | AA | — (elevated `7.67:1`) | AAA |
| `--text-secondary` / `--bg-muted` | `6.25:1` | AA | — | — |
| `--text-muted` / `--bg-canvas` | `5.18:1` | AA | `6.44:1` | AA |
| `--text-muted` / `--bg-surface` | `5.45:1` | AA | `5.94:1` | AA |
| `--text-muted` / `--bg-subtle` | `4.83:1` | AA | `5.44:1` | AA |
| `--text-muted` / `--bg-muted` | `4.53:1` | AA | `4.75:1` | AA |
| `--text-muted` / `--bg-elevated` | `5.45:1` | AA | `5.07:1` | AA |
| `--brand-primary` / `--bg-surface` | `7.61:1` | AAA | `6.67:1` | AA |
| `--brand-primary` / `--bg-canvas` | `7.22:1` | AAA | `7.24:1` | AAA |
| `--brand-primary` / `--bg-subtle` | `6.74:1` | AA | — | — |
| `--brand-text` / `--brand-soft` | `7.97:1` | AAA | `7.53:1` | AAA |
| `--text-on-brand` / `--brand-primary` | `7.61:1` | AAA | `7.24:1` | AAA |
| `--text-on-brand` / `--brand-hover` | `10.38:1` | AAA | `8.87:1` | AAA |
| `--text-on-brand` / `--brand-active` | `12.90:1` | AAA | — | — |
| `--signal-ready` / `--bg-surface` | `5.26:1` | AA | `7.09:1` | AAA |
| `--signal-ready-text` / `--signal-ready-soft` | `6.82:1` | AA | `7.80:1` | AAA |
| `--text-on-signal` / `--signal-ready` | `5.26:1` | AA | `7.69:1` | AAA |
| `--signal-caution` / `--bg-surface` (UI / chart) | `3.34:1` | UI 3:1 | `7.71:1` | AAA |
| `--signal-caution-text` / `--bg-surface` | `6.25:1` | AA | `10.06:1` | AAA |
| `--signal-caution-text` / `--signal-caution-soft` | `5.65:1` | AA | `8.63:1` | AAA |
| `--text-on-caution` / `--signal-caution` | `4.93:1` | AA | `8.37:1` | AAA |
| `--signal-rest` / `--bg-surface` | `5.11:1` | AA | `5.31:1` | AA |
| `--signal-rest-text` / `--signal-rest-soft` | `6.45:1` | AA | `7.13:1` | AAA |
| `--text-on-signal` / `--signal-rest` | `5.11:1` | AA | `5.76:1` | AA |
| `--signal-info` / `--bg-surface` | `6.53:1` | AA | `6.69:1` | AA |
| `--signal-info-text` / `--signal-info-soft` | `8.12:1` | AAA | `7.87:1` | AAA |
| `--border-control` / `--bg-surface` (UI 3:1) | `3.08:1` | UI 3:1 | `3.63:1` | UI 3:1 |
| `--focus-ring` / `--bg-canvas` | `7.22:1` | AAA | `8.87:1` | AAA |
| `--series-run` / `--bg-surface` | `7.61:1` | AAA | `6.67:1` | AA |
| `--series-bike` / `--bg-surface` | `6.53:1` | AA | `6.69:1` | AA |
| `--series-swim` / `--bg-surface` | `4.99:1` | AA | `7.92:1` | AAA |
| `--series-strength` / `--bg-surface` | `6.73:1` | AA | `6.77:1` | AA |
| `--series-other` / `--bg-surface` | `5.28:1` | AA | — | — |
| `--series-tsb` / `--bg-surface` | `5.11:1` | AA | `6.85:1` | AA |
| `--series-hrv` / `--bg-surface` | `5.64:1` | AA | `7.93:1` | AAA |
| `--zone-1` / `--bg-surface` (UI / chart) | `3.71:1` | UI 3:1 | `5.06:1` | AA |
| `--zone-2` / `--bg-surface` | `4.96:1` | AA | `7.09:1` | AAA |
| `--zone-3` / `--bg-surface` (UI / chart) | `3.34:1` | UI 3:1 | `7.71:1` | AAA |
| `--zone-4` / `--bg-surface` (UI / chart) | `4.13:1` | UI 3:1 | `6.28:1` | AA |
| `--zone-5` / `--bg-surface` | `5.82:1` | AA | `5.31:1` | AA |

---

## 2. Typography Scale

### 2.1 Google Fonts Loading Contract

In `apps/frontend/index.html` `<head>` (preferred for fastest LCP) AND fallback `@import` in `tokens.css`:

```html
<link rel="preconnect" href="https://fonts.googleapis.com" />
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin />
<link
  rel="stylesheet"
  href="https://fonts.googleapis.com/css2?family=Instrument+Sans:wght@400;500;600;700&family=Plus+Jakarta+Sans:wght@400;500;600;700&family=JetBrains+Mono:wght@400;500;600;700&display=swap"
/>
```

CSS `@import` URL (verbatim):

```css
@import url('https://fonts.googleapis.com/css2?family=Instrument+Sans:wght@400;500;600;700&family=Plus+Jakarta+Sans:wght@400;500;600;700&family=JetBrains+Mono:wght@400;500;600;700&display=swap');
```

Font family tokens:

```css
--font-display: 'Instrument Sans', system-ui, -apple-system, sans-serif;
--font-body:    'Plus Jakarta Sans', system-ui, -apple-system, sans-serif;
--font-mono:    'JetBrains Mono', ui-monospace, SFMono-Regular, Menlo, monospace;
```

### 2.2 Complete Type Scale

| Token Role | CSS Var (`font-size`) | Resolved Size | Family | Weight | Line Height | Letter Spacing | `font-variant-numeric` | Primary Usage |
|---|---|---|---|---|---|---|---|---|
| **Display** | `--text-display` | `clamp(1.75rem, 1.5rem + 1vw, 2.25rem)` (28–36px) | `--font-display` | `700` | `1.12` | `-0.025em` | `normal` | Login hero headline, Coach welcome |
| **H1** | `--text-h1` | `1.5rem` (24px) desktop / `1.375rem` (22px) mobile | `--font-display` | `700` | `1.20` | `-0.02em` | `normal` | Route page title (exactly one `<h1>` per view) |
| **H2** | `--text-h2` | `1.1875rem` (19px) | `--font-display` | `600` | `1.28` | `-0.015em` | `normal` | Section headers, modal titles, drawer title |
| **H3** | `--text-h3` | `1rem` (16px) | `--font-display` | `600` | `1.35` | `-0.01em` | `normal` | Card titles, plan names, proposal titles |
| **H4** | `--text-h4` | `0.875rem` (14px) | `--font-display` | `600` | `1.40` | `-0.005em` | `normal` | Sub-panel headers, diff column headings |
| **Body** | `--text-body` | `0.9375rem` (15px) | `--font-body` | `400` | `1.55` | `0em` | `normal` | Situational briefs, Coach prose, form inputs |
| **Body-SM** | `--text-body-sm` | `0.8125rem` (13px) | `--font-body` | `400` / `500` | `1.50` | `0em` | `normal` | Secondary copy, nav links, helper text, buttons sm |
| **Caption** | `--text-caption` | `0.75rem` (12px) | `--font-body` | `500` | `1.40` | `0.01em` | `normal` | Timestamps, axis annotations, footnotes |
| **Label-Caps** | `--text-label-caps` | `0.6875rem` (11px) | `--font-body` | `600` | `1.30` | `0.08em` | `normal` | Uppercase card eyebrows, table headers (`text-transform: uppercase`) |
| **Mono-Hero** | `--text-mono-hero` | `2rem` (32px) | `--font-mono` | `600` | `1.10` | `-0.03em` | `tabular-nums lining-nums` | Readiness score, primary hero KPI |
| **Mono-Metric** | `--text-mono-metric` | `1.375rem` (22px) | `--font-mono` | `600` | `1.20` | `-0.02em` | `tabular-nums lining-nums` | Metric card values (HRV, RHR, CTL, ACWR, FTP, CSS) |
| **Mono-Table** | `--text-mono-table` | `0.8125rem` (13px) | `--font-mono` | `500` | `1.40` | `-0.01em` | `tabular-nums lining-nums` | Table numeric columns, dates in tables, splits, deltas |
| **Code** | `--text-code` | `0.8125rem` (13px) | `--font-mono` | `400` | `1.55` | `0em` | `tabular-nums` | Masked key previews, trace IDs, FIT diagnostics |

### 2.3 Strict Tabular Telemetry Rule

Apply `.font-telemetry` (`font-family: var(--font-mono); font-variant-numeric: tabular-nums lining-nums;`) to **every**:
- HRV (`ms`), Resting HR (`bpm`), SpO2 (`%`), Body Battery (`0–100`), Stress (`0–100`), VO2 Max, Weight (`kg`/`lb`)
- Pace (`mm:ss /km`), Speed (`km/h`), CSS (`mm:ss /100m`), Power (`W`, `W/kg`), Cadence (`spm`/`rpm`)
- CTL, ATL, TSB, ACWR (`1.42`), TSS/Load, Recovery Score (`0–100`), Sleep Duration (`6h 48m`)
- Countdown days (`42d`), Plan completion (`68%`), Benchmark predictions (`1:44:12`), ISO/short dates & durations in tables and sparkline axes.

Max prose measure: `--measure-prose: 66ch;` (applied to Situational Brief paragraphs and Coach messages).

---

## 3. Spacing System, Layout Grid, Breakpoints & Z-Index

### 3.1 4px Base Spacing Scale

```css
--space-0:    0px;
--space-0-5:  0.125rem;  /*  2px */
--space-1:    0.25rem;   /*  4px */
--space-1-5:  0.375rem;  /*  6px */
--space-2:    0.5rem;    /*  8px */
--space-2-5:  0.625rem;  /* 10px */
--space-3:    0.75rem;   /* 12px */
--space-3-5:  0.875rem;  /* 14px */
--space-4:    1rem;      /* 16px */
--space-5:    1.25rem;   /* 20px */
--space-6:    1.5rem;    /* 24px */
--space-7:    1.75rem;   /* 28px */
--space-8:    2rem;      /* 32px */
--space-10:   2.5rem;    /* 40px */
--space-11:   2.75rem;   /* 44px — minimum mobile touch target */
--space-12:   3rem;      /* 48px */
--space-14:   3.5rem;    /* 56px */
--space-16:   4rem;      /* 64px */
--space-20:   5rem;      /* 80px */
--space-24:   6rem;      /* 96px */
```

Rhythm rules:
- Inside cards: `--space-5` (20px) mobile / `--space-6` (24px) desktop. Compact KPI cards: `--space-4` (16px).
- Between grid cards: `--space-4` (16px) mobile / `--space-5` (20px) desktop.
- Between major page sections: `--space-6` (24px) mobile / `--space-8` (32px) desktop.
- Minimum gap between adjacent touch targets: `--space-2` (8px).

### 3.2 App Shell Geometry Tokens

```css
--sidebar-width:           240px;
--sidebar-collapsed-width:  68px;
--coach-drawer-width:      380px;
--topbar-height:            60px;
--bottom-nav-height:        64px;
--content-max-width:      1280px;
--page-pad-x-mobile:       var(--space-4);   /* 16px */
--page-pad-x-tablet:       var(--space-6);   /* 24px */
--page-pad-x-desktop:      var(--space-8);   /* 32px */
--safe-top:                env(safe-area-inset-top, 0px);
--safe-right:              env(safe-area-inset-right, 0px);
--safe-bottom:             env(safe-area-inset-bottom, 0px);
--safe-left:               env(safe-area-inset-left, 0px);
```

### 3.3 Mobile-First Breakpoints & Layout Adaptation Matrix

Use `min-width` queries only (reference values — CSS media queries cannot read custom properties directly):

| Breakpoint | Min Width | Navigation Shell | Main Content Grid | Docked AI Coach Drawer |
|---|---|---|---|---|
| **Base (Mobile)** | `0px` (design & QA at `390px`) | Fixed Topbar (`60px`) + Bottom Tab Bar (`64px + safe-bottom`: Today, Readiness, Plans, Activities, Coach) + "More" hamburger slide-over drawer (`min(300px, 85vw)`) for Proposals & Settings | 1 column, `padding-bottom: calc(64px + var(--safe-bottom) + 24px)`, `min-height: 100svh` | Full-screen slide-over sheet (`100vw`, `100dvh`) |
| **`sm`** | `640px` | Same as mobile, wider sheets | 2 columns for compact KPI cards | Full-screen slide-over sheet |
| **`md`** | `768px` | Collapsed icon rail sidebar (`68px`, tooltip + `aria-label` on each icon; Bottom Tab Bar hidden) | 2 columns across dashboard/plan grids | Slide-over right sheet (`380px`, modal backdrop) |
| **`lg`** | `1024px` | Full fixed/sticky sidebar (`240px`) + Topbar (`60px`) | 12-column fluid grid (`gap: 20px`) | Docked push/overlay right panel (`380px`, resizable off? No — fixed `380px`) |
| **`xl`** | `1280px` | Full sidebar (`240px`) + Topbar (`60px`) | 12-column grid capped at `max-width: 1280px`, centered in workspace area | Docked right panel (`380px`); main content compresses smoothly without horizontal scroll |
| **`2xl`** | `1536px` | Full sidebar (`240px`) + Topbar (`60px`) | Still capped at `1280px` centered inside `--bg-canvas` | Docked right panel (`380px`) |

### 3.4 Z-Index Scale

```css
--z-below:    -1;
--z-base:      0;
--z-raised:   10;   /* Cards, sticky table columns */
--z-dropdown: 100;  /* Select menus, row actions, date popovers */
--z-sticky:   200;  /* Topbar, sticky sub-nav */
--z-fixed:    300;  /* Desktop sidebar, mobile bottom tab bar */
--z-drawer:   350;  /* Docked AI Coach drawer & mobile nav drawer */
--z-overlay:  400;  /* Backdrop scrim */
--z-modal:    500;  /* BaseModal dialog & mobile bottom sheet */
--z-toast:    600;  /* ToastContainer notifications */
--z-tooltip:  700;  /* Tooltips & chart crosshairs above modals */
```

---

## 4. Radii, Elevation / Shadows & Motion Keyframes

### 4.1 Crisp Alpine Border Radii

```css
--radius-none:  0px;
--radius-xs:    4px;     /* Sparkline bars, inline kbd/code chips, chart bar caps */
--radius-sm:    6px;     /* Inputs, small buttons, inner diff chips, skeletons */
--radius-md:    10px;    /* Primary buttons, cards compact, nav active pills, tooltips */
--radius-lg:    14px;    /* Primary cards, ProposalDiffCard, BaseModal desktop */
--radius-xl:    18px;    /* Mobile bottom sheets (top corners), Login card */
--radius-pill:  9999px;  /* Status badges, toggles, icon circles, avatar */
```

### 4.2 Restrained Hairline Elevation System

Cards rest on `1px solid var(--border-hairline)` — shadows are soft, low-alpha, and neutral-warm in light mode (darker depth cues in dark mode, zero colored glow):

```css
/* Light Mode */
--shadow-none:    none;
--shadow-xs:      0 1px 2px rgba(24, 32, 38, 0.04);
--shadow-sm:      0 1px 2px rgba(24, 32, 38, 0.04), 0 2px 6px rgba(24, 32, 38, 0.03);
--shadow-md:      0 4px 12px rgba(24, 32, 38, 0.06), 0 1px 3px rgba(24, 32, 38, 0.04);
--shadow-lg:      0 12px 32px rgba(24, 32, 38, 0.10), 0 2px 6px rgba(24, 32, 38, 0.05);
--shadow-drawer:  -8px 0 24px rgba(24, 32, 38, 0.06);

/* Dark Mode Overrides */
--shadow-xs:      0 1px 2px rgba(0, 0, 0, 0.28);
--shadow-sm:      0 1px 3px rgba(0, 0, 0, 0.32), 0 2px 8px rgba(0, 0, 0, 0.20);
--shadow-md:      0 6px 18px rgba(0, 0, 0, 0.38), 0 2px 4px rgba(0, 0, 0, 0.24);
--shadow-lg:      0 16px 40px rgba(0, 0, 0, 0.50), 0 4px 10px rgba(0, 0, 0, 0.30);
--shadow-drawer:  -8px 0 28px rgba(0, 0, 0, 0.42);
```

### 4.3 Motion Tokens & Easing Curves

> **Performance Rule:** Animate **only** `transform` and `opacity`. Never animate `width`, `height`, `top`, `left`, `margin`, or `padding`.

```css
--ease-standard:   cubic-bezier(0.2, 0, 0, 1);
--ease-out-expo:   cubic-bezier(0.16, 1, 0.3, 1);
--ease-in:         cubic-bezier(0.55, 0, 1, 0.45);
--ease-linear:     linear;

--duration-instant:   60ms;
--duration-fast:     140ms;  /* Hover tint, border shift, focus ring */
--duration-normal:   220ms;  /* Toggle slide, fade, tab swap */
--duration-moderate: 320ms;  /* Drawer, modal, proposal reveal */
--duration-slow:     460ms;  /* Page hero staggered entrance */

--transition-colors:
  color var(--duration-fast) var(--ease-standard),
  background-color var(--duration-fast) var(--ease-standard),
  border-color var(--duration-fast) var(--ease-standard);

--transition-interactive:
  color var(--duration-fast) var(--ease-standard),
  background-color var(--duration-fast) var(--ease-standard),
  border-color var(--duration-fast) var(--ease-standard),
  transform var(--duration-normal) var(--ease-out-expo),
  box-shadow var(--duration-normal) var(--ease-out-expo),
  opacity var(--duration-normal) var(--ease-standard);
```

### 4.4 Named CSS `@keyframes` Specification

| Keyframe Name | Transform / Opacity Definition | Duration | Easing | Iteration | Usage |
|---|---|---|---|---|---|
| `contour-drift` | `0% { transform: translate3d(0, 0, 0); }` → `50% { transform: translate3d(-12px, 6px, 0); }` → `100% { transform: translate3d(0, 0, 0); }` | `28s` | `ease-in-out` | `infinite` | Ambient login backdrop topographic contours only (subtle slow survey drift) |
| `panel-slide-in` | `from { opacity: 0; transform: translateX(24px); }` → `to { opacity: 1; transform: translateX(0); }` | `320ms` | `--ease-out-expo` | `1 both` | Docked AI Coach drawer & detail slide-over panel entrance |
| `proposal-pulse-ring` | `0% { opacity: 0.55; transform: scale(1); }` → `70% { opacity: 0; transform: scale(1.75); }` → `100% { opacity: 0; transform: scale(1.75); }` | `2.4s` | `--ease-out-expo` | `infinite` | Subtle status-dot halo on pending high-priority proposal badge (`::after` pseudo-element) |
| `skeleton-shimmer` | `from { transform: translateX(-100%); }` → `to { transform: translateX(100%); }` | `1.4s` | `ease-in-out` | `infinite` | Compositor-only `::after` sheen across `SkeletonLoader` blocks |
| `fade-rise` | `from { opacity: 0; transform: translateY(12px); }` → `to { opacity: 1; transform: translateY(0); }` | `360ms` | `--ease-out-expo` | `1 both` | Route view entrance & staggered card grids (`animation-delay: calc(var(--i) * 45ms)`, capped at 6 items) |
| `stream-caret` | `0%, 49% { opacity: 1; }` → `50%, 100% { opacity: 0; }` | `1s` | `steps(1, end)` | `infinite` | Live SSE streaming cursor inside AI Coach message bubble |
| `toast-in` | `from { opacity: 0; transform: translateY(16px) scale(0.98); }` → `to { opacity: 1; transform: translateY(0) scale(1); }` | `260ms` | `--ease-out-expo` | `1 both` | Toast mount entrance |
| `toast-out` | `from { opacity: 1; transform: translateY(0) scale(1); }` → `to { opacity: 0; transform: translateY(8px) scale(0.98); }` | `180ms` | `--ease-in` | `1 both` | Toast dismiss exit |
| `spin` | `to { transform: rotate(360deg); }` | `700ms` | `--ease-linear` | `infinite` | Functional button/sync loading spinner |

### 4.5 Mandatory `prefers-reduced-motion` Guard

Place verbatim at the bottom of `tokens.css`:

```css
@media (prefers-reduced-motion: reduce) {
  *,
  *::before,
  *::after {
    animation-duration: 0.01ms !important;
    animation-iteration-count: 1 !important;
    transition-duration: 0.01ms !important;
    scroll-behavior: auto !important;
  }

  /* Keep subtle static visibility for functional indicators */
  .contour-layer {
    animation: none !important;
    transform: none !important;
  }
  .proposal-dot::after {
    animation: none !important;
    opacity: 0 !important;
  }
  .stream-caret {
    animation: none !important;
    opacity: 1 !important;
  }
  .spinner {
    animation-duration: 1.6s !important;
    animation-iteration-count: infinite !important;
  }
}
```

---

## 5. Topographic Brand Motif & Empty State SVG Specs

### 5.1 Switchback Logo Mark (`BrandLogo.vue`)

Geometric switchback trail ascending between two subtle contour arcs inside a rounded square frame:

- **Sizes:** `24px` (mobile compact / favicon), `28px` (sidebar header), `32px` (topbar lockup), `40px` (login card header).
- **Badge container:** Rounded square (`rx="7"` on `viewBox="0 0 32 32"`), fill `var(--brand-soft)`, stroke `1px var(--brand-primary)` at `0.18` opacity — **or** bare mark on dark/solid surfaces with `stroke="var(--brand-primary)"` (no fill box).
- **Mark geometry (exact SVG):**

```html
<svg
  width="32"
  height="32"
  viewBox="0 0 32 32"
  fill="none"
  xmlns="http://www.w3.org/2000/svg"
  aria-hidden="true"
>
  <rect x="0.5" y="0.5" width="31" height="31" rx="7.5" fill="var(--brand-soft)" stroke="var(--border-hairline)" />
  <!-- Faint contour arcs -->
  <path d="M5 23C10 21 15 24 27 19" stroke="var(--contour-stroke)" stroke-opacity="0.22" stroke-width="1" />
  <path d="M5 13C12 10 18 14 27 8.5" stroke="var(--contour-stroke)" stroke-opacity="0.22" stroke-width="1" />
  <!-- Primary switchback ascent stroke -->
  <path
    d="M8.5 24L18.5 18.5C20.2 17.6 20.2 15.2 18.5 14.3L13.5 11.7C11.8 10.8 11.8 8.4 13.5 7.5L22 7.5"
    stroke="var(--brand-primary)"
    stroke-width="2.2"
    stroke-linecap="round"
    stroke-linejoin="round"
  />
  <!-- Summit survey node -->
  <circle cx="22.5" cy="7.5" r="2" fill="var(--brand-primary)" />
</svg>
```

- **Wordmark lockup:** Logo mark + `gap: var(--space-2-5)` (10px) + `"Switchback"` in `Instrument Sans`, `font-weight: 700`, `font-size: 16px`, `letter-spacing: -0.02em`, `color: var(--text-primary)`. Tagline `"Rise through every turn."` appears only on `LoginView` (`var(--text-secondary)`, `14px`).

### 5.2 Login Backdrop Topographic Contour Field

- Full-bleed decorative `<svg>` (`aria-hidden="true"`, `pointer-events: none`, `position: fixed; inset: 0; overflow: hidden;`).
- `viewBox="0 0 1440 900"`, `preserveAspectRatio="xMidYMid slice"`.
- **7–9 concentric organic bezier elevation rings** anchored off top-left and bottom-right corners (leaving the centered login card zone quiet and airy):
  - `fill="none"`, `stroke="var(--contour-stroke)"`, `stroke-width="1"`, `stroke-opacity` stepping across `0.05`, `0.07`, `0.09`, `0.11` (strictly `<= 0.12` in light mode; `0.08`, `0.10`, `0.12`, `0.15` in dark mode, strictly `<= 0.16`).
  - Optional 1px elevation tick hash on 2 outer lines (`stroke-dasharray="2 12"`).
  - Animated with `contour-drift` (`28s ease-in-out infinite`), disabled under `prefers-reduced-motion: reduce`.

### 5.3 Empty State Topographic Illustration (`EmptyState.vue`)

Used across empty plans, no pending proposals, no activities matched, no search results, and zero readiness data:

- Compact centered SVG (`width: 120px; height: 80px;`, `viewBox="0 0 120 80"`, `aria-hidden="true"`).
- **4 concentric rounded topo loops** (`stroke="var(--contour-stroke)"`, `stroke-width="1.25"`, `stroke-opacity="var(--contour-opacity-empty)"` — `0.12` light / `0.16` dark) + subtle dashed trail curve (`stroke-dasharray="3 4"`, `stroke-opacity="0.35"`, `stroke="var(--brand-primary)"`) + 1 hollow summit marker (`r="3"`, `fill="var(--bg-surface)"`, `stroke="var(--brand-primary)"`, `stroke-width="1.5"`).
- Followed by: `H3` title (`--text-primary`), 1–2 line explanation (`--text-secondary`, max-width `38ch`, centered), and optional single primary/secondary CTA (`--space-5` margin-top).

---

## 6. Base Component Visual Specs (`apps/frontend/src/components/ui/`)

All interactive components guarantee:
- Visible `:focus-visible` ring (`outline: 2px solid var(--focus-ring); outline-offset: 2px;`).
- Touch target minimum `44×44px` on `@media (pointer: coarse)` (expand visually smaller `sm` buttons/icons using padding or `::after { content: ''; position: absolute; inset: -6px; }`).
- Zero inline hardcoded colors.

### 6.1 `BaseButton`

| Variant | Default Bg / Text / Border | Hover | Active | Disabled |
|---|---|---|---|---|
| `primary` | `var(--brand-primary)` / `var(--text-on-brand)` / transparent | `var(--brand-hover)`, `translateY(-1px)`, `var(--shadow-sm)` | `var(--brand-active)`, `translateY(0)` | `opacity: 0.48`, `pointer-events: none` |
| `secondary` | `var(--bg-surface)` / `var(--text-primary)` / `1px var(--border-strong)` | `var(--bg-hover)`, border `var(--border-control)` | `var(--bg-active)` | `opacity: 0.48` |
| `ghost` | transparent / `var(--text-secondary)` / transparent | `var(--bg-hover)`, text `var(--text-primary)` | `var(--bg-active)` | `opacity: 0.45` |
| `danger` | `var(--signal-rest)` / `var(--text-on-signal)` / transparent | `var(--signal-rest-hover)` | `var(--signal-rest-hover)`, `scale(0.99)` | `opacity: 0.48` |
| `signal` | Prop `tone: 'ready' \| 'caution' \| 'rest'`: solid ready/rest use `var(--text-on-signal)`; caution uses `var(--signal-caution)` + `var(--text-on-caution)` (`4.93:1` AA) | Corresponding `--signal-*-hover` | `scale(0.99)` | `opacity: 0.48` |

- **Sizes:** `sm` (`height: 32px` desktop / `min-height: 44px` coarse, `padding: 0 12px`, `13px`, `--radius-sm`), `md` (`height: 40px` desktop / `44px` coarse, `padding: 0 16px`, `14px`, `--radius-md`), `lg` (`height: 46px`, `padding: 0 22px`, `15px`, `--radius-md`).
- **Weight & icon:** `font-weight: 600`, `gap: 8px`, leading/trailing icon `16px`.
- **Loading state:** Sets `aria-busy="true"` and `disabled`; renders `14px` `.spinner` (`border: 2px solid currentColor; border-top-color: transparent;`) replacing leading icon while preserving button width.

### 6.2 `BaseInput`

- **Container:** Label (`13px`, weight `600`, `var(--text-primary)`, `for` linked) + optional required asterisk (`var(--signal-rest-text)`).
- **Control:** `height: 40px` (`44px` on touch), `padding: 0 12px` (`12px` vertical for `<textarea>`), `background: var(--bg-surface)`, `border: 1px solid var(--border-control)`, `border-radius: var(--radius-sm)`, `color: var(--text-primary)`, `font-size: 14px` (`16px` max? Use `15px`/`16px` on `<640px` mobile to prevent iOS auto-zoom!). Placeholder `var(--text-muted)`.
- **Mono mode (`mono` prop):** Uses `--font-mono` + `tabular-nums` for pace, watts, HRV, or key input.
- **States:** Hover border `var(--text-secondary)`; Focus border `var(--border-focus)` + `box-shadow: 0 0 0 3px var(--focus-ring-soft)`; Error border `var(--signal-rest)` + inline message (`12px`, `var(--signal-rest-text)`, linked via `aria-describedby` + `aria-invalid="true"`); Disabled `bg: var(--bg-muted)`, `border-color: var(--border-hairline)`, `color: var(--text-muted)`, `cursor: not-allowed`.
- **Prefix / Suffix slots:** Leading search/unit icon (`16px`, `var(--text-muted)`) or trailing reveal toggle button (for BYOK password fields).

### 6.3 `BaseSelect`

- Styled native `<select>` for full keyboard/screen-reader/mobile picker fidelity (`appearance: none`).
- Identical geometry, border, focus halo, error, and disabled tokens as `BaseInput`, with `padding-right: 36px` and custom SVG chevron (`16px`, `var(--text-secondary)`, `right: 10px`, `pointer-events: none`).

### 6.4 `BaseToggle`

- Accessible `<button type="button" role="switch" :aria-checked="modelValue" :aria-labelledby="...">`.
- **Visual track:** `44px × 24px`, `--radius-pill`, off bg `var(--bg-muted)` + `1px solid var(--border-control)`; on bg `var(--brand-primary)` + transparent border.
- **Thumb:** `18px × 18px` circle, `var(--bg-surface)` (`#FFFFFF` light / `#0F1412` dark when on for crisp visibility), `box-shadow: var(--shadow-xs)`, `transform: translateX(2px)` (off) → `translateX(22px)` (on) over `var(--duration-normal) var(--ease-out-expo)`.
- **Tap envelope:** Minimum `44×44px` via vertical padding; focus-visible ring wraps track cleanly (`outline-offset: 2px`).
- **Row pairing:** Optional inline label + helper caption on left, switch aligned right (`justify-content: space-between`, `gap: 16px`).

### 6.5 `BaseCard`

- **Base:** `background: var(--bg-surface)`, `border: 1px solid var(--border-hairline)`, `border-radius: var(--radius-lg)`, `box-shadow: var(--shadow-xs)`.
- **Variants:**
  - `default` — white sheet + hairline border.
  - `subtle` — `background: var(--bg-subtle)`, `box-shadow: none`.
  - `interactive` — hover `border-color: var(--border-strong)`, `box-shadow: var(--shadow-sm)`, `transform: translateY(-1px)` (when rendered as `<button>` or `<RouterLink>`).
  - `accent` — optional `3px` **left** stripe (`border-left: 3px solid var(--brand-primary | --signal-ready | --signal-caution | --signal-rest)`) for situational briefs, risk alerts, and Primary plan callouts. Never full neon borders.
- **Padding:** `none` (0, for flush tables/charts), `sm` (`16px`), `md` (`20px` mobile / `24px` desktop).
- **Slots:** `#header` (flex row between title/eyebrow and action, optional bottom hairline), default body, `#footer` (optional top hairline + `bg-subtle` subtle strip or clean row).

### 6.6 `BaseBadge`

- Always conveys meaning with **text + optional icon/dot — never color alone**.
- `height: 22px`, `padding: 0 8px`, `border-radius: var(--radius-pill)`, `font-size: 11px`, `font-weight: 600`, `letter-spacing: 0.02em`, `gap: 5px`, `white-space: nowrap`.
- Dot indicator: `6px × 6px` circle inside leading edge.

| Tone | Background | Text | Border | Dot / Icon |
|---|---|---|---|---|
| `neutral` | `var(--bg-muted)` | `var(--text-secondary)` | `1px var(--border-hairline)` | `var(--text-muted)` |
| `brand` | `var(--brand-soft)` | `var(--brand-text)` | `1px transparent` | `var(--brand-primary)` |
| `ready` | `var(--signal-ready-soft)` | `var(--signal-ready-text)` | `1px transparent` | `var(--signal-ready)` |
| `caution` | `var(--signal-caution-soft)` | `var(--signal-caution-text)` | `1px transparent` | `var(--signal-caution)` |
| `rest` | `var(--signal-rest-soft)` | `var(--signal-rest-text)` | `1px transparent` | `var(--signal-rest)` |
| `info` | `var(--signal-info-soft)` | `var(--signal-info-text)` | `1px transparent` | `var(--signal-info)` |
| `primary-plan` | `var(--brand-soft)` | `var(--brand-text)` | `1px var(--brand-primary)` at 25% alpha | solid star/triangle dot |
| `supporting-plan` | `var(--bg-subtle)` | `var(--text-secondary)` | `1px var(--border-strong)` | hollow circle dot |

### 6.7 `BaseModal`

- **Desktop (`>= 640px`):** Centered dialog, `width: min(var(--modal-width, 520px), calc(100vw - 32px))` (`sm: 420px`, `md: 540px`, `lg: 720px`), `max-height: min(85dvh, 780px)`, `border-radius: var(--radius-lg)`, `background: var(--bg-elevated)`, `border: 1px solid var(--border-hairline)`, `box-shadow: var(--shadow-lg)`, `fade-rise` entrance.
- **Mobile (`< 640px`):** Docked bottom sheet (`inset-x: 0; bottom: 0; border-radius: 18px 18px 0 0; max-height: 90svh; padding-bottom: var(--safe-bottom);`) with top `36px × 4px` drag handle pill (`var(--border-strong)`).
- **Scrim:** `background: var(--bg-backdrop)`, `z-index: var(--z-overlay)`; dialog `z-index: var(--z-modal)`.
- **Structure:** Sticky header (`H2` title + `40×40px` close `×` icon button), scrollable body (`overscroll-behavior: contain`), sticky footer (`justify-content: flex-end`, `gap: 8px`, top hairline).
- **A11y:** `role="dialog"`, `aria-modal="true"`, `aria-labelledby`, focus trap, `Escape` closes, returns focus to trigger element on close, locks body scroll while open.

### 6.8 `MetricValue`

Displays a single telemetry figure cleanly with zero layout jitter:
- **Layout:** Vertical stack: Eyebrow label (`--text-label-caps`, `var(--text-muted)`) → Value row (`baseline` aligned: formatted number in `--text-mono-hero` or `--text-mono-metric` + unit suffix in `--text-caption`, `var(--text-muted)`) → Optional footer line (delta chip with arrow `↑`/`↓`/`→` + baseline note e.g. `"vs 30d avg 58 ms"`).
- **Optional sparkline slot:** Compact right-aligned `SparklineSvg` (`72px × 28px`) or bottom strip.
- **Status coloring:** Never tint large neutral numbers wildly; show semantic color via a `6px` status dot or delta pill (`ready`/`caution`/`rest`) alongside the directional glyph.

### 6.9 `SparklineSvg`

Zero-dependency inline SVG trend sparkline:
- **Default dimensions:** `width: 100%` (max `140px` inline or fluid inside card), `height: 36px` (`28px` compact table row), `preserveAspectRatio="none"` or computed square coordinates so stroke stays crisp (`vector-effect="non-scaling-stroke"`).
- **Elements:** Optional baseline reference (`stroke="var(--border-strong)"`, `stroke-dasharray="2 3"`, `stroke-width="1"`), soft fill wash underneath (`fill="var(--series-*)"` at `0.10` opacity — flat translucent, no loud neon gradient), crisp polyline (`stroke-width="1.75"`, `stroke-linecap="round"`, `stroke-linejoin="round"`), latest value dot (`r="2.5"`, fill matching line + `1.5px` `var(--bg-surface)` ring).
- **A11y:** `role="img"` with descriptive `aria-label` (e.g., `"7-day HRV trend from 52 to 64 milliseconds, rising"`) or `aria-hidden="true"` when adjacent text already states the exact trend.

### 6.10 `ProposalDiffCard`

The signature Switchback interaction — makes adaptive training effortless and transparent:

- **Surface:** `BaseCard` with `3px` left accent border keyed to severity (`--signal-caution` for downgrade/shift, `--signal-rest` for swap-to-rest/overreaching, `--brand-primary` for positive progression).
- **Header row:** Eyebrow (`Label-Caps`, e.g., `PROPOSED ADAPTATION · JEV TRIAGE`), severity `BaseBadge` (e.g., `Caution · Elevated Strain`), pending dot using `proposal-pulse-ring`, timestamp (`Mono-Table`).
- **Situational Brief block:** Concise 1–3 sentence plain-English explanation with concrete numbers in inline mono (`HRV 46 ms (-19% vs 30d), Sleep 4h 48m, ACWR 1.42`).
- **Before / After Diff Grid:** 2-column grid on `>= 640px` (stacked with `↓` arrow on mobile):
  - **Before cell:** `background: var(--bg-subtle)`, `border: 1px solid var(--border-hairline)`, `--radius-md`, strikethrough muted original duration/load (`line-through` only on replaced title, legible secondary ink).
  - **Arrow bridge:** Centered `→` icon (`var(--text-muted)`).
  - **After cell:** `background: var(--signal-ready-soft)` (or `var(--brand-soft)`), `border: 1px solid var(--signal-ready)` at 25% alpha, `--radius-md`, bold replacement workout + delta chip (`-25 TSS`, `Moved Thu`).
- **Secondary ripple strip (when Supporting plan adjusted):** Compact row with `Supporting` badge detailing trimmed accessory volume (e.g., *"Core Strength trimmed 45m → 25m"*).
- **Footer actions:** Left-aligned `Discuss with AI Coach` (`ghost` button, opens Coach drawer pre-seeded with proposal context). Right-aligned `Dismiss` (`secondary`) + `Accept Adaptation` (`primary` or `signal ready`, 1-click optimistic feedback + undo toast).
- **Settled states:** Accepted (`var(--signal-ready-soft)` header strip + checkmark badge `"Applied"` + timestamp) or Dismissed (muted opacity `0.78`, `"Dismissed"` badge, optional `"Reopen"` ghost action).

### 6.11 `ToastContainer`

- **Placement:** Desktop `bottom: 24px; right: 24px;`; Mobile `< 640px`: `top: calc(var(--safe-top) + 12px); left: 16px; right: 16px;` (avoids covering bottom tab bar). `z-index: var(--z-toast)`.
- **Stack:** Vertical flex column (`gap: 8px`), max `3` simultaneous toasts (`width: min(360px, calc(100vw - 32px))`).
- **Item:** `background: var(--bg-elevated)`, `border: 1px solid var(--border-strong)`, `3px` left semantic stripe (`ready`/`caution`/`rest`/`info`), `--radius-md`, `box-shadow: var(--shadow-md)`, `padding: 12px 14px`, leading status icon, title + optional 1-line detail, optional `Undo` action link (`var(--brand-primary)`), `32×32px` dismiss `×` button (`44px` coarse hit area).
- **Motion:** `toast-in` / `toast-out`.
- **A11y:** Container uses `role="region" aria-label="Notifications"`; info/success items `aria-live="polite"`, error items `aria-live="assertive"`. Auto-dismiss: `5000ms` (success/info, pause on hover/focus), persistent until dismissed for `error`.

### 6.12 `SkeletonLoader`

- **Base:** `position: relative; overflow: hidden; background: var(--bg-muted); border-radius: var(--radius-sm);` with `::after` pseudo-element gradient (`transparent → rgba(255,255,255,0.45) → transparent` light / `rgba(255,255,255,0.06)` dark) animated via GPU-only `skeleton-shimmer` (`transform: translateX`).
- **Presets:**
  - `text` (lines array, last line `68%` width, `14px` height, `gap: 8px`)
  - `metric` (eyebrow bar + `32px` value bar + `48px` delta pill)
  - `card` (matches `BaseCard` padding + header + 3 lines)
  - `chart` (rectangular well `height: 240px`, `--radius-md`)
  - `table-row` (multi-column flex bars matching row height `48px`)
- **A11y:** Wrapper carries `aria-busy="true"` and `aria-label="Loading..."` (or visually hidden `"Loading content"`).

---

## 7. Screen-by-Screen Information Architecture (All 8 Views)

> **API Binding Note:** Field names and request/response shapes bind strictly to `.agentwork/api_contracts.md`. All views share a keyboard-accessible **Skip to main content** link (first focusable node, visible on focus) and wrap page content in `<main id="main-content" tabindex="-1">`.

### Global `AppShell` Chrome
- **Sidebar (`240px` desktop / `68px` tablet rail / off-canvas drawer mobile):** Brand lockup top; primary nav links (`Today`, `Readiness`, `Plans`, `Proposals` with count pill, `Activities`, `AI Coach`); divider; `Settings` + theme toggle + user identity/sign-out footer. Active item: `background: var(--brand-soft)`, `color: var(--brand-text)`, `font-weight: 600`, `2px` left alpine pine pill bar, `aria-current="page"`.
- **Topbar (`60px`):** Mobile menu trigger (`< 768px`), route breadcrumb/page context title, right actions cluster: last-sync timestamp (`Mono-Table`, hidden `< 640px`), **"Sync Now"** button (`secondary sm`, spinner while active), **Theme toggle** (`ghost` icon button, sun/moon), **AI Coach drawer toggle** (`secondary sm`, sparkles-free clean speech/compass icon, `aria-expanded`, shortcut badge `⌘K` / `Ctrl+K`).

---

### 7.1 `LoginView` (`/login`)

- **Layout:** Full-viewport (`min-height: 100svh`), warm `--bg-canvas` with animated hairline topographic contour backdrop (`opacity <= 0.11` light / `<= 0.15` dark). Centered editorial card (`max-width: 420px`, `padding: 36px 32px`, `--radius-xl`, `var(--bg-surface)`, `1px var(--border-hairline)`, `var(--shadow-md)`).
- **Content hierarchy:**
  1. Switchback Logo Lockup (`40px` mark) + tagline *"Rise through every turn."*
  2. `H1`: *"Adaptive endurance training, calibrated to your recovery."* (compact `22px` `Instrument Sans`).
  3. 2-line description explaining invite-only Google Sign-In + allowlist privacy.
  4. Primary action: **Continue with Google** button (`lg`, full-width, crisp white/dark bordered official style or `--brand-primary` action matching brand restraint) + inline `"Dev Sign-In"` button **only** rendered when backend config exposes local dev auth bypass (`APP_ENV=local`).
  5. Compact footer note: *"Personal invite-only access · Garmin Connect Personal API · AGPL-3.0"*.
- **States:**
  - *Loading:* Button spinner + `"Signing in…"`, inputs inert.
  - *Error (not allowlisted / network / canceled):* Inline `signal-rest-soft` callout explaining clearly *"This email isn't on the invite allowlist. Contact the Switchback owner to request access."* (or exact error + retry action).
  - *Empty:* N/A (entry screen).
- **Keyboard & ARIA:** One `<h1>`, error alert uses `role="alert"`, button auto-focusable in single logical tab order.

### 7.2 `DashboardView` (`/`) — "Today"

- **Purpose:** Daily executive brief — answer *"Should I push, modify, or recover today?"* in under 5 seconds.
- **Desktop Grid (`12-col`, `gap: 20px`):**
  1. **Header bar:** Greeting + formatted date (`Mono-Table`) + `"Sync Now"` status pill.
  2. **Hero Recovery Row (`12-col`, asymmetric `5 / 7` split):**
     - *Left (`5-col`):* Readiness & Today's Prescription card (`BaseCard accent`) — Hero Readiness Score (`Mono-Hero`, `0–100`), status `BaseBadge` (`Ready` / `Caution` / `Rest`), concise 1-sentence recommendation, and Today's unified session summary (sport icon + duration + target zone + `"Log Life Event"` ghost CTA).
     - *Right (`7-col`):* Active `ProposalDiffCard` (when pending proposals exist) **OR** serene "All Clear — Plan on Track" editorial card showing key adherence progress + tomorrow's preview.
  3. **Core Telemetry Strip (`4 × 3-col`, `2×2` tablet, `1-col`/`2-col` mobile):** `MetricValue` + `SparklineSvg` cards for **HRV (7d vs 30d)**, **Resting HR**, **Sleep Debt**, **ACWR** (with band badge).
  4. **Load & Trends Row (`7 / 5` split):**
     - *Left (`7-col`):* Compact **PMC Chart** (CTL / ATL / TSB, `42d / 90d` toggle, height `240px`).
     - *Right (`5-col`):* **Active Plans Progress** stack (Primary badge first, progress bar, target date countdown, key benchmark projection e.g. `HM 1:44:12`).
  5. **Recent Activities Strip (`12-col`):** Clean 5-row hairline table (Sport badge, Title, Date, Duration, Distance, Load/TSS, Zone mini-bar) with `"View all activities →"` link.
- **Empty State:** If no synced data yet → topographic `EmptyState` inviting user to connect Garmin Personal API in Settings or trigger first Sync Now.
- **Loading State:** Matches exact grid layout with `SkeletonLoader` (`metric`, `card`, `chart`, `table-row`) — zero CLS jump.
- **Error State:** Inline retryable banner inside failed section without crashing sibling cards (partial degradation).
- **Keyboard & ARIA:** Logical landmark sections (`aria-labelledby`), `ProposalDiffCard` actions reachable with single Tab sequence, chart carries `role="img"` summary label.

### 7.3 `ReadinessView` (`/readiness`)

- **Purpose:** Deep recovery inspection, physiological baselines, and life-event logging (travel, illness, poor sleep, soreness).
- **Layout:**
  1. Page header (`H1` *"Readiness & Recovery"*) + window switcher (`7d | 30d | 90d` segmented control) + primary CTA **`+ Log Life Event`** (opens `BaseModal`).
  2. **Recovery Status Banner:** Score breakdown + active overtraining guardrail checks (HRV suppression, RHR elevation, sleep debt, ACWR status — explicit checkmark/warning/alert icons + text, never color alone).
  3. **KPI Row (`6` compact cards or `3×2` grid):** HRV nightly & 7d avg, RHR, Sleep duration & score, Body Battery morning recharge, Daily Stress avg, SpO2 / VO2 Max.
  4. **Charts (`2-col` desktop, `1-col` mobile):**
     - **HRV & RHR Baseline Band Chart** (30d rolling band + daily scatter + 7d moving avg).
     - **ACWR Risk Zone Chart** (`<0.8`, `0.8–1.3`, `1.3–1.5`, `>1.5` shaded bands).
  5. **Life Events Log Table/List:** Date, Event type badge (`Travel`, `Illness`, `Late Night`, `Soreness`, `Custom`), severity, note, delete/undo action.
- **Empty / Loading / Error:** Empty life events shows compact `EmptyState` explaining how logging events triggers proactive plan checks; loading skeletons mirror 2-chart + 6-KPI grid; form validation errors inline with `aria-describedby`.
- **Keyboard & ARIA:** Segmented range switcher uses `role="radiogroup"` or `aria-pressed` buttons; modal traps focus and returns focus to `+ Log Life Event`.

### 7.4 `PlansView` (`/plans`)

- **Purpose:** Manage simultaneous date-bound and indefinite plans sharing one unified recovery budget.
- **Layout:**
  1. Page header (`H1` *"Training Plans"*) + **`+ New Plan`** primary button (opens wizard modal: Sport, Goal Type `Date-bound | Ongoing`, Target Date/Time, Priority `Primary | Supporting`, Weekly Hours) + `Ask Coach to Build Plan` ghost button.
  2. **Weekly Unified Load Budget Strip:** Horizontal bar showing combined planned vs completed load (`Mono-Table`), stacked segments by plan (`Primary` in `--brand-primary`, `Supporting` in `--series-bike` / `--series-strength`). Flags conflicts visually when total exceeds recovery envelope.
  3. **Active Plans Grid (`2-col` desktop, `1-col` mobile):** Each plan card shows:
     - Priority badge (`Primary` / `Supporting`), sport badge, goal deadline countdown (`42d left` or `Ongoing`), completion bar, current phase eyebrow (`Build Week 3`).
     - Plan Benchmark Predictions mini-grid (Running `5K / 10K / HM / Marathon`, Cycling `FTP / W/kg`, Swimming `CSS`, Health `VO2 Max / Z2 min`).
     - Actions: Pause/Resume, Promote to Primary, View Schedule / Edit, Delete (confirmation modal).
  4. **Unified 7-Day Schedule Strip:** Mon–Sun horizontal grid (`scroll-snap` on mobile, 7 equal columns on `>= 1024px`) showing each day's combined sessions tagged by plan priority, highlighting conflict days or rest days.
- **Empty / Loading / Error:** Zero plans → topographic `EmptyState` with dual CTAs (`Create First Plan` / `Design with AI Coach`). Inline mutation error toast + rollback.
- **Keyboard & ARIA:** Horizontal schedule container keyboard-scrollable (`tabindex="0"`, `aria-label="Weekly unified schedule"`), plan delete requires confirmation modal.

### 7.5 `ProposalsView` (`/proposals`)

- **Purpose:** Dedicated triage inbox & audit trail for adaptive training proposals.
- **Layout:**
  1. Page header (`H1` *"Proposals"*) + status tabs (`Pending (n) | Accepted | Dismissed | All`) with bottom pine indicator bar.
  2. Vertical stack (`max-width: 860px` for comfortable reading measure) of `ProposalDiffCard` items showing full Situational Brief, Jev triage classification badge, before/after diff, Supporting plan ripple trims, and action controls.
  3. **Compact decision summary strip** (optional right rail on `>= 1280px` or top summary on tablet): counts of adaptations accepted last 30 days & active guardrail triggers.
- **Empty / Loading / Error:** Pending tab empty → serene topographic `EmptyState` (*"All clear — your recovery signals support your current plan."*). Accepted/Dismissed empty states explain history populates as adaptations occur. Error shows inline retry card.
- **Keyboard & ARIA:** Tab bar implements `role="tablist"`, `role="tab"`, `aria-selected`, Arrow Left/Right navigation, `role="tabpanel"`. 1-click Accept triggers optimistic state + polite toast announcement with Undo option if supported by API.

### 7.6 `ActivitiesView` (`/activities`) & `ActivityDetailView` (`/activities/:id`)

#### `ActivitiesView`
- **Layout:**
  1. Page header (`H1` *"Activities"*) + search input + sport filter pills (`All | Run | Bike | Swim | Strength | Other`) + date range select.
  2. Desktop (`>= 768px`): Clean hairline data table (`Sport`, `Activity`, `Date`, `Duration`, `Distance`, `Avg HR / Power`, `Load`, `Plan Match`). All numeric columns right-aligned in `Mono-Table`, sortable headers (`aria-sort`). Clicking row navigates to `/activities/:id`.
  3. Mobile (`< 768px`): Stacked list cards displaying Sport dot + title, date/duration/distance row (`Mono-Table`), Load badge & plan match chip — zero horizontal table overflow.
  4. Pagination / Load More footer with explicit item count (`"Showing 1–20 of 84"`).
- **Empty / Loading / Error:** No matches → `EmptyState` + `"Clear filters"` button.

#### `ActivityDetailView`
- **Layout:**
  1. Back breadcrumb (`← Activities`), `H1` activity title, sport badge, formatted timestamp, matched plan session pill (if matched).
  2. **Key Telemetry Grid (`6` compact `MetricValue` cards):** Duration, Distance / Elevation, Avg Pace or Power, Avg / Max HR, Training Load (TSS), Avg Cadence.
  3. **Synchronized Stream Charts (stacked vertical strip, `height: 180px` each, `gap: 16px`):** Heart Rate, Pace / Power, Elevation (contour subtle fill), Cadence — aligned X-axis with hover scrub readout.
  4. **Bottom Split (`7 / 5`):**
     - *Left:* **HR / Power Zone Distribution** (horizontal Z1–Z5 rounded bars + exact `Mono-Table` time & `%`).
     - *Right:* **Laps / Splits Table** (compact scrollable hairline table) + Biomechanical / Coach note card (`"Ask Coach about this session"`).
- **Empty / Loading / Error:** Activity missing stream FIT data → clear inline notice (*"Summary imported. High-resolution stream data isn't available for this activity."*) without broken blank charts. 404 returns crisp recovery state linking back to `/activities`.

### 7.7 `CoachView` (`/coach`) + Docked AI Coach Drawer

- **Two presentations, one shared `CoachThread` component:**
  - **Docked Drawer (`AppShell`):** `380px` wide right panel on `>= 1024px` (pushes main area, hairline left border, `var(--shadow-drawer)`, enters via `panel-slide-in`). Full-screen slide-over sheet (`100vw`, `100dvh`) on `< 1024px`. Opens from Topbar button, `⌘K`/`Ctrl+K`, or `"Discuss with AI Coach"` inside any `ProposalDiffCard`.
  - **Full `CoachView` (`/coach`):** Centered editorial layout with optional left conversation history sidebar (`240px` desktop, collapsible drawer mobile) + spacious central thread (`max-width: 760px`).
- **Message Anatomy:**
  - *User bubble:* Right-aligned, `background: var(--brand-soft)`, `color: var(--text-primary)`, `--radius-lg --radius-lg --radius-xs --radius-lg`, max-width `82%`.
  - *Coach message:* Full-width editorial left-aligned text (`--bg-transparent` or subtle top hairline), small `Switchback` mark icon, clean markdown typography (`--measure-prose: 66ch`), crisp `stream-caret` during SSE token streaming, subtle footer showing tool calls executed (expandable disclosure, e.g., `"Read 14d readiness · Checked Half Marathon plan"`) and token/provider badge (`caption`, muted).
  - *Inline Confirmation Diff Card:* When the Coach proposes a plan edit or creation via tool call, render a compact embedded `ProposalDiffCard` directly inside the message stream with **Apply / Dismiss**.
  - *Smart YouTube Form Cue Links:* Styled as crisp horizontal cards/pills (`1px var(--border-hairline)`, `bg: var(--bg-subtle)`, play-triangle icon, `"Search form cue: Single-leg RDL hip hinge"` + subtle external-link icon, `target="_blank" rel="noopener noreferrer"`).
- **Composer:** Sticky bottom well (`padding: 12px 16px`, top hairline), auto-expanding `<textarea>` (`max-height: 140px`, `Enter` sends, `Shift+Enter` newline), Send button (`primary`) / Stop Streaming button (`secondary`) while streaming, quick-prompt chips above composer when thread is empty (e.g., *"Why is my HRV dipping?"*, *"Build a 12-week Half Marathon plan"*, *"Adjust this week for travel"*).
- **Empty / Loading / Error:** Empty thread shows Switchback crest + 3–4 curated prompt pills. SSE failure shows inline retryable alert with `"Retry last message"` without losing user draft text.
- **Keyboard & ARIA:** Thread log uses `role="log" aria-live="polite" aria-relevant="additions"`; `Escape` closes docked drawer and returns focus to trigger; Focus moves into composer on drawer open.

### 7.8 `SettingsView` (`/settings`)

- **Purpose:** Athlete profile, Garmin & BYOK AI keys (write-only masked), sync schedule, visible metrics/sports curation, and theme.
- **Layout:** Left sticky section nav (`200px` desktop) / horizontal scrollable pill tabs (mobile) + right single-column forms (`max-width: 720px`), divided into 5 crisp `BaseCard` sections:
  1. **Appearance & Preferences:** Theme segmented selector (`Light | Dark | System`), Units (`Metric km/kg | Imperial mi/lb`), IANA Timezone select.
  2. **Integrations & API Keys (BYOK — Write-Only Masked):** Cards for **Garmin Connect Personal API**, **TypeSafe Jev (System One)**, **Gemini Developer API**, and **OpenRouter (LLM Fallback)**. Each displays connection status badge (`Configured` / `Not configured` / `Using server default`), **masked preview only** (`•••• •••• 7a3f` in `--text-code`), and actions: `Replace Key` / `Save Key` (clears input after save, never echoes plaintext), `Test Connection`, `Remove Key`. Includes calm security note: *"Encrypted at rest with AES-256-GCM. Keys are never returned in plain text."*
  3. **Sync Schedule:** Toggle automatic sync, Morning readiness time input (default `04:00`), Evening review time input (default `20:00`), manual `Sync Now` trigger with last run status/timestamp.
  4. **Visible Sports & Metrics Curation:** Clean `BaseToggle` grid controlling which sports (`Running`, `Cycling`, `Swimming`, `Strength`) and health metrics (`Sleep`, `HRV`, `RHR`, `Body Battery`, `Stress`, `SpO2`, `VO2 Max`, `Weight`) appear on the Dashboard & Readiness views.
  5. **Account & Data:** Authenticated email, allowlist status badge, `Sign Out`, and guarded destructive zone (`Export Data` secondary, `Disconnect Garmin` danger outline).
- **Empty / Loading / Error:** Skeleton cards while loading settings; inline save confirmation (`"Saved"` badge + toast); validation errors per field with `aria-describedby`.
- **Keyboard & ARIA:** Every toggle uses `role="switch"`; masked password/token inputs disable browser autofill (`autocomplete="off"`); destructive actions require confirmation `BaseModal`.

---

## 8. Chart.js Styling Specification (`chartTheme.ts`)

Create a reactive theme helper reading computed CSS custom properties (`getComputedStyle(document.documentElement)`) whenever `useTheme().isDark` changes so Chart.js canvases repaint seamlessly across light and dark modes.

### 8.1 Global Chart.js Defaults

| Property | Light Mode | Dark Mode | Notes |
|---|---|---|---|
| Canvas background | Transparent (sits on `--bg-surface`) | Transparent | Inherits card sheet |
| Horizontal gridlines | `--chart-grid` (`#ECEAE4`), `lineWidth: 1` | `--chart-grid` (`#232E29`), `lineWidth: 1` | **No vertical gridlines** on time-series charts (`grid.display: false` on X) |
| Zero / baseline axis line | `--chart-axis-line` (`#D5D9DF`) | `--chart-axis-line` (`#33433C`) | Crisp horizontal divider |
| Y-axis / numeric tick font | `'JetBrains Mono', monospace`, `11px`, weight `500` | Same | Color `--text-muted` |
| X-axis date/category font | `'Plus Jakarta Sans', sans-serif`, `11px`, weight `500` | Same | Color `--text-muted`, `maxTicksLimit: 6` (4 on mobile) |
| Legend | Custom HTML pill row **above** canvas (preferred) or `position: 'top'`, `align: 'end'`, `boxWidth: 10`, `boxHeight: 2` | Same | Interactive click to toggle series |
| Tooltip background | `--bg-elevated` (`#FFFFFF`) | `--bg-elevated` (`#202B26`) | Never default black box in light mode |
| Tooltip border | `1px solid var(--border-strong)` (`#CBD1D8`) | `1px solid var(--border-strong)` (`#384A43`) | `cornerRadius: 8`, `padding: 10` |
| Tooltip title font | `'Instrument Sans', sans-serif`, `12px`, weight `600`, `--text-primary` | Same | Formatted date/lap |
| Tooltip body font | `'JetBrains Mono', monospace`, `12px`, weight `500`, `--text-secondary` | Same | Strict tabular values |
| Tooltip interaction | `mode: 'index'`, `intersect: false` | Same | Instant crosshair feel |
| Animation duration | `320ms` (`0ms` when `prefers-reduced-motion: reduce`) | Same | Easing `'easeOutQuart'` |

### 8.2 Performance Management Chart (PMC — CTL / ATL / TSB)

| Series | Chart Type | Axis | Stroke / Fill | Width | Dash | Point Radius |
|---|---|---|---|---|---|---|
| **CTL (Fitness)** | Line | Left (`y`) | `--series-ctl` (`#1F5E4B` / `#4DB391`), fill `none` | `2.25px` | solid | `0` (`4px` hover) |
| **ATL (Fatigue)** | Line | Left (`y`) | `--series-atl` (`#C97A16` / `#E3A143`), fill `none` | `1.75px` | `[5, 3]` | `0` (`3.5px` hover) |
| **TSB (Form)** | Bar (subtle) or thin Line | Right (`y1`) | `--series-tsb` (`#4A6FA5` / `#7FA6DC`) at `28%` fill alpha (positive) / `--signal-rest` at `22%` alpha (negative `< -20`) | `1px` border | solid | bar `borderRadius: 2` |

- `tension: 0.25` (smooth yet honest to daily jumps), subtle dashed `0` horizontal line on `y1`.
- Container height: `240px` Dashboard, `300px` Readiness/expanded.

### 8.3 ACWR Risk Zone Bands Plugin Spec

Custom Chart.js `beforeDatasetsDraw` canvas plugin drawing horizontal risk bands across the full plot area (`left` → `right`):

| ACWR Range | Zone Label | Band Fill Token | Threshold Top Line | Line Point Color |
|---|---|---|---|---|
| `< 0.8` | `UNDERLOAD` | `--chart-band-underload` | `0.8` dashed `[4, 4]` `rgba(74, 111, 165, 0.45)` | `--series-tsb` |
| `0.8 – 1.3` | `SWEET SPOT` | `--chart-band-sweet` | `1.3` dashed `[4, 4]` `rgba(31, 122, 90, 0.50)` | `--signal-ready` |
| `1.3 – 1.5` | `CAUTION` | `--chart-band-caution` | `1.5` dashed `[4, 4]` `rgba(201, 122, 22, 0.55)` | `--signal-caution` |
| `> 1.5` | `DANGER` | `--chart-band-danger` | — (axis max `max(1.8, dataMax + 0.15)`) | `--signal-rest` |

- Right-aligned inline band labels rendered at `right - 8px` in `600 9px 'Plus Jakarta Sans', sans-serif`, `letter-spacing: 0.06em`, using AA-safe dark/light inks (`#204B6B`/`#94C3E6`, `#165E44`/`#72D1AB`, `#8E5207`/`#F0BE73`, `#9A2E29`/`#F09792`).
- Main ACWR line: `2px solid var(--text-primary)` connecting daily dots colored by risk band (`radius: 3.5px`, `hoverRadius: 5.5px`, `borderWidth: 1.5px` `var(--bg-surface)` ring).

### 8.4 HRV & RHR Baseline Band Chart

- **30-day rolling band (IQR / ±1 SD):** Translucent filled polygon (`--series-hrv` at `10%` light / `14%` dark, no border).
- **7-day moving average:** `2px solid var(--series-hrv)`, `tension: 0.3`.
- **Daily nightly values:** Scatter dots (`radius: 3px`) colored `--signal-caution` when suppressed below `-10%` of baseline, `--signal-rest` below `-15%`, `--series-hrv` otherwise.
- **Resting HR toggle/secondary view:** Same pattern using `--series-rhr` (inversion: elevated above baseline triggers caution/rest dot).

### 8.5 HR / Power Zones (Z1–Z5) Distribution

- Horizontal bar chart (or pure semantic HTML/CSS progress bars for razor-sharp DOM accessibility):
  - Bar height `14px`, `--radius-xs` (`4px`) right corners, track `var(--bg-muted)`.
  - Colors: `--zone-1` (`#768794`/`#7D8E99`) through `--zone-5` (`#B83630`/`#E06C65`).
  - Columns: Zone code (`Z2 Aerobic`, `Body-SM`), horizontal bar (`flex: 1`), duration (`Mono-Table`, right-aligned), share (`%`, `Mono-Table`, muted).

### 8.6 Chart Accessibility Contract

Every Chart.js `<canvas>` wrapper MUST provide:
- `role="img"` and a dynamic `aria-label` summarizing key figures (e.g., `"Performance Management Chart over 42 days: CTL 58, ATL 64, TSB minus 6."`).
- Either an adjacent visible summary strip OR a subtle `"Show data table"` disclosure button rendering a semantic `<table>` with tabular values so screen-reader and keyboard users have complete parity.

---

## 9. Frozen Contract Verification Checklist (for `SC-0-FE` & Wave 4)

- [ ] Exact hex values & CSS custom property names from §1.3 copied into `apps/frontend/src/styles/tokens.css`.
- [ ] Light-first `:root`, explicit `:root.dark`, and `@media (prefers-color-scheme: dark) { :root:not(.light) { ... } }` all defined + zero-FOUC inline `<script>` in `index.html`.
- [ ] `Instrument Sans`, `Plus Jakarta Sans`, and `JetBrains Mono` loaded with `preconnect` hints & `display=swap`.
- [ ] Every numeric telemetry figure, metric card, split, and table date uses `font-family: var(--font-mono)` + `font-variant-numeric: tabular-nums lining-nums`.
- [ ] Zero neon colors, zero purple/indigo glow gradients, zero hardcoded hex strings in `.vue` components (outside `tokens.css`).
- [ ] Caution small text always uses `--signal-caution-text` (`#8E5207` light / `#F0BE73` dark), never raw `--signal-caution` on light backgrounds.
- [ ] All 6 named keyframes (`contour-drift`, `panel-slide-in`, `proposal-pulse-ring`, `skeleton-shimmer`, `fade-rise`, `stream-caret`) implemented with `transform`/`opacity` only + `prefers-reduced-motion: reduce` guard.
- [ ] Topographic contour stroke opacity strictly `<= 0.12` light / `<= 0.16` dark.
- [ ] Minimum `44×44px` touch targets on `@media (pointer: coarse)`, `100svh` / `100dvh` viewport units, `env(safe-area-inset-*)` bottom padding, zero horizontal overflow at `390px`.
- [ ] Every interactive element has a crisp visible `:focus-visible` outline (`2px solid var(--focus-ring)`), and no status relies on color alone.
- [ ] All 12 base UI components + 8 views implement empty, loading (`SkeletonLoader`), and error (what happened + what to do) states.
- [ ] Chart.js helper reads CSS variables dynamically and repaints on theme toggle, including ACWR risk bands (`<0.8`, `0.8–1.3`, `1.3–1.5`, `>1.5`).
