---
$schema: "https://raw.githubusercontent.com/irahardianto/awesome-agv/main/.agents/skills/structured-spec/spec-schema.json"
spec_id: "ADR-0001-GARMIN-PERSONAL-API-V1"
title: "Use Official Garmin Connect Personal API Behind a Modular HealthDataProvider Trait"
doc_type: "adr"
status: "accepted"
version: "1.0.0"
owners: ["switchback-architecture"]
created: "2026-12-31"
modified: "2026-12-31"
---

<!-- decision
  id: ADR-0001
  title: Use Official Garmin Connect Personal API Behind a Modular HealthDataProvider Trait
  status: accepted
  context: Switchback v1 needs reliable, passwordless access to Garmin daily wellness and workout telemetry (sleep, HRV, Body Battery, stress, SpO2, VO2 Max, HR zones, activity summaries, and FIT files) without enterprise Garmin Health API approval or storing user Garmin passwords/MFA secrets, while preserving clean extensibility for future fitness ecosystems.
  alternatives: ["Official Garmin Connect Personal API behind trait HealthDataProvider", "Unofficial python-garminconnect / garth password+MFA session scraping", "Garmin Health API (Enterprise partner program) or third-party aggregator proxy"]
  rationale: The official Garmin Personal API lets individual athletes generate a revocable personalApiToken in Garmin Connect without sharing passwords or MFA codes, exposes 23 verified read-only GET endpoints plus FIT ZIP downloads, and parses natively in pure Rust via fitparser 0.12 and zip 9 behind trait HealthDataProvider.
  consequences: Positive: Zero password/MFA storage, official read-only endpoints, pure-Rust FIT parsing, and full mockability via MockHealthDataProvider. Negative: Strictly read-only (no Training Readiness endpoint or two-way workout push to watches), portal-gated Swagger schemas require permissive #[serde(default)] deserialization, and historical backfills must respect 28-day and 31-day chunk limits.
-->

## Context

Switchback's v1 primary ecosystem is Garmin Connect. To power daily readiness scoring, overtraining guardrails, deterministic performance benchmarks, and adaptive training plans, the backend must ingest daily physiological signals (sleep, HRV, resting HR, Body Battery, stress, SpO2, weight, VO2 Max, fitness age, HR zones) alongside activity summaries and raw FIT sensor streams.

Three technical and security constraints shape the ingestion design:

1. **Credential safety:** Storing raw Garmin usernames, passwords, or OAuth1/MFA session cookies increases breach blast radius and breaks frequently when Garmin rotates web login anti-bot checks.
2. **Ecosystem verification (`.agentwork/scout-tech.md` §2):** Garmin's official `garmin/connect-personal-api-python` repository (Apache-2.0) documents the Personal API contract, while Garmin's interactive Swagger documentation (`https://developer.garmin.com/gc-developer-program/personal/swagger-docs/`) is gated behind developer portal authentication and watch capabilities vary across devices.
3. **Pure-Rust backend constraints (`.agentwork/scout-env.md`):** The backend runs as a minimal Rust + Axum service (`switchback-server`) with no Python runtime in production, no `libssl-dev`, and no `protoc`, and requires zero-network unit and integration tests.

## Decision

We adopt the **Official Garmin Connect Personal API** as Switchback's v1 ingestion adapter, abstracted behind an asynchronous Rust trait (`HealthDataProvider` in `switchback-providers`) that normalizes vendor payloads into canonical `switchback-domain` models (`DailyWellness`, `ActivitySummary`, `ActivityStream`, `PhysioZones`, `UserBiometrics`).

Specifically:

1. **Configurable `base_url` via strict region enum:** Users select `"global"` (`https://personal.connectapi.garmin.com`) or `"china"` (`https://personal.connectapi.garmin.cn`) in settings. `GarminClient` accepts a configurable `base_url` for local wiremock/Axum testing while user inputs remain locked to the region enum to prevent SSRF.
2. **Token exchange & in-memory JWT lifecycle:**
   - Users generate a static `personalApiToken` in Garmin Connect Web (`https://connect.garmin.com/app/settings/personalApiToken`) with a selectable expiry (30/90/180/365 days). Switchback stores only this static token envelope-encrypted with AES-256-GCM at `/users/{uid}/secrets/garmin_personal_api`.
   - `GarminClient` exchanges the token via `POST {base_url}/personalapitoken-service/personal-api/personal-api-key/token` with `Authorization: ApiKey <personalApiToken>` and `Accept: */*`.
   - Because the endpoint returns the **raw JWT bearer string as `text/plain`** (not JSON), the client decodes the middle base64url JWT payload segment to extract `exp` (~24h TTL), caches the JWT in memory only (never persisted to Firestore), proactively re-exchanges when `< 3600s` (1 hour) remain before `exp`, and performs a single force-refresh retry on HTTP `401`.
3. **23 verified read-only (`GET`) endpoints & window chunking:**
   - Ingests profile settings, daily sleep & sleep summaries, HRV & HRV summaries, Body Battery, daily stress, daily steps, daily hydration, daily heart rate, SpO2, v2 daily summaries, weight & weight goals, VO2 Max, fitness age, HR zones v2, wellness activities, activity types (cacheable 48h), activity search (`start`, `limit` up to ~50), activity details, activity workouts, and activity FIT ZIP downloads.
   - Enforces max **28-day** chunking for stress and steps endpoints, and max **31-day** chunking for sleep summaries, Body Battery, and hydration endpoints during historical backfills (daily summaries supports up to 365 days).
