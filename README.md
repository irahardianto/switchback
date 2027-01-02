<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/banner-dark.svg" />
  <source media="(prefers-color-scheme: light)" srcset="./docs/assets/banner-light.svg" />
  <img alt="Switchback — Rise through every turn." src="./docs/assets/banner-light.svg" width="100%" />
</picture>

<br />
<br />

<p><strong>Adaptive endurance training built on deterministic sports science, millisecond triage, and cost-capped serverless infrastructure.</strong></p>

<p>
  <a href="https://github.com/irahardianto/switchback/actions/workflows/ci.yml"><img alt="CI Status" src="https://img.shields.io/github/actions/workflow/status/irahardianto/switchback/ci.yml?branch=main&style=flat-square&label=CI&labelColor=182026" /></a>
  <a href="https://qlty.sh/gh/irahardianto/projects/switchback"><img alt="Maintainability" src="https://qlty.sh/gh/irahardianto/projects/switchback/maintainability.svg" /></a>
  <a href="https://qlty.sh/gh/irahardianto/projects/switchback"><img alt="Code Coverage" src="https://qlty.sh/gh/irahardianto/projects/switchback/coverage.svg" /></a>
  <a href="./LICENSE"><img alt="License: AGPL-3.0" src="https://img.shields.io/badge/License-AGPL--3.0-1F5E4B?style=flat-square&labelColor=182026" /></a>
  <a href="./apps/backend/Cargo.toml"><img alt="Rust 2024 + Axum 0.8" src="https://img.shields.io/badge/Rust_2024-Axum_0.8-1F5E4B?style=flat-square&labelColor=182026" /></a>
  <a href="./apps/frontend/package.json"><img alt="Vue 3 + TypeScript" src="https://img.shields.io/badge/Vue_3-TypeScript-1F5E4B?style=flat-square&labelColor=182026" /></a>
  <a href="./infra/README.md"><img alt="GCP Cloud Run + Firebase" src="https://img.shields.io/badge/GCP-Cloud_Run_%2B_Firebase-1F5E4B?style=flat-square&labelColor=182026" /></a>
  <a href="./infra/modules/spend-caps/README.md"><img alt="Monthly Spend Cap: $50" src="https://img.shields.io/badge/Spend_Cap-%2450%2Fmo-1F5E4B?style=flat-square&labelColor=182026" /></a>
</p>

<p>
  <a href="#why-switchback">Overview</a> &middot;
  <a href="#system-architecture">Architecture</a> &middot;
  <a href="#four-lane-intelligence">4-Lane AI</a> &middot;
  <a href="#quick-start">Quick Start</a> &middot;
  <a href="#engineering-standards">Governance</a> &middot;
  <a href="#production-deployment">Deployment</a>
</p>

</div>

---

A mountain switchback converts a steep, unforgiving grade into deliberate, sustainable ascents. **Switchback** applies that principle to endurance training: translating daily physiological and workout signals into adaptive plans that bend around travel, poor sleep, or missed sessions without driving athletes into overtraining.

## Why Switchback

