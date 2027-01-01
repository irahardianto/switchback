---
$schema: "https://raw.githubusercontent.com/irahardianto/awesome-agv/main/.agents/skills/structured-spec/spec-schema.json"
spec_id: "ADR-0003-GCP-SERVERLESS-FIRESTORE-CAPS-V1"
title: "Use GCP Serverless Stack, Firestore v1 REST via reqwest, AES-256-GCM Envelope Encryption, and Native Spend-Cap Workaround"
doc_type: "adr"
status: "accepted"
version: "1.0.0"
owners: ["switchback-architecture"]
created: "2026-12-31"
modified: "2026-12-31"
---

<!-- decision
  id: ADR-0003
  title: Use GCP Serverless Stack, Firestore v1 REST via reqwest, AES-256-GCM Envelope Encryption, and Native Spend-Cap Workaround
  status: accepted
  context: Switchback requires $0/mo idle hosting for a personal/invite-only endurance platform, strict per-user tenant isolation and allowlist enforcement, zero C OpenSSL or protoc build dependencies in Rust, encrypted BYOK key storage, and a hard $50/mo GCP spend ceiling despite terraform-provider-google v8.12.0 lacking the spend_cap HCL block.
  alternatives: ["Cloud Run (min=0, max=2) + Firebase Auth allowlist + Firestore v1 REST over reqwest (rustls) + compliant google_billing_budget with companion REST spend-cap script", "Cloud Run + gRPC firestore crate (0.72.1 / gcloud-sdk) or Cloud SQL PostgreSQL", "Pub/Sub billing-kill Cloud Function instead of native GCP spend caps"]
  rationale: Cloud Run min=0 with Firebase Hosting achieves $0 idle cost while keeping 100% of data access behind Axum allowlist, rate-limiting, and envelope encryption middleware. Using Firestore v1 REST via reqwest (rustls) eliminates protoc, libssl-dev, tonic, prost, and gcloud-sdk supply-chain weight while maintaining parity with FIRESTORE_EMULATOR_HOST. Provisioning API-compliant google_billing_budget resources paired with an idempotent enable-spend-caps.sh script enforces native Cloud Run and Gemini API spend caps today without blocking Terraform v8.12.0 validation.
  consequences: Positive: $0 idle footprint, small distroless Rust binary without C OpenSSL or protoc, strict server-only Firestore rules, AAD-bound BYOK encryption, and hard native spend caps at $50/mo. Negative: Requires maintaining a ~150-line typed Firestore v1 REST value codec (handling stringified integers and empty array/map quirks) and running the companion enable-spend-caps.sh script after Terraform apply until terraform-provider-google v8.13.0+ ships spend_cap.
-->

## Context

Switchback targets personal and invite-only deployments on Google Cloud Platform with two hard operational goals (`docs/design-spec.md` §7, `.agentwork/scout-env.md`, `.agentwork/scout-tech.md` §3–4, `.agentwork/db_contracts.md`):

1. **Zero idle cost & hard `$50/mo` spend cap:** Compute, database, CDN, and observability must remain at `$0/mo` when idle while guaranteeing runaway traffic or AI loops cannot exceed `$50/mo`.
2. **Minimal Rust build & supply-chain footprint:** The build environment and minimal container images have **no `libssl-dev` and no `protoc`**. Every crate must pass `cargo deny check` (AGPL-3.0-compatible licenses) and `cargo audit`.
3. **Strict multi-tenant & BYOK security:** Firebase Google Sign-In issues a valid `uid` to any Google account by default, so Switchback must enforce an email allowlist, per-user isolation, and encrypted storage for user BYOK keys (`garmin_personal_api`, `typesafe_jev`, `gemini`, `openrouter`).
4. **Terraform provider lag (`.agentwork/scout-tech.md` §4):** Upstream `GoogleCloudPlatform/magic-modules` merged `spendCap` into `Budget.yaml` in December 2026 (`hashicorp/terraform-provider-google#28575` closed `2026-12-11`), while `infra/` constrains `hashicorp/google ~> 8.0` and resolves to `v8.12.0` (`2026-11-17`), which does not yet expose `spend_cap` in `google_billing_budget`.

## Decision

We adopt a serverless GCP architecture centered on **Cloud Run + Firebase Hosting/Auth + Firestore Native v1 REST + AES-256-GCM Envelope Encryption + Native GCP Spend Caps**:

