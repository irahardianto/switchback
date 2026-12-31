# Switchback — Architecture & Product Specification

> **Brand Name:** **Switchback**  
> **Tagline:** *Rise through every turn.*  
> **Description:** *A mountain switchback turns a steep, unforgiving grade into a series of deliberate, sustainable ascents. Switchback brings that same principle to your training—translating your health and workout signals into adaptive plans that bend around travel, poor sleep, or missed sessions, progressively building your fitness, endurance, and athletic capability without pushing you into overtraining.*  
> **License:** AGPL-3.0 (Public GitHub Repository)  
> **Primary Ecosystem (v1):** Official Garmin Connect Personal API (modular adapter pattern for future providers)

---

## 1. Brand Identity & Product Pillars

- **Visual Identity & UX Direction (Light-First, Anti-"AI Slop"):**
  - **Light-first editorial athletic UI** (with optional dark mode toggle) rooted in a restrained topographic / alpine-survey aesthetic:
    - **Canvas & Surfaces:** Warm mineral alabaster (`#FAF9F6`) background, pure white (`#FFFFFF`) elevated cards with crisp `1px` warm-slate hairlines (`#E5E7EB`), zero neon/purple glow gradients.
    - **Brand & Semantic Palette:** Deep Alpine Pine (`#1F5E4B`) primary brand ink, Slate Charcoal (`#182026`) primary text, semantic recovery signals — Balanced/Ready (`#1F7A5A`), Caution/Strain (`#C97A16`), Overreaching/Rest (`#C2413B`).
    - **Typography:** Crisp geometric/humanist display & UI sans (`Instrument Sans` / `Plus Jakarta Sans`) paired with strict tabular monospace (`JetBrains Mono`) for all physiological telemetry (HRV, paces, watts, CTL/ATL/TSB) so numbers never jitter.
    - **Subtle Brand Motif:** Hairline topographic contour / switchback bend geometry in the logo mark and empty states.
  - **Intuitive over cluttered:** Curated per-user metric & sport toggles so athletes track what matters to them without intervals.icu's overwhelming chart-builder UX.
- **Audience & Access (v1):** Personal / invite-only first. Built with strict per-user data isolation (`/users/{uid}/...` in Firestore) and **Google Sign-In via Firebase Auth**, gated by a configurable **email allowlist**.
- **First-Class Sports (v1):**
  - **Endurance Trio:** Running, Cycling, Swimming (including combined Triathlon / Ironman support).
  - **General Health & Strength:** Sleep, HRV, Resting HR, Body Battery, Stress, SpO2, VO2 Max, HR Zones, Weight, and Strength volume/load.
  - All other Garmin activity types still sync and contribute to global training load & recovery calculations.

---

## 2. System Architecture

```mermaid
flowchart TB
    subgraph Client["Frontend (Firebase Hosting — Free CDN)"]
        Vue["Vue 3 + Vite + TypeScript + Tailwind + Pinia"]
        OTelWeb["W3C traceparent + Frontend Telemetry"]
        Vue --> OTelWeb
    end

    subgraph GCP["Google Cloud Platform ($0 idle, $50 Native Spend Caps)"]
        Auth["Firebase Auth (Google Sign-In + Email Allowlist)"]
        Sched["Cloud Scheduler (OIDC JWT — 4am & 8pm default)"]

        subgraph Run["Cloud Run (Rust + Axum, min=0, max=2)"]
            API["REST & SSE API + Rate Limiter"]
            Eng["Deterministic Sports Science Engine\n(CTL/ATL/TSB, ACWR, VDOT, FTP, CSS, FIT parser)"]
            Adapter["trait HealthDataProvider\n(v1: Garmin Personal API)"]
            JevClient["System One Client (Jev / Fallback)"]
            LLMClient["System Two Client (Gemini API / OpenRouter)"]
            API --> Eng
            API --> Adapter
            API --> JevClient
            API --> LLMClient
        end

        DB[("Cloud Firestore (Native)\nPer-user isolated collections")]
        SM["Secret Manager\n(AES-256-GCM Master KEK)"]
        Obs["Cloud Trace + Cloud Logging + Cloud Monitoring"]
        Cap["Native GCP Spend Cap Budgets\n(Cloud Run + Gemini API = $50 enforced cap)"]
    end

    subgraph External["External APIs"]
        Garmin["Garmin Connect Personal API\n(REST + JWT + FIT ZIP)"]
        Jev["TypeSafe Jev API"]
        Gemini["Gemini Developer API"]
        OR["OpenRouter (OpenAI-compatible)"]
    end

    Vue -->|"HTTPS /api/** + Firebase ID Token + traceparent"| API
    API --> Auth
    Sched -->|"OIDC /internal/cron/sync"| API
    API --> DB
    API --> SM
    Run -->|"OTLP + Structured JSON Logs"| Obs
    Adapter --> Garmin
    JevClient --> Jev
    LLMClient --> Gemini
    LLMClient --> OR
```

