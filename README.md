# Switchback

**Rise through every turn.**

[![License: AGPL-3.0](https://img.shields.io/badge/License-AGPL--3.0-1F5E4B.svg)](./LICENSE)

A mountain switchback turns a steep, unforgiving grade into a series of deliberate, sustainable ascents. **Switchback** brings that same principle to endurance training: translating daily physiological and workout signals into adaptive plans that bend around travel, poor sleep, or missed sessions without pushing athletes into overtraining.

---

## Product Pillars

- **Light-First Alpine Editorial UI:** Built on warm mineral alabaster (`#FAF9F6`), white cards with `1px` slate hairlines (`#E5E7EB`), Deep Alpine Pine (`#1F5E4B`), and tabular monospace telemetry (`JetBrains Mono`) paired with `Instrument Sans` and `Plus Jakarta Sans`. Includes an optional dark mode toggle.
- **Pluggable Health Data Ingestion:** Connects to the official **Garmin Connect Personal API** (read-only JWT bearer exchange + native Rust FIT ZIP parsing) behind a modular `HealthDataProvider` trait, keeping future adapters (`python-garminconnect`, Intervals.icu, Strava, Apple Health, Wahoo, Oura) interface-ready.
- **Parallel Plans, Unified Recovery Budget:** Run date-bound goal plans (Half Marathon, Ironman 70.3, VO2 Max block) alongside ongoing base or strength plans. `Primary` vs `Supporting` priorities guide automatic load balancing so fatigue trims `Supporting` volume first.
- **Overtraining Prevention & 1-Click Proposals:** Tracks HRV suppression against 7-day and 30-day baselines, resting HR elevation, sleep debt, Body Battery, and CTL/ATL/TSB/ACWR. Syncs and life events surface a concrete situational brief, a before/after diff card, and **Accept**, **Dismiss**, or **Escalate to AI Coach** controls.
- **Deterministic Benchmarks:** Computes running VDOT/Riegel projections (5K, 10K, Half Marathon, Marathon), cycling FTP/W/kg and power curves, and swimming Critical Swim Speed (CSS) purely in Rust, never hallucinated by an LLM.
- **Three-Layer Intelligence (4-Lane Routing):** Separates deterministic math (`switchback-engine`), millisecond System One triage (**TypeSafe Jev** with fast JSON-mode fallback via **OpenRouter** `deepseek/deepseek-v4.1-flash-1214` or **Gemini** `gemini-3.5-flash-lite`), fast interactive Coach chat (**OpenRouter** `deepseek/deepseek-v4.1-flash-1214`, falling back to `gemini-helium`), and deep planning / schedule-adjustment escalation (**Gemini 4 Helium** `gemini-helium` direct or `google/gemini-helium` via OpenRouter) with SSE streaming, scoped tool calls, and safe YouTube search deep links.
- **Strict Tenant Isolation & Privacy:** Firebase Auth (Google Sign-In) gated by an email allowlist, per-user `/users/{uid}/...` Firestore isolation with client SDK access denied globally, and AES-256-GCM envelope encryption for BYOK keys.

---

## System Architecture

```mermaid
flowchart TB
    subgraph Client["Frontend (Firebase Hosting - Free CDN)"]
        Vue["Vue 3 + Vite + TypeScript + Tailwind + Pinia"]
        OTelWeb["W3C traceparent + Frontend Telemetry"]
        Vue --> OTelWeb
    end

    subgraph GCP["Google Cloud Platform ($0 idle, $50 Native Spend Caps)"]
        Auth["Firebase Auth (Google Sign-In + Email Allowlist)"]
        Sched["Cloud Scheduler (OIDC JWT - 4am and 8pm default)"]

        subgraph Run["Cloud Run (Rust + Axum, min=0, max=2)"]
            API["REST and SSE API + Rate Limiter"]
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

For full design details, consult [the architecture and product specification](./docs/design-spec.md) and the Architecture Decision Records in [`docs/decisions/`](./docs/decisions/).

---

## Monorepo Structure

Switchback follows a strict vertical-slice (`Context -> Feature -> Layer`) organization with acyclic crate and frontend layer boundaries:

```text
switchback/
├── .agents/                          # Engineering rules, skills, and agent definitions
├── .github/
│   ├── dependabot.yml                # Automated Cargo, npm, GitHub Actions, Docker & Terraform updates
│   └── workflows/                    # ci.yml, deploy.yml (Workload Identity Federation)
├── .qlty/qlty.toml                   # qlty.sh code quality and maintainability config
├── docs/
│   ├── design-spec.md                # Full architecture and product specification
│   └── decisions/                    # Architecture Decision Records (ADRs 0001–0003)
├── apps/
│   ├── backend/                      # Rust + Axum Cargo workspace (Edition 2024, MSRV 1.97)
│   │   ├── Cargo.toml                # Workspace pins, clippy::pedantic, denied unwrap/expect
│   │   ├── Dockerfile                # Multi-stage minimal Rust container
│   │   └── crates/
│   │       ├── switchback-domain/    # Canonical types, Clock trait, domain errors (zero I/O)
│   │       ├── switchback-engine/    # Pure sports science math & FIT ZIP parser (zero I/O)
│   │       ├── switchback-providers/ # trait HealthDataProvider + Garmin Personal API + mocks
│   │       ├── switchback-ai/        # TypeSafe Jev System One + Gemini/OpenRouter LlmProvider + mocks
│   │       └── switchback-server/    # Axum HTTP/SSE, Firestore v1 REST, crypto, auth, 7 slices, tests/
│   │           └── src/features/     # auth, sync, telemetry, readiness, plans, proposals, coach
│   ├── frontend/                     # Vue 3 + Vite + TypeScript + Tailwind v4 + Pinia
│   │   ├── .env.example              # Frontend Vite env template (copy to .env.local)
│   │   └── src/
│   │       ├── styles/tokens.css     # Alpine editorial @theme tokens
│   │       ├── components/           # ui/ primitives and layout/ shell
│   │       ├── composables/          # useTrace, useAuth, useTheme, useToast
│   │       ├── lib/                  # env.ts (Zod), trace.ts, api-client.ts, format.ts
│   │       ├── views/                # Route entry views
│   │       └── features/             # auth, dashboard, readiness, plans, proposals, activities, coach, settings
│   └── e2e/                          # Isolated Playwright end-to-end test suite
├── infra/                            # Terraform GCP IaC (hashicorp/google ~> 8.0 / v8.12.0)
│   ├── versions.tf                   # Terraform >= 1.10, hashicorp/google ~> 8.0
│   ├── main.tf
│   ├── variables.tf
│   ├── outputs.tf
│   └── modules/
│       ├── artifact-registry/        # Docker repo + keep-last-3 cleanup policy
│       ├── cloud-run/                # Service (min=0, max=2), IAM, Secret Manager bindings
│       ├── firestore/                # Native DB + IAM (roles/datastore.user)
│       ├── scheduler/                # OIDC-authenticated 4am and 8pm cron sync jobs
│       ├── github-wif/               # Keyless Workload Identity Federation for GitHub Actions
│       └── spend-caps/               # Native GCP spend caps + $50 alert budget + enable-spend-caps.sh
├── .env.example                      # Root backend (32 vars) and frontend local/emulator env template
├── docker-compose.yml                # Local Firebase Emulators (Auth :9099 + Firestore :8085) + Jaeger OTLP
├── firebase.json                     # Firebase Hosting rewrites (/api/** -> Cloud Run) + emulator ports
├── firestore.rules                   # Fail-closed rules denying all client SDK access in v1
├── firestore.indexes.json            # Composite indexes and unindexed field overrides
├── deny.toml                         # cargo-deny license allowlist and advisory policy
├── lefthook.yml                      # Parallel local pre-commit checks
├── .gitleaks.toml                    # Secret detection rules
├── commitlint.config.cjs             # Conventional Commits policy
└── LICENSE                           # GNU AGPL-3.0
```

---

## Local Quickstart

### Prerequisites

- **Rust:** `1.97+` (`rustfmt`, `clippy`, `cargo-deny`, `cargo-audit`)
- **Node.js & pnpm:** `Node 22+` and `pnpm 10+`
- **Optional (for emulator + tracing stack):** Docker and Docker Compose
- **Environment templates:** Review root [`.env.example`](./.env.example) for all 35 backend variables (and commented Option 2 overrides) and copy [`apps/frontend/.env.example`](./apps/frontend/.env.example) to `apps/frontend/.env.local` to customize Vite settings.

### Option 1: Credential-Free Local Dev Mode (`$0` / In-Memory)

Boot the backend with all I/O swapped for deterministic in-memory and mock adapters. The server seeds realistic multi-week athlete telemetry (`dev-athlete-001`) automatically on startup and binds `PORT=8080`.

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

2. Start the frontend in a second terminal from `apps/frontend` (optionally copy `.env.example` to `.env.local` first):

```bash
cp .env.example .env.local
pnpm install
pnpm dev
```

3. Open `http://localhost:5173`. Vite proxies `/api`, `/health`, and `/ready` to `http://localhost:8080` (`apps/frontend/vite.config.ts`). To run the frontend standalone without the Rust server, pass `VITE_API_MODE=mock pnpm dev`.

> **Fail-Closed Guard:** Setting `DEV_AUTH_BYPASS=true` when `APP_ENV` is `staging` or `production` aborts server startup immediately before binding a port.

### Option 2: Docker Compose Emulators + Jaeger Tracing

`docker-compose.yml` binds every local emulator and Jaeger port to `127.0.0.1`: Firebase Auth Emulator (`127.0.0.1:9099`), Firestore Emulator (`127.0.0.1:8085`, matching `firebase.json` so `switchback-server` keeps `PORT=8080` without port collision), and Jaeger OTLP receiver (`http://127.0.0.1:4318`, UI at `http://127.0.0.1:16686`).

1. Start the emulator and observability stack from the repository root:

```bash
docker compose up -d
```

2. Boot the backend from `apps/backend` targeting Firestore on `127.0.0.1:8085` and Jaeger OTLP on `http://127.0.0.1:4318` (or copy root `.env.example` to `.env` and uncomment the Option 2 block):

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

3. To test real Firebase Auth token verification locally instead of `DEV_AUTH_BYPASS`, set `DEV_AUTH_BYPASS=false`, `FIREBASE_PROJECT_ID=demo-switchback`, `FIREBASE_AUTH_EMULATOR_HOST=127.0.0.1:9099`, and `ALLOWED_EMAILS=athlete@switchback.local` (with `VITE_FIREBASE_PROJECT_ID=demo-switchback` and `VITE_FIREBASE_AUTH_EMULATOR_HOST=127.0.0.1:9099` in `apps/frontend/.env.local`).

---

## Quality & Security Gates

Every pull request runs automated governance checks locally (via `lefthook`) and in GitHub Actions:

| Gate | Tooling | Command / Scope |
| :--- | :--- | :--- |
| **Secrets Detection** | `gitleaks` | `gitleaks detect` (staged diffs pre-commit + full PR history) |
| **Code Quality & Complexity** | `qlty` | `qlty check` (`.qlty/qlty.toml` multi-language maintainability rules) |
| **Rust Format & Lints** | `rustfmt`, `clippy` | `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings` |
| **Rust Unit & Integration Tests** | `cargo test` | `cargo test --workspace` (zero external network calls) |
| **Rust Supply Chain & Licenses** | `cargo-deny`, `cargo-audit` | `cargo deny check` (`deny.toml` AGPL-3.0 compatibility) and `cargo audit` |
| **Frontend Types, Lint & Format** | `vue-tsc`, `eslint`, `prettier` | `pnpm vue-tsc --noEmit`, `pnpm eslint . --max-warnings 0`, `pnpm prettier --check .` |
| **Frontend Tests, Build & Audit** | `vitest`, `vite`, `pnpm audit` | `pnpm vitest run`, `pnpm build`, `pnpm audit --audit-level=high` |
| **Infrastructure & Container** | `terraform`, `tflint`, `trivy` | `terraform fmt -check`, `terraform validate`, `tflint`, `trivy` IaC/image scan |
| **End-to-End Verification** | `playwright` | `pnpm test:e2e` inside `apps/e2e` |
| **Commit Hygiene** | `commitlint` | Conventional Commits enforcement via `commitlint.config.cjs` |

---

## Deployment & Spend-Cap Architecture

Switchback targets `$0/mo` idle cost on GCP and caps active usage with native billing enforcement:

- **Keyless CI/CD:** GitHub Actions authenticates to GCP via Workload Identity Federation (`infra/modules/github-wif`, `GCP_WORKLOAD_IDENTITY_PROVIDER`) with zero exported service account JSON keys. Production deploys on `main` use `GCP_PROD_DEPLOY_SA` (Cloud Run, Artifact Registry, Firebase Hosting, Firestore rules, and indexes via pinned `firebase-tools@16.0.1`), while PR previews use `GCP_PR_PREVIEW_SA` (read-only on production; disabled unless a separate non-production `FIREBASE_PREVIEW_PROJECT_ID` is configured).
- **Serverless Runtime:** Cloud Run runs with `min-instances = 0`, `max-instances = 2`, `256Mi–512Mi` memory, and a `60s` timeout. Artifact Registry keeps only the last `3` container images to stay within the `0.5 GB` permanent free tier.
- **Native GCP Spend Caps (`$50/mo` Ceiling):** `infra/` constrains `hashicorp/google ~> 8.0` (resolving `v8.12.0`), and `infra/modules/spend-caps` provisions compliant `google_billing_budget` resources for **Cloud Run** (`services/152E-C115-5142`) and the **Gemini API** (`services/AEFD-7695-64FA`), paired with a project-wide `$50` alert budget (`50%`, `80%`, `100%`). Because `hashicorp/terraform-provider-google` `v8.12.0` does not yet expose the `spend_cap` block on `google_billing_budget`, run the companion `enable-spend-caps.sh` bootstrap script documented in [`infra/modules/spend-caps/README.md`](./infra/modules/spend-caps/README.md) to enforce `spendCap.inputState = "CONFIGURED"` via the Billing Budgets v1 REST API.

---

## Architecture Decision Records

Major technical trade-offs and external API constraints are documented in [`docs/decisions/`](./docs/decisions/):

- [`0001-garmin-personal-api-and-provider-trait.md`](./docs/decisions/0001-garmin-personal-api-and-provider-trait.md): Official Garmin Connect Personal API token exchange, 23 read-only endpoints, 28/31-day chunking, permissive serde, `fitparser`, and `trait HealthDataProvider`.
- [`0002-three-layer-intelligence-jev-and-llms.md`](./docs/decisions/0002-three-layer-intelligence-jev-and-llms.md): Pure Rust sports science engine, TypeSafe Jev System One (`noul`/`choice`/`score`) with JSON-mode fallback, and `trait LlmProvider` for Gemini/OpenRouter SSE coaching.
- [`0003-gcp-serverless-firestore-and-spend-caps.md`](./docs/decisions/0003-gcp-serverless-firestore-and-spend-caps.md): Cloud Run (`min=0, max=2`), Firebase Auth allowlist, Firestore v1 REST via `reqwest` (`rustls`), AES-256-GCM envelope encryption, and native GCP spend-cap enforcement.

---

## License

Switchback is licensed under the **GNU Affero General Public License v3.0 (AGPL-3.0)**. Read the full license text in [`LICENSE`](./LICENSE).

If you run a modified version of Switchback on a publicly accessible server and allow users to interact with it over a computer network, Section 13 of the AGPL-3.0 requires you to make the Corresponding Source of your modified version available to those users at no charge.