1. **Serverless Compute, Hosting, Keyless WIF CI/CD & Fail-Closed Auth:**
   - **Firebase Hosting** serves the Vue 3 SPA from free CDN and rewrites `/api/**` to Cloud Run. `.github/workflows/deploy.yml` installs pinned `firebase-tools@16.0.1` (`npm install --global --ignore-scripts --no-audit --no-fund firebase-tools@16.0.1`) to deploy Hosting, `firestore.rules`, and `firestore.indexes.json`.
   - **Keyless Workload Identity Federation (`infra/modules/github-wif`):** Splits CI/CD impersonation into two least-privilege service accounts under `GCP_WORKLOAD_IDENTITY_PROVIDER`:
     - `prod_deploy` (`GCP_PROD_DEPLOY_SA`, restricted to `refs/heads/main` and the `production` GitHub environment): holds repo-scoped `roles/artifactregistry.writer`, `roles/run.developer`, runtime-scoped `roles/iam.serviceAccountUser`, `roles/firebasehosting.admin`, `roles/firebaserules.admin`, and `roles/datastore.indexAdmin`.
     - `pr_preview` (`GCP_PR_PREVIEW_SA`, restricted to `pull_request` refs): holds only read-only `roles/firebasehosting.viewer` on the production project (because GCP IAM has no preview-channel-only Hosting write role, preventing untrusted PR branches from overwriting live Hosting or `/api/**` rewrites). `roles/firebasehosting.admin` is granted only when an isolated non-production `pr_preview_project_id` / `FIREBASE_PREVIEW_PROJECT_ID` is configured.
   - **Cloud Run** runs `switchback-server` with `min-instances = 0`, `max-instances = 2`, `256Mi–512Mi` memory, and `60s` request timeout. All sync and AI evaluation runs synchronously within bounded request timeouts (`45s` REST, `55s` Coach SSE) with zero detached `tokio::spawn` background work that Cloud Run throttles after response return.
   - **Artifact Registry** enforces a cleanup policy retaining only the last `3` container images to stay within the `0.5 GB` permanent free tier.
   - **Cloud Scheduler** invokes `POST /internal/cron/sync` (04:00 and 20:00 user-local slots) authenticated via Google OIDC JWT (`https://www.googleapis.com/oauth2/v3/certs`, verified `aud` and `CRON_SERVICE_ACCOUNT_EMAIL`).
   - **Firebase Auth + Email Allowlist:** Axum verifies RS256 ID tokens against Google SecureToken JWKS (`email_verified == true`) and enforces `ALLOWED_EMAILS`. Non-local environments (`APP_ENV != "local"`) fail closed at startup if `ALLOWED_EMAILS` is empty, `MASTER_KEK_BASE64` is missing/not 32 bytes, or `DEV_AUTH_BYPASS=true`.

2. **Firestore Native via Official v1 REST API (`reqwest 0.13` + `rustls`):**
   - Instead of the gRPC `firestore 0.72.1` crate, `switchback-server` accesses `https://firestore.googleapis.com/v1/projects/{project_id}/databases/(default)/documents` (and `http://{FIRESTORE_EMULATOR_HOST}/v1/...` locally) using `reqwest 0.13` (`rustls` with `aws-lc-rs`, zero `protoc` or `openssl-sys`).
   - Authentication uses GCE metadata server access tokens on Cloud Run (`roles/datastore.user` least privilege) and `Authorization: Bearer owner` against the local Firestore Emulator.
   - **Strict API-only security rules (`firestore.rules`):** Globally denies all direct Firebase Client SDK reads and writes (`allow read, write: if false`) in v1 so clients cannot bypass the Axum email allowlist, rate limits, or audit logging.
   - **Storage & free-tier optimization:** All user data lives under `/users/{uid}/...` with columnar chunked `streams/{chunk_NNNN}` (`<= 600` samples/chunk) and `fieldOverrides` exempting `streams.series` and `secrets.*_b64` from indexing to stay within Firestore's permanent free tier (`1 GiB`, `50K` reads/day, `20K` writes/day).
   - **REST codec discipline:** Explicitly handles Firestore v1 JSON quirks (stringified `integerValue`, missing `values`/`fields` keys on empty arrays/maps, finite `doubleValue` guard, mandatory `updateMask.fieldPaths` on partial `PATCH` updates, `currentDocument.updateTime` preconditions on Proposal Accept transactions, and atomic `updateTransforms` increments on `usage_monthly/{YYYY-MM}`).