---

## 3. Pluggable Data Ingestion & Sync

### Modular Provider Interface (Rust)
All external ecosystems sit behind a core Rust trait (`HealthDataProvider`), normalizing vendor payloads into canonical domain types (`DailyWellness`, `ActivitySummary`, `ActivityStream`, `PhysioZones`, `UserBiometrics`):

- **v1 Primary Adapter — Official Garmin Connect Personal API:**
  - Uses Garmin's official Personal API token (`personalApiToken` → JWT bearer token exchange). No user password or MFA handling required.
  - Endpoints ingested: Daily Sleep & Summaries, HRV & Summaries, Body Battery, Daily Stress, Daily Heart Rate, SpO2, Daily Summaries, Weight & Goals, VO2 Max, Fitness Age, HR Zones, Activity Search, Activity Details, and Activity FIT ZIP downloads (parsed natively in Rust via `fitparser`).
  - User API keys are encrypted at rest in Firestore via **AES-256-GCM envelope encryption** using a master key from GCP Secret Manager.
- **Future Plug-in Adapters (Interface-Ready):**
  - `python-garminconnect` / unofficial connector (for Garmin-native Training Readiness or two-way workout push to watch).
  - Intervals.icu, Strava, Apple Health, Wahoo, Oura, etc.

### Sync Cadence
- **Configurable per user** (respecting user's IANA timezone).
- **Defaults:** Early morning (**04:00**) for fresh sleep/HRV readiness + evening (**20:00**) to process the day's workouts and prep tomorrow's brief.
- **Manual "Sync Now":** Always available in the dashboard (rate-limited per user) for immediate updates after a workout.

---

## 4. Training Plans, Overtraining Prevention & Dynamic Adaptation

### Parallel Plans with Unified Recovery Budget
- Users can run **multiple training plans simultaneously**, supporting both:
  - **Date-bound goal plans** (e.g., Sub-1:45 Half Marathon, Ironman 70.3, VO2 Max block by a target date).
  - **Indefinite ongoing plans** (e.g., general aerobic health, Zone 2 base maintenance, strength & longevity).
- Each plan has a **Priority (`Primary` vs `Supporting`)** and its own dedicated progress card and benchmark predictions.
- All active plans feed into a **single unified daily schedule and combined training-load budget** so Switchback avoids stacking conflicting hard sessions and automatically scales back `Supporting` plans first when fatigue rises.

### Overtraining Prevention Guardrails (First-Class Pillar)
Continuously monitors physiological strain across all synced data:
- **HRV suppression** vs. personal 7-day / 30-day rolling baseline.
- **Resting HR elevation** and **sleep duration / quality debt**.
- **Body Battery** morning recharge & daily stress load.
- **Training Load Balance:** CTL (Fitness), ATL (Fatigue), TSB (Form), and Acute:Chronic Workload Ratio (**ACWR**).

### Proactive Proposals + 1-Click Approval
- After every sync (or logged life event such as travel, illness, or a late night), Switchback evaluates recovery and plan adherence.
- When an adjustment is warranted, the dashboard surfaces:
  1. **A crisp Situational Brief** explaining *what happened* with concrete numbers (e.g., *"HRV dropped 19% below baseline, 4.8h sleep, and ACWR is 1.42 — elevated overtraining risk"*).
  2. **A before/after Proposal Diff Card** (e.g., swap today's Threshold Intervals for 35m Easy Zone 2, shift Threshold to Thursday, trim Supporting strength volume).
  3. **User controls:** **Accept (1-click)**, **Dismiss**, or **Discuss with AI Coach**.

### Performance Benchmarks & Predictions
Computed deterministically in Rust (never hallucinated) and tracked over time alongside plan progress:
- **Running:** 5K, 10K, Half Marathon, Marathon projections (VDOT / Riegel / recent best efforts + CTL trend).
- **Cycling:** Estimated FTP, W/kg, key power durations (5s / 1m / 5m / 20m / 60m).
- **Swimming:** Critical Swim Speed (CSS) and pace per 100m.
- **General Health:** VO2 Max trend, Zone 2 weekly minutes, HRV stability index.

---

## 5. Three-Layer Intelligence Architecture

| Layer | Technology | Responsibility | Cost / Latency Profile |
| :--- | :--- | :--- | :--- |
| **Layer 1: Deterministic Engine** | Pure Rust (`switchback-engine`) | CTL/ATL/TSB, ACWR, HRV/RHR baselines, sleep debt, FIT parsing, HR/power zone distribution, VDOT/FTP/CSS predictions, workout-to-plan matching. | `0 ms` external latency, `$0` |
| **Layer 2: System One Decisions** | **TypeSafe Jev** (HTTP API) with graceful fallback to fast LLM JSON mode if Jev key not set | Runs on every sync & chat turn: parallel `Noul` risk checks (`overtraining_risk`, `missed_key_session`, `schedule_conflict`), `Choice` action triage (`keep_plan` / `downgrade_today` / `swap_rest` / `restructure_week`), `Score` session-readiness fit, post-generation safety verification, and chat intent routing. | Milliseconds, fractions of a cent — prevents waking Layer 3 on ~80% of normal days |
| **Layer 3: System Two Coaching** | **Gemini Developer API** (`generativelanguage`) + **OpenRouter** (OpenAI-compatible) behind `trait LlmProvider` | Fires only when needed: generating new multi-week plans, restructuring schedules, authoring situational briefs, and powering interactive AI Coach conversations with streaming SSE + tool calling. | Called only on demand or when Layer 2 escalates |

- **AI Key Management:** Supports encrypted per-user **BYOK** keys (Garmin Personal API, Gemini, OpenRouter, Jev) stored in Firestore, with optional server-configured default keys (via Secret Manager) for the owner account.
- **AI Coaching Agent:**
  - Full read access to synced Garmin metrics, recent activities, active plans, and recovery baselines via scoped tool calls.
  - Can author new plans, modify/reschedule existing plans (surfacing inline confirmation diff cards in chat), and explain *why* workouts are structured a given way.
  - **Form & Exercise References:** Provides structured biomechanical form cues paired with **smart YouTube search deep links** (`youtube.com/results?search_query=...`) — zero extra API setup and zero hallucinated dead URLs.

---

## 6. End-to-End Observability & Tracing

Aligned with `awesome-agv`'s **Logging & Observability Mandate** (every operation entry point logs start/success/failure with `correlationId`, `operation`, `duration`, `userId`, and structured error context via middleware):

- **Frontend (Vue 3):** Generates/propagates W3C `traceparent` headers on every API call and reports key UI latency/error breadcrumbs.
- **Backend (Rust + Axum):**
  - `tracing` + `tracing-opentelemetry` + `tower-http` trace middleware extracting `traceparent` and instrumenting every route, Firestore query, Garmin API call, Jev judgment, and LLM stream.
  - Structured JSON logs formatted for **Google Cloud Logging** with `logging.googleapis.com/trace` and `logging.googleapis.com/spanId` correlation so clicking any log line jumps straight to the full distributed trace in **Cloud Trace**.
  - OpenTelemetry metrics (request latency, sync success/error counts, Jev decision distribution, LLM token usage/cost per user) exported to **Google Cloud Monitoring** (free tiers: 2.5M trace spans/mo, 50 GiB logs/mo).
- **Local Dev:** Exports to a local Jaeger/OTLP container via `docker compose`.

---

## 7. Engineering Excellence, Governance & CI/CD

### Adopted from `irahardianto/awesome-agv`
We will bootstrap the repo with `npx awesome-agv --stacks rust,axum,typescript,vue --force` and enforce its core engineering principles from day one:
- **Testability-First Architecture (I/O Isolation):** Pure business logic (`logic.rs` / pure TS modules) completely decoupled from I/O. Every external dependency (Firestore, Garmin API, Jev, Gemini/OpenRouter, Clock) sits behind a trait/interface with a production adapter AND a mock/test double. Unit tests run with zero network/DB calls.
- **Vertical Feature Slices (`Context → Feature → Layer`):** Both Rust and Vue organize by business feature (`readiness/`, `plans/`, `proposals/`, `coach/`, `sync/`, `auth/`), never by top-level technical layers (`controllers/`, `models/`).
- **Vue Idioms:** `<script setup lang="ts">`, Pinia **Setup Store API** with injected API clients (`inject()`), co-located `*.spec.ts` Vitest tests.
- **Rust Idioms:** Inline `#[cfg(test)] mod tests` for unit tests, crate-level `tests/` for black-box integration tests, typed `thiserror` per-feature errors, strict `clippy::pedantic` + denied `unwrap()`/`expect()` in production code.
- **ADRs (`docs/decisions/`):** Document major architectural choices (Garmin Personal API, 3-layer AI split, Firestore schema, Native GCP Spend Caps) using the `adr` skill format.

### Pre-Commit Hooks & Quality / Security Validators
Every commit (locally via **`lefthook`**) and every PR (via **GitHub Actions**) enforces strict automated governance:

| Gate | Tooling | Scope & Enforcement |
| :--- | :--- | :--- |
| **Secrets Prevention** | **`gitleaks`** | Pre-commit staged diff scan + full PR/history CI scan (blocks API keys, GCP creds, `.env`, Garmin tokens). |
| **Unified Code Quality** | **`qlty.sh`** (`.qlty/qlty.toml`) | Complexity, duplication, maintainability smells, and multi-language lint checks (`qlty check` locally & in CI). |
| **Rust Formatting & Lints** | `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` | Enforces `clippy::pedantic`, denies `unwrap_used`/`expect_used` outside tests. |
| **Rust Supply Chain & Licenses** | **`cargo deny check`** (`deny.toml`) + **`cargo audit`** + CycloneDX SBOM | Enforces AGPL-3.0-compatible license allowlist, bans vulnerable/yanked/unmaintained crates, flags duplicate versions, runs daily/PR CVE checks. |
| **Frontend Quality & Types** | `eslint` (`eslint-plugin-vue`, `@typescript-eslint` strict) + `prettier` + `vue-tsc --noEmit` + `pnpm audit --audit-level=high` | Zero type errors, strict Vue Composition API & accessibility rules, high/critical CVE block. |
| **Infrastructure & Container Security** | `terraform fmt -check`, `terraform validate`, `tflint`, **`trivy`** (IaC + Docker image scan) | Catches misconfigured IAM, public buckets, container CVEs before deploy. |
| **Commit Hygiene & Repo Security** | Conventional Commits check (`commitlint`), GitHub **CodeQL**, **Dependabot** | Clean changelog history and automated dependency/SAST monitoring. |

### Security, Hard `$50` Spend Cap & GCP Deployment
- **Authentication & Abuse Protection:** Firebase Auth (Google Sign-In) ID token verification in Axum + strict **Email Allowlist** + per-user/IP rate limits + OIDC-verified Cloud Scheduler cron + Cloud Run locked to `min-instances=0`, `max-instances=2`, `memory=256Mi–512Mi`, `timeout=60s`.
- **Hard `$50/mo` Spend Cap (Native GCP Enforced Spend Cap Budgets):**
  - **Cloud Run** (`152E-C115-5142`): Native enforced monthly spend cap (e.g., `$20`) — automatically pauses new usage at 100% and auto-resets on the 1st of the month without deleting data.
  - **Gemini API** (`AEFD-7695-64FA`): Native enforced monthly spend cap (e.g., `$30`).
  - **Project-Wide Alerts Budget (`$50`):** 50% / 80% / 100% alerts covering ancillary services (Firestore, Trace, Artifact Registry — already protected because all traffic flows through allowlisted, rate-limited Cloud Run).
  - **Provider-Side Caps:** Spend limits configured on OpenRouter & TypeSafe/Jev accounts.
- **CI/CD & Environments:**
  - **GitHub Actions (Public AGPL-3.0, Free Unlimited Runners)** authenticating to GCP via **Workload Identity Federation (OIDC)** — zero JSON keys.
  - **Artifact Registry Cleanup Policy:** Retains only the last 3 container images to stay inside the `0.5 GB` permanent free tier.
  - **Local Dev (`$0`):** `docker compose` (Firebase Auth + Firestore Emulators + Jaeger OTLP) + `cargo watch` + `vite dev`.
  - **PR Previews (`$0`):** Full governance/test suite + Firebase Hosting ephemeral PR preview channel.

---

## 8. Monorepo Layout (`awesome-agv` Vertical-Slice Standard)

```text
switchback/
├── .agents/                          # Installed via `npx awesome-agv --stacks rust,axum,typescript,vue`
├── .github/workflows/                # ci.yml (lint/test/qlty/gitleaks/deny/audit/trivy), deploy.yml (OIDC)
├── .qlty/
│   └── qlty.toml                     # qlty.sh code quality & maintainability config
├── lefthook.yml                      # Fast parallel pre-commit hooks (gitleaks, fmt, clippy, eslint, commitlint)
├── deny.toml                         # cargo-deny license allowlist, bans & advisory policy
├── docker-compose.yml                # Local Firebase Emulators (Auth + Firestore) + Jaeger OTLP
├── firebase.json                     # Firebase Hosting rewrites (/api/** -> Cloud Run) & Firestore rules
├── LICENSE                           # AGPL-3.0
│
├── docs/
│   └── decisions/                    # Architecture Decision Records (ADRs)
│       ├── 0001-garmin-personal-api-and-provider-trait.md
│       ├── 0002-three-layer-intelligence-jev-and-llms.md
│       └── 0003-gcp-serverless-firestore-and-spend-caps.md
│
├── apps/
│   ├── backend/                      # Rust + Axum Cargo Workspace
│   │   ├── Cargo.toml                # [workspace] + workspace lints (clippy pedantic, unwrap denied)
│   │   ├── Cargo.lock                # Committed for binary reproducibility
│   │   ├── Dockerfile                # Multi-stage minimal distroless Rust image
│   │   └── crates/
│   │       ├── switchback-domain/    # Pure canonical domain types & error traits (zero I/O)
│   │       ├── switchback-engine/    # Pure sports science math (CTL/ATL/TSB, ACWR, VDOT, FTP, CSS, FIT)
│   │       ├── switchback-providers/ # trait HealthDataProvider + Garmin Personal API + mocks
│   │       ├── switchback-ai/        # Jev System One client + Gemini/OpenRouter trait LlmProvider + mocks
│   │       └── switchback-server/    # Axum binary + lib.rs (for integration testing)
│   │           ├── src/
│   │           │   ├── main.rs       # Dependency wiring & graceful shutdown
│   │           │   ├── lib.rs        # Public router/app builder for integration tests
│   │           │   ├── config.rs     # Typed env configuration
│   │           │   ├── error.rs      # AppError -> RFC 7807 Problem Details HTTP responses
│   │           │   ├── telemetry.rs  # OTel tracing + GCP Cloud Logging JSON + metrics
│   │           │   ├── crypto.rs     # AES-256-GCM envelope encryption via Secret Manager KEK
│   │           │   ├── router.rs     # Routes, auth/rate-limit/trace middleware stack
│   │           │   └── features/     # Vertical business slices (service, logic, models, repo, firestore, mock)
│   │           │       ├── auth/
│   │           │       ├── sync/
│   │           │       ├── telemetry/
│   │           │       ├── readiness/
│   │           │       ├── plans/
│   │           │       ├── proposals/
│   │           │       └── coach/
│   │           └── tests/            # Crate-level black-box API integration tests
│   │
│   ├── frontend/                     # Vue 3 + Vite + TypeScript + Tailwind + Pinia
│   │   ├── package.json              # pnpm + strict scripts (lint, type-check, test, build)
│   │   └── src/
│   │       ├── main.ts               # App bootstrap, Pinia, DI container for API adapters
│   │       ├── App.vue               # Root shell hosting <RouterView>
│   │       ├── styles/tokens.css     # Switchback light-first alpine design tokens
│   │       ├── components/
│   │       │   ├── ui/               # Reusable design system primitives
│   │       │   └── layout/           # App shell, navigation, docked AI Coach drawer
│   │       ├── composables/          # Global composables (useTrace, useAuth, useTheme)
│   │       ├── views/                # Route entry views
│   │       └── features/             # Vertical slices (components, store/*.store.ts, api/{,backend,mock}, types, *.spec.ts)
│   │           ├── auth/
│   │           ├── dashboard/
│   │           ├── readiness/
│   │           ├── plans/
│   │           ├── proposals/
│   │           ├── activities/
│   │           ├── coach/
│   │           └── settings/
│   │
│   └── e2e/                          # Isolated Playwright end-to-end tests
│
└── infra/                            # Terraform IaC modules
    ├── main.tf
    ├── variables.tf
    ├── outputs.tf
    └── modules/
        ├── artifact-registry/        # Docker repo + keep-last-3 cleanup policy
        ├── cloud-run/                # Service (min=0, max=2), IAM, Secret Manager bindings
        ├── firestore/                # Native DB + indexes
        ├── scheduler/                # OIDC-authenticated sync cron jobs
        ├── github-wif/               # Workload Identity Federation for keyless GitHub Actions
        └── spend-caps/               # Native GCP Spend Cap Budgets (Cloud Run + Gemini API) + alert budget
```