<table>
  <tr>
    <td width="50%" valign="top">
      <strong>Pluggable Garmin Personal API</strong><br />
      Ingests read-only health and activity data via official Garmin JWT bearer exchange and native Rust FIT ZIP parsing (<code>fitparser</code>). All external ecosystems sit behind <code>trait HealthDataProvider</code>, keeping Intervals.icu, Strava, Apple Health, Wahoo, Oura, and <code>python-garminconnect</code> interface-ready.
    </td>
    <td width="50%" valign="top">
      <strong>Parallel Plans, Unified Recovery Budget</strong><br />
      Run date-bound goal plans (Half Marathon, Ironman 70.3, VO2 Max block) beside ongoing base or strength plans. <code>Primary</code> and <code>Supporting</code> priorities govern one shared daily load budget so fatigue trims <code>Supporting</code> volume first.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>Overtraining Guardrails &amp; 1-Click Proposals</strong><br />
      Monitors HRV suppression against 7-day and 30-day baselines, resting HR elevation, sleep debt, Body Battery, and CTL/ATL/TSB/ACWR. Every sync or life event surfaces a concrete brief, a before/after diff card, and <strong>Accept</strong>, <strong>Dismiss</strong>, or <strong>Escalate to AI Coach</strong> controls.
    </td>
    <td width="50%" valign="top">
      <strong>Deterministic Sports Science Engine</strong><br />
      Computes running VDOT/Riegel projections (5K, 10K, Half Marathon, Marathon), cycling FTP/W/kg and power curves, and swimming Critical Swim Speed (CSS) purely in Rust inside <code>switchback-engine</code>. Physiological metrics are never hallucinated by an LLM.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>Strict Tenant Privacy &amp; Isolation</strong><br />
      Enforces Firebase Auth (Google Sign-In) with an email allowlist, per-user <code>/users/{uid}/...</code> Firestore collections with client SDK access denied globally in <code>firestore.rules</code>, and AES-256-GCM envelope encryption for BYOK API keys.
    </td>
    <td width="50%" valign="top">
      <strong>Alpine-Survey Editorial UI</strong><br />
      Built light-first on warm mineral alabaster (<code>#FAF9F6</code>), crisp <code>1px</code> slate hairlines (<code>#E5E7EB</code>), Deep Alpine Pine (<code>#1F5E4B</code>), and tabular monospace telemetry (<code>JetBrains Mono</code>) paired with <code>Instrument Sans</code> and <code>Plus Jakarta Sans</code>. Includes dark mode.
    </td>
  </tr>
</table>

## Four-Lane Intelligence

Switchback isolates numerical math, fast typed triage, routine chat, and deep plan authoring into separate lanes so routine syncs avoid expensive planning token spend. Reference design: [`ADR-0002`](./docs/decisions/0002-three-layer-intelligence-jev-and-llms.md).

| Layer / Lane | Component & Default Model | Responsibility | Env Override | Cost / Latency Profile |
| :--- | :--- | :--- | :--- | :--- |
| **Layer 1: Deterministic** | Pure Rust (`switchback-engine`) | Banister `CTL`/`ATL`/`TSB`, `ACWR`, HRV/RHR baselines, sleep debt, FIT parsing, HR/power zones, `VDOT`/`FTP`/`CSS` | — | `$0`, `0 ms` external latency |
| **Layer 2: System One (Primary)** | **TypeSafe Jev** (`jev-latest`, `POST /v1/systemone`) | Parallel `noul` risk checks, `choice` action triage and chat intent routing, `score` session fit, safety verification | — | `~$0.10 / $0.30` per 1M est.; skips Layer 3 on ~80% of normal days |
| **Layer 2b: System One (Fallback)** | **OpenRouter** `deepseek/deepseek-v4.1-flash-1214` (fallback: **Gemini** `gemini-3.5-flash-lite`) | Strict JSON-mode triage when no Jev key is configured; deterministic rules if no LLM key exists | `AI_FALLBACK_TRIAGE_MODEL` | `$0.15 / $0.60` (Gemini `$0.30 / $2.50`) per 1M tokens |
| **Layer 3A: Planning** | **Gemini 4 Helium** (`gemini-helium` direct; fallback: `google/gemini-helium` via OpenRouter) | Multi-week plan creation, schedule adjustments, daily proposal briefs, smart escalation from Coach chat | `AI_PLANNING_MODEL` | `$1.50 / $7.50` per 1M tokens (covered by GCP spend cap) |
| **Layer 3B: Coach Chat** | **OpenRouter** `deepseek/deepseek-v4.1-flash-1214` (fallback: `gemini-helium`) | Routine Q&amp;A, telemetry lookups, workout explanations, form cues via SSE streaming and scoped tools | `AI_CHAT_MODEL` | `$0.15 / $0.60` per 1M tokens |

- **Smart chat escalation:** Every Coach turn runs Layer 2 intent classification first. Only `create_plan` and `modify_plan` escalate to `AI_PLANNING_MODEL`.
- **Automatic provider routing:** Any model override containing `/` routes through OpenRouter; otherwise Gemini is selected when available.
- **Safe form references:** Biomechanical cues include server-constructed YouTube search deep links (`youtube.com/results?search_query=...`), never raw LLM URLs.
- **Offline determinism:** Setting `AI_MODE=mock` exercises sync triage, proposals, and Coach SSE streams with zero outbound calls.

## System Architecture

```mermaid
flowchart TB
    subgraph Client["Frontend (Firebase Hosting CDN)"]
        Vue["Vue 3 + Vite + TypeScript + Tailwind + Pinia"]
        OTelWeb["W3C traceparent + Frontend Telemetry"]
        Vue --> OTelWeb
    end

    subgraph GCP["Google Cloud Platform ($0 idle, $50 Spend Cap)"]
        Auth["Firebase Auth (Inline, Google Sign-In + Allowlist)"]
        Sched["Cloud Scheduler (OIDC JWT, 04:00 & 20:00)"]

        subgraph Run["Cloud Run (Rust + Axum, min=0, max=2)"]
            API["REST & SSE API + Rate Limiter"]
            Eng["switchback-engine (Pure Rust Math & FIT Parser)"]
            Adapter["trait HealthDataProvider (v1: Garmin Personal API)"]
            SysOne["SystemOneClient (Jev / JSON Fallback)"]
            Llm["trait LlmProvider (Gemini / OpenRouter)"]
            API --> Eng
            API --> Adapter
            API --> SysOne
            API --> Llm
        end

        DB[("Cloud Firestore Native\nPer-user isolated collections")]
        SM["Secret Manager\n(AES-256-GCM Master KEK)"]
        Obs["Cloud Trace + Cloud Logging + Monitoring"]
        Cap["Native GCP Spend Caps\n(Cloud Run $20 + Gemini $30, $50 alert)"]
    end

    subgraph External["External APIs"]
        Garmin["Garmin Connect Personal API (REST + JWT + FIT ZIP)"]
        Jev["TypeSafe Jev API"]
        Gemini["Gemini Developer API"]
        OR["OpenRouter (OpenAI-compatible)"]
    end

    Vue -->|"HTTPS /api/** + ID Token + traceparent"| API
    API --> Auth
    Sched -->|"OIDC /internal/cron/sync"| API
    API --> DB
    API --> SM
    Run -->|"OTLP + Structured JSON Logs"| Obs
    Adapter --> Garmin
    SysOne --> Jev
    Llm --> Gemini
    Llm --> OR
```

Read the full specification in [`docs/design-spec.md`](./docs/design-spec.md) and the design system in [`docs/design-ux.md`](./docs/design-ux.md).

## Quick Start

**Prerequisites:** Rust `1.97+` (Edition `2024`, CI uses `1.98.1`), Node `22+` (CI uses `24`), `pnpm 10+` (CI uses `12`), and optional Docker + Docker Compose for local emulators and tracing.

**Environment templates:** Root [`.env.example`](./.env.example) documents all **35 backend variables** (plus commented Option 2 overrides). [`apps/frontend/.env.example`](./apps/frontend/.env.example) seeds the **8 validated frontend variables** parsed by [`apps/frontend/src/lib/env.ts`](./apps/frontend/src/lib/env.ts) (plus a `VITE_DEV_AUTH_BYPASS` placeholder).

<details open>
<summary><strong>Option 1: Zero-credential local dev (in-memory, $0)</strong></summary>

<br />

Boot the backend with deterministic in-memory and mock adapters. Startup seeds multi-week athlete telemetry (`dev-athlete-001`) and binds `PORT=8080`.

1. Start the backend from `apps/backend`:

```bash
APP_ENV=local \
DEV_AUTH_BYPASS=true \
STORAGE_MODE=memory \
PROVIDER_MODE=mock \
AI_MODE=mock \
PORT=8080 \
cargo run -p switchback-server
```

2. Start the frontend in a second terminal from `apps/frontend`:

```bash
cp .env.example .env.local
pnpm install
pnpm dev
```

3. Open `http://localhost:5173`. [`vite.config.ts`](./apps/frontend/vite.config.ts) proxies `/api`, `/health`, and `/ready` to `http://localhost:8080`. Run the frontend standalone without the backend via `VITE_API_MODE=mock pnpm dev`.

> **Fail-closed guard:** Setting `DEV_AUTH_BYPASS=true` when `APP_ENV` is `staging` or `production` aborts server startup before binding a port.

</details>

<details>
<summary><strong>Option 2: Local Firebase Emulators + Jaeger OTLP</strong></summary>

<br />

[`docker-compose.yml`](./docker-compose.yml) binds every service to `127.0.0.1`: Firebase Auth Emulator (`:9099`), Firestore Emulator (`:8085`, matching [`firebase.json`](./firebase.json) so `switchback-server` keeps `PORT=8080`), Emulator UI (`:4000`), Jaeger OTLP HTTP (`:4318`), and Jaeger UI (`:16686`).

1. Start the emulator and tracing stack from the repository root:

```bash
docker compose up -d
```

2. Boot the backend from `apps/backend` targeting Firestore on `127.0.0.1:8085` and Jaeger OTLP on `http://127.0.0.1:4318`:

```bash
APP_ENV=local \
DEV_AUTH_BYPASS=true \
STORAGE_MODE=firestore \
GCP_PROJECT_ID=demo-switchback \
FIRESTORE_EMULATOR_HOST=127.0.0.1:8085 \
PORT=8080 \
PROVIDER_MODE=mock \
AI_MODE=mock \
OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4318 \
cargo run -p switchback-server
```

3. Open Jaeger UI at `http://127.0.0.1:16686` or the Firebase Emulator UI at `http://127.0.0.1:4000`.

4. Test real Firebase Auth token verification locally instead of `DEV_AUTH_BYPASS`: set `DEV_AUTH_BYPASS=false`, `FIREBASE_PROJECT_ID=demo-switchback`, `FIREBASE_AUTH_EMULATOR_HOST=127.0.0.1:9099`, and `ALLOWED_EMAILS=athlete@switchback.local` on the backend, and set `VITE_FIREBASE_PROJECT_ID=demo-switchback` plus `VITE_FIREBASE_AUTH_EMULATOR_HOST=127.0.0.1:9099` in `apps/frontend/.env.local`.

</details>

## Engineering Standards

### Monorepo Map

Switchback organizes both Rust and Vue by vertical business slice (`Context -> Feature -> Layer`):

```text
switchback/
├── apps/
│   ├── backend/                     # Rust 2024 Cargo workspace (MSRV 1.97, Axum 0.8)
│   │   ├── Cargo.toml               # Workspace pins, clippy::pedantic, denied unwrap/expect
│   │   ├── Dockerfile               # Multi-stage minimal Rust container
│   │   └── crates/
│   │       ├── switchback-domain/   # Canonical types, Clock trait, domain errors (zero I/O)
│   │       ├── switchback-engine/   # Sports science math & FIT ZIP parser (zero I/O)
│   │       ├── switchback-providers/# trait HealthDataProvider + Garmin Personal API + mocks
│   │       ├── switchback-ai/       # TypeSafe Jev + Gemini/OpenRouter LlmProvider + mocks
│   │       └── switchback-server/   # Axum HTTP/SSE, Firestore REST, AES-256-GCM, 7 slices
│   │           └── src/features/    # auth, sync, telemetry, readiness, plans, proposals, coach
│   ├── frontend/                    # Vue 3.5 + Vite 8 + TypeScript 6 + Tailwind v4 + Pinia 4
│   │   └── src/features/            # auth, dashboard, readiness, plans, proposals, activities, coach, settings
│   └── e2e/                         # Isolated Playwright end-to-end suite
├── infra/                           # Terraform >= 1.10 (hashicorp/google ~> 8.0, Singapore default)
│   └── modules/                     # artifact-registry, cloud-run, firebase, firestore, scheduler, github-wif, spend-caps
├── docs/
│   ├── assets/                      # Adaptive light/dark hero SVG banners
│   ├── decisions/                   # ADRs 0001-0003
│   └── *.md                         # design-spec, design-ux, api_contracts, db_contracts, project_conventions
├── .github/workflows/               # ci.yml, deploy.yml (keyless WIF)
├── .qlty/qlty.toml                  # Qlty maintainability rules
├── docker-compose.yml               # Local Auth (:9099), Firestore (:8085), Jaeger (:4318 / :16686)
├── firebase.json                    # Hosting rewrites & emulator ports
├── firestore.rules                  # Fail-closed rules denying all client SDK access in v1
├── firestore.indexes.json           # Composite indexes & field overrides
├── deny.toml                        # cargo-deny license & advisory policy
├── lefthook.yml                     # Parallel pre-commit & commit-msg hooks
├── .gitleaks.toml                   # Secret detection config
└── commitlint.config.cjs            # Conventional Commits policy
```

### Governance & Quality Gates

Local commits (`lefthook`) and GitHub Actions ([`ci.yml`](./.github/workflows/ci.yml)) enforce automated checks across every layer:

| Gate | Tool | Command / Scope |
| :--- | :--- | :--- |
| **Secrets** | `gitleaks` | `gitleaks protect --staged --config .gitleaks.toml --redact` (pre-commit) and full history scan in CI |
| **Code Quality** | `qlty` | `qlty check --all --no-fix --no-upgrade-check` (`.qlty/qlty.toml`) |
| **Rust Lint & Format** | `rustfmt`, `clippy::pedantic` | `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings` (denies `unwrap`/`expect`) |
| **Rust Tests** | `cargo test` | `cargo test --workspace --locked` (zero external network calls) |
| **Rust Supply Chain** | `cargo-deny`, `cargo-audit` | `cargo deny check --config deny.toml`, `cargo audit`, and CycloneDX SBOM artifact |
| **Frontend Checks** | `vue-tsc`, `eslint`, `prettier` | `pnpm type-check`, `pnpm lint`, `pnpm format:check` in `apps/frontend` |
| **Frontend Tests & Audit** | `vitest`, `vite`, `pnpm audit` | `pnpm test`, `pnpm build`, `pnpm audit --audit-level=high` in `apps/frontend` |
| **IaC & Container** | `terraform`, `tflint`, `trivy` | `terraform -chdir=infra fmt -check -recursive`, `terraform -chdir=infra validate`, `tflint`, `trivy` IaC & image scans |
| **SAST** | CodeQL | `rust` and `javascript-typescript` matrix in CI |
| **E2E Verification** | `playwright` | `pnpm test` (local sandbox) and `pnpm test:deployed` (live Firebase + Cloud Run + Firestore) in `apps/e2e` |
| **Commit Hygiene** | `commitlint` | Conventional Commits enforced via `commitlint.config.cjs` |
| **Workflow Syntax** | `actionlint` | Optional local check: `actionlint .github/workflows/*.yml` (not currently wired in `ci.yml`) |

## Production Deployment

Switchback targets `$0/mo` idle cost on GCP with inline Firebase attached directly to one project, defaulting to **Singapore (`asia-southeast1` / `Asia/Singapore`)**. Full guide: [`infra/README.md`](./infra/README.md).

1. **Bootstrap the master KEK in Secret Manager before the first Cloud Run apply:** generate a 32-byte key (`openssl rand -base64 32`) and upload it to `switchback-master-kek` (`MASTER_KEK_BASE64`).
2. **Apply Terraform (`infra/`):** provisions `artifact-registry` (keep-last-3 policy), `cloud-run` (`min=0`, `max=2`, `512Mi`, `60s` timeout), [`firebase`](./infra/modules/firebase) (inline project + Web App config export for `VITE_FIREBASE_*` + optional keyless E2E token-creator IAM), `firestore` (Native + 22 composite indexes + 5 `fieldOverrides`), `scheduler` (`04:00` / `20:00` OIDC sync jobs), `github-wif`, and `spend-caps`.
3. **Wire keyless GitHub Actions WIF:** populate `GCP_WORKLOAD_IDENTITY_PROVIDER`, `GCP_PROD_DEPLOY_SA` (deploys Cloud Run, Hosting, Firestore rules, and indexes via pinned `firebase-tools@16.0.1`), and `GCP_PR_PREVIEW_SA` (read-only on prod unless an isolated `FIREBASE_PREVIEW_PROJECT_ID` is set).
4. **Enforce native `$50/mo` GCP spend caps:** `hashicorp/google` `v8.12.0` does not yet expose the `spend_cap` HCL block on `google_billing_budget`. Run [`infra/modules/spend-caps/enable-spend-caps.sh`](./infra/modules/spend-caps/enable-spend-caps.sh) after `terraform apply` to enforce Cloud Run (`$20/mo`) and Gemini API (`$30/mo`) caps alongside the `$50/mo` alert budget. Lift active caps with `--lift` before deleting budgets. Details: [`infra/modules/spend-caps/README.md`](./infra/modules/spend-caps/README.md).
5. **Run full deployed E2E verification (keyless, zero passwords):** provision an isolated Firebase Auth test user with `pnpm --dir apps/e2e ensure-test-user -- --project <project-id>`, add its email to `allowed_emails` + configure `e2e_token_creator_members` / `grant_prod_deploy_e2e_token_creator = true` in `infra/terraform.tfvars`, copy `apps/e2e/.env.e2e.example` to `apps/e2e/.env.e2e`, and run `pnpm --dir apps/e2e test:deployed` (or trigger [`.github/workflows/e2e-deployed.yml`](./.github/workflows/e2e-deployed.yml) via WIF).

### Promoted Contracts & ADRs

- **Specifications:** [`design-spec.md`](./docs/design-spec.md) · [`design-ux.md`](./docs/design-ux.md) · [`api_contracts.md`](./docs/api_contracts.md) · [`db_contracts.md`](./docs/db_contracts.md) · [`project_conventions.md`](./docs/project_conventions.md)
- **ADRs ([`docs/decisions/`](./docs/decisions/)):**
  - [`0001-garmin-personal-api-and-provider-trait.md`](./docs/decisions/0001-garmin-personal-api-and-provider-trait.md): Official Garmin Connect Personal API, 23 read-only endpoints, 28/31-day chunking, `fitparser`, and `trait HealthDataProvider`.
  - [`0002-three-layer-intelligence-jev-and-llms.md`](./docs/decisions/0002-three-layer-intelligence-jev-and-llms.md): Pure Rust engine, TypeSafe Jev System One with JSON-mode fallback, and 4-lane `trait LlmProvider` routing.
  - [`0003-gcp-serverless-firestore-and-spend-caps.md`](./docs/decisions/0003-gcp-serverless-firestore-and-spend-caps.md): Cloud Run (`min=0, max=2`), Firebase Auth allowlist, Firestore v1 REST (`reqwest` + `rustls`), AES-256-GCM envelope encryption, and native spend caps.

## License and Contributing

Install local hooks with `lefthook install` and format commits using Conventional Commits (`feat:`, `fix:`, `docs:`, `refactor:`, `chore:`). Open pull requests against `main` with all CI gates green.

Switchback is licensed under the **GNU Affero General Public License v3.0 (AGPL-3.0)**. See [`LICENSE`](./LICENSE) for the full text.

If you run a modified version of Switchback on a publicly accessible server and allow users to interact with it over a network, Section 13 of the AGPL-3.0 requires making the Corresponding Source of your modified version available to those users at no charge.