3. **AES-256-GCM Envelope Encryption for BYOK Keys & Explicit KEK Rotation Ring:**
   - Each write to `/users/{uid}/secrets/{provider}` generates a fresh 256-bit DEK and two 96-bit OS-CSPRNG nonces using `aes-gcm 0.11` (pure Rust).
   - Plaintext secret JSON is encrypted with the DEK, and the DEK is wrapped with `MASTER_KEK_BASE64` injected from GCP Secret Manager.
   - **Explicit version pinning & zero-downtime rotation:** `infra/modules/cloud-run` pins all Secret Manager bindings (`master_kek_secret_version` plus optional `default_jev_key_secret_version`, `default_gemini_key_secret_version`, and `default_openrouter_key_secret_version`) to explicit numeric versions (`^[0-9]+$`, never `"latest"`) so secret mutations cannot silently swap keys under the same `MASTER_KEK_ID`. Zero-downtime KEK rotation mounts retired `{ "<kek_id>": "<base64-kek>" }` entries via `PREVIOUS_KEKS_JSON` while incrementing `MASTER_KEK_ID` and `master_kek_secret_version` before re-wrapping stored envelopes.
   - Both GCM tags bind canonical `aad_version = 1` context (`switchback:dek:v1:{uid}:{provider}:{kek_id}` and `switchback:secret:v1:{uid}:{provider}:{kek_id}`), preventing cross-user or cross-provider ciphertext swapping. Plaintext DEKs and keys are zeroized on drop (`zeroize`) and never returned by API endpoints.

4. **Native GCP Spend Caps + Companion `enable-spend-caps.sh` Lifecycle Workaround:**
   - `infra/modules/spend-caps` (aligned with `infra/versions.tf` and all 6 module `versions.tf` constraints `hashicorp/google ~> 8.0` resolving `v8.12.0`) provisions three Terraform `google_billing_budget` resources:
     - **Cloud Run (`services/152E-C115-5142`)** service-scoped budget (e.g., `$20/mo`).
     - **Gemini API (`services/AEFD-7695-64FA`)** service-scoped budget (e.g., `$30/mo`).
     - **Project-wide `$50/mo` alert budget** (`0.5`, `0.8`, `1.0` thresholds) covering ancillary services (Firestore, Trace, Artifact Registry).
   - Every service-scoped budget satisfies all verified GCP Billing Budgets v1 `spendCap` API constraints: exactly 1 project, exactly 1 eligible service, `EXCLUDE_ALL_CREDITS`, `calendar_period = "MONTH"`, `specified_amount`, exactly 3 `CURRENT_SPEND` rules (`0.5`, `0.8`, `1.0`), `enable_project_level_recipients = true`, `disable_default_iam_recipients = false`, empty `pubsub_topic` / `monitoring_notification_channels`, and `OWNERSHIP_SCOPE_UNSPECIFIED` / `ALL_USERS`.
   - Because `hashicorp/google ~> 8.0` (`v8.12.0`) cannot yet declare `spend_cap` in HCL and the GCP API rejects `PATCH` conversion from a regular budget (`400 FAILED_PRECONDITION`), a companion idempotent script (`infra/modules/spend-caps/enable-spend-caps.sh`) recreates/configures the two service budgets via the Billing Budgets v1 REST API with `"spendCap": { "inputState": "CONFIGURED" }` (and documents lifting `"ENFORCED"` caps via `PATCH ...?updateMask=spendCap.inputState` to `"AWAITING_NEXT_PERIOD"` before deletion). Once `hashicorp/google` `v8.13.0+` ships `spend_cap`, the module migrates cleanly to native HCL `spend_cap { input_state = "CONFIGURED" }`.

## Alternatives Considered

### Option A: Cloud Run + Firestore v1 REST (`reqwest` + `rustls`) + Native Spend Caps with Companion Script
- **Pros:** `$0` idle cost; zero `protoc`/`libssl-dev` build dependencies; small binary and minimal `cargo deny` surface; full `FIRESTORE_EMULATOR_HOST` parity; automatic native billing pause at 100% on Cloud Run and Gemini API without deleting data or requiring Pub/Sub billing-kill functions.
- **Cons:** Requires maintaining a custom ~150-line Firestore v1 REST `Value` codec and running `enable-spend-caps.sh` after Terraform apply until `terraform-provider-google` releases `spend_cap`.
- **Effort:** Medium.