4. **Defensive payload normalization:**
   - Uses permissive structs with `#[serde(default)]` and `Option<T>` for optional/device-dependent fields.
   - Treats empty `200` or `204 No Content` responses as `None` rather than JSON parse errors.
   - Normalizes unit quirks deterministically: converts Garmin weight from **grams** to kilograms (`grams / 1000.0`), handles both array and `{ activities: [...] }` search shapes, and prefers exact VO2 Max floats from FIT files over rounded summary JSON values.
5. **Pure-Rust binary FIT ZIP parsing:**
   - Downloads `/download-service/files/activity/{activityId}` with `Accept: application/zip, application/x-zip-compressed, application/octet-stream` and parses `.fit` records inside `switchback-engine` using `fitparser 0.12` (MIT) and `zip 9` (`default-features = false, features = ["deflate"]`, MIT) inside `tokio::task::spawn_blocking`.
   - Enforces zip-bomb and path-traversal guards (`10 MiB` compressed upload limit, `25 MiB` uncompressed cap, single `.fit` entry).
6. **I/O isolation & future adapters:**
   - `switchback-providers` exposes `#[async_trait] pub trait HealthDataProvider: Send + Sync` stored as `Arc<dyn HealthDataProvider>` in `AppState`, alongside `MockHealthDataProvider` for `PROVIDER_MODE=mock` and hermetic tests.
   - Future adapters (`python-garminconnect` sidecar/bridge for Training Readiness or workout push, Intervals.icu, Strava, Apple Health, Wahoo, Oura) implement `HealthDataProvider` without touching `switchback-domain`, `switchback-engine`, or `switchback-server` feature logic.

## Alternatives Considered

### Option A: Official Garmin Connect Personal API Behind `trait HealthDataProvider`
- **Pros:** Passwordless `personalApiToken` (no user passwords or MFA secrets handled); official read-only REST endpoints; clean pure-Rust FIT ZIP parsing (`fitparser 0.12` + `zip 9`); zero Python runtime needed in Cloud Run; easy to mock and extend via `HealthDataProvider`.
- **Cons:** Read-only (no structured workout push to watch); excludes Garmin-proprietary Training Readiness metric; Swagger response schemas are portal-gated so structs must be permissive.
- **Effort:** Low-to-medium (all 23 endpoints and auth flow verified from official Garmin Python client source).

### Option B: Unofficial `python-garminconnect` / `garth` Scraping as Primary v1 Adapter
- **Pros:** Exposes Garmin-native Training Readiness and unofficial workout upload endpoints.
- **Cons:** Requires user Garmin username, password, and MFA flow; fragile against Cloudflare/login changes; forces a Python runtime or sidecar into the Rust Cloud Run container, increasing cold-start time, memory usage, and security surface.
- **Effort:** Medium-to-high (plus ongoing operational maintenance when login flows break).

### Option C: Garmin Health API (Enterprise Partner Program) or Aggregator Proxy
- **Pros:** Webhook push notifications and standardized enterprise JSON schemas.
- **Cons:** Requires commercial Garmin business review and approval unsuitable for a personal/invite-only AGPL-3.0 open-source project; third-party aggregators add recurring per-user SaaS fees that break Switchback's `$0` idle cost model.
- **Effort:** High (blocked on external commercial approval).

## Rationale

Option A aligns with Switchback's security, cost, and maintainability mandates. Storing a user-revocable `personalApiToken` wrapped in AES-256-GCM avoids holding Garmin account credentials while supporting official Garmin data access for individual athletes. Computing readiness, Training Load Balance (CTL/ATL/TSB/ACWR), and benchmarks deterministically in `switchback-engine` eliminates dependence on Garmin's proprietary Training Readiness score. Isolating all vendor HTTP quirks behind `trait HealthDataProvider` keeps the rest of the codebase provider-agnostic and allows adding `python-garminconnect`, Intervals.icu, or Strava adapters later without refactoring downstream slices.

## Consequences

### Positive
- Zero storage of Garmin user passwords or MFA tokens; static API keys are envelope-encrypted at rest and short-lived JWTs never touch Firestore.
- Single static Rust Cloud Run binary with pure-Rust FIT parsing (`fitparser 0.12` + `zip 9`, zero C dependencies).
- Full offline testability: `MockHealthDataProvider` and local wiremock/Axum fixtures cover auth exchange, 1h refresh, 401 retry, 28/31-day chunking, and FIT ZIP decoding without outbound network calls.

### Negative
- Two-way workout push to Garmin watches is deferred until a future optional adapter implements write capabilities.
- Permissive `#[serde(default)]` deserialization is required across vendor DTOs because portal-gated Swagger schemas are not publicly mirrored and watch models omit unsupported fields.

### Risks
- **Undocumented vendor field changes:** Mitigated by `#[serde(default)]`, `Option<T>` fields, raw JSON diagnostic logging (scrubbed of tokens), and graceful fallback to FIT file metrics (such as exact VO2 Max).
- **Empty or delayed wellness days:** Mitigated by treating empty `200`/`204` bodies as `None` and enforcing `updateMask.fieldPaths` during partial syncs so evening syncs never overwrite morning sleep or HRV records.

## Related
- Architectural Patterns @architectural-pattern.md
- Security Mandate @security-mandate.md
- [`docs/design-spec.md`](../design-spec.md) (§3 Pluggable Data Ingestion & Sync)
- [`.agentwork/scout-tech.md`](../../.agentwork/scout-tech.md) (§2 Garmin Connect Personal API)
- [`.agentwork/db_contracts.md`](../../.agentwork/db_contracts.md) (§2.2, §2.4, §6.2–6.4)