### Option B: Cloud Run + gRPC `firestore 0.72.1` (`gcloud-sdk`) or Cloud SQL PostgreSQL
- **Pros:** `firestore 0.72.1` provides typed Serde serialization and fluent builders out of the box; Cloud SQL offers standard relational SQL.
- **Cons:** `firestore 0.72.1` pulls in `gcloud-sdk` (23 direct dependencies including `tonic`, `prost`, `jiff`, `google-cloud-auth`), requiring `protoc` or bloating compile time and CVE surface; Cloud SQL has no `$0` idle tier (~`$7–$10+/mo` minimum).
- **Effort:** Medium-to-high (and violates `$0` idle or zero-`protoc` constraints).

### Option C: Pub/Sub Billing-Kill Cloud Function Instead of Native GCP Spend Caps
- **Pros:** Supported entirely in `google_billing_budget` HCL today via `pubsub_topic`.
- **Cons:** Billing export/Pub/Sub notifications lag real-time spend, disabling billing on a project risks tearing down project resources and data recovery pain, and native GCP spend caps (`152E-C115-5142`, `AEFD-7695-64FA`) cleanly pause usage at 100% and auto-reset on the 1st of each month.
- **Effort:** Medium, with worse safety and recovery ergonomics.

## Rationale

Option A satisfies every operational, security, and build constraint simultaneously. Reusing `reqwest 0.13` (`rustls`) for Firestore v1 REST eliminates `protoc` and `gcloud-sdk` bloat while keeping database access strictly server-side behind Axum's allowlist, rate limiter, and AAD-bound AES-256-GCM envelope crypto. Provisioning `spendCap`-compliant `google_billing_budget` definitions in Terraform plus `enable-spend-caps.sh` delivers real native GCP spend enforcement immediately while keeping `terraform validate` green on `v8.12.0` and leaving a trivial upgrade path to `v8.13.0+`.

## Consequences

### Positive
- `$0/mo` idle footprint across Firebase Hosting, Firebase Auth, Cloud Run (`min=0`), Firestore Native free tier, and Artifact Registry (`<= 3` images).
- Minimal Rust supply chain and fast CI builds with zero `openssl-sys`, `protoc`, `tonic`, or `prost`.
- Defense-in-depth tenant isolation: Firebase ID token verification + `ALLOWED_EMAILS` allowlist + fail-closed `firestore.rules` + per-user `/users/{uid}/...` paths + AAD-bound AES-256-GCM BYOK encryption.
- Hard native `$50/mo` spend protection on Cloud Run and Gemini API that auto-resets monthly without deleting user data.

### Negative
- Custom Firestore v1 REST codec must carefully handle stringified `integerValue`, empty `arrayValue`/`mapValue` omissions, `updateMask.fieldPaths`, and `ABORTED` retry loops in `firestore.rs`.
- Native GCP spend caps require a first-party Google Cloud billing account (reseller accounts are unsupported) and running `enable-spend-caps.sh` after Terraform apply until `hashicorp/google` `v8.13.0+` is released.

### Risks
- **Firestore codec edge cases (`NaN`, missing `updateMask`, empty arrays):** Mitigated by strict unit tests in `firestore.rs`, `FIRESTORE_EMULATOR_HOST` integration testing, finite-float validation, and mandatory `updateMask.fieldPaths` builders.
- **Enforced spend cap blocking Terraform budget deletion:** Mitigated by documenting the `PATCH ?updateMask=spendCap.inputState` (`AWAITING_NEXT_PERIOD`) lift step in `infra/modules/spend-caps/README.md` and `enable-spend-caps.sh`.

## Related
- Architectural Patterns @architectural-pattern.md
- Security Mandate @security-mandate.md
- Database Design Principles @database-design-principles.md
- [`docs/design-spec.md`](../design-spec.md) (§2, §7)
- [`.agentwork/scout-env.md`](../../.agentwork/scout-env.md)
- [`.agentwork/scout-tech.md`](../../.agentwork/scout-tech.md) (§3–4)
- [`.agentwork/db_contracts.md`](../../.agentwork/db_contracts.md)
- [`.agentwork/project_conventions.md`](../../.agentwork/project_conventions.md) (§2.1, §2.9)
