# Switchback — Frozen Project Structure & Code Conventions

> **Status:** FROZEN CONTRACT (Design Phase — `DES-ARCH`)  
> **Source of Truth For:** All Rust backend builders (`apps/backend/`), Vue 3 frontend builders (`apps/frontend/`), integration leads, `@reviewer`, and `@security-engineer`.  
> **Companion Contracts:** [`.agentwork/api_contracts.md`](./api_contracts.md) · [`.agentwork/db_contracts.md`](./db_contracts.md) · [`.agentwork/design-ux.md`](./design-ux.md)

---

## 1. Monorepo Architecture & Acyclic Dependency Graphs

### 1.1 Top-Level Layout

```text
switchback/
├── .github/workflows/          # ci.yml, deploy.yml, dependabot.yml
├── .qlty/qlty.toml             # qlty.sh quality rules
├── docs/decisions/             # ADRs (0001, 0002, 0003)
├── infra/                      # Terraform IaC (6 modules + spend-cap script)
├── apps/
│   ├── backend/                # Rust + Axum Cargo Workspace (5 crates)
│   ├── frontend/               # Vue 3 + Vite + TS + Tailwind v4 + Pinia
│   └── e2e/                    # Isolated Playwright E2E test suite
├── docker-compose.yml          # Firebase Emulators + Jaeger OTLP
├── firebase.json               # Hosting rewrites (/api/** -> Cloud Run)
├── firestore.rules             # Fail-closed Firestore security rules
├── firestore.indexes.json      # Composite indexes (owned by db_contracts.md)
├── deny.toml                   # cargo-deny policy
├── lefthook.yml                # Pre-commit hook config
├── .gitleaks.toml              # Secrets scanning config
├── commitlint.config.cjs       # Conventional Commits
└── LICENSE                     # AGPL-3.0
```

### 1.2 Backend Crate Dependency Graph (Strictly Acyclic)

```mermaid
flowchart BT
    domain["switchback-domain\n(Pure types, Clock trait, domain errors — ZERO I/O)"]
    engine["switchback-engine\n(Pure sports science math & FIT parser — ZERO I/O, ZERO async)"]
    providers["switchback-providers\n(trait HealthDataProvider + Garmin REST + Mock)"]
    ai["switchback-ai\n(TypeSafe Jev + Gemini/OpenRouter LlmProvider + Mocks)"]
    server["switchback-server\n(Axum HTTP/SSE, Firestore v1 REST, crypto, auth, 7 slices)"]

    engine --> domain
    providers --> domain
    providers --> engine
    ai --> domain
    server --> domain
    server --> engine
    server --> providers
    server --> ai
```

- **Hard rules:**
  - `switchback-domain` MUST have zero HTTP, DB, TLS, or async runtime dependencies.
  - `switchback-engine` MUST be 100% pure synchronous CPU math + binary FIT parsing (called via `tokio::task::spawn_blocking` inside `switchback-server` for large FIT archives).
  - `switchback-providers` and `switchback-ai` MUST NOT depend on each other or on `axum`/`firestore`.
  - Inside `switchback-server/src/features/`: cross-feature imports go through the peer feature's **public `mod.rs` Service API only** (never `repo.rs`, `firestore_repo.rs`, `mock_repo.rs`, or `handler.rs`). If two features share a type, put it in `switchback-domain`.

### 1.3 Frontend Layer Dependency Graph (Strictly Acyclic)

```mermaid
flowchart BT
    tokens["styles/tokens.css + lib/ + utils/"]
    ui["components/ui/ (Dumb primitives — zero domain logic)"]
    composables["composables/ (Global useTrace, useAuth, useTheme)"]
    feat["features/<name>/ (Vertical slice: types, api, store, components)"]
    layout["components/layout/ (AppShell, nav, Coach drawer frame)"]
    views["views/ (Route glue composing features/*/index.ts)"]
    main["main.ts + router/ (DI wiring via app.provide())"]

    ui --> tokens
    composables --> tokens
    feat --> ui
    feat --> composables
    feat --> tokens
    layout --> ui
    layout --> composables
    views --> feat
    views --> layout
    main --> views
    main --> feat
```

- **Hard rule:** Features MUST import from `components/ui/`, `composables/`, `lib/`, `utils/`, or another feature's public `index.ts` ONLY — never deep-import `features/other/store/...` or `features/other/api/backend.ts`.

---

## 2. Backend Conventions — Rust + Axum (`apps/backend/`)

### 2.1 Edition, MSRV, and Toolchain

- **`edition = "2024"`**, **`rust-version = "1.97"`** (verified local host toolchain: `rustc 1.98.0`, `cargo 1.98.0`).
- **Module style:** `mod.rs` directory layout everywhere (`features/auth/mod.rs`), matching `.agents/skills/rust-idioms/references/project-structure.md`.
- **No C OpenSSL / No `protoc`:** Host and minimal Docker builds have **no `libssl-dev` and no `protoc`**.
  - TLS MUST use **`rustls`** (with `aws-lc-rs`, standard `reqwest 0.13` / `jsonwebtoken 12` default).
  - Persistence uses **Firestore v1 REST API over `reqwest 0.13`** (NOT gRPC `firestore 0.72` / `tonic` / `prost` / `gcloud-sdk`).
  - Call `let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();` once at startup in `main.rs` before constructing HTTP clients so multiple TLS consumers never conflict.
- **No `unsafe` code:** `unsafe_code = "deny"` workspace-wide.
- **Disk safety:** Single shared `apps/backend/Cargo.toml` workspace and `apps/backend/target/`. Do NOT create duplicate workspaces or unnecessary `--release` builds during development.

### 2.2 Workspace Layout & Pinned Dependencies (`apps/backend/Cargo.toml`)

```text
apps/backend/
├── Cargo.toml                  # [workspace] + [workspace.dependencies] + [workspace.lints]
├── Cargo.lock                  # Committed for binary reproducibility
├── clippy.toml                 # allow-unwrap-in-tests = true, allow-expect-in-tests = true
├── rustfmt.toml                # max_width = 100, edition = "2024"
├── Dockerfile                  # Multi-stage minimal distroless/debian-slim Rust image
└── crates/
    ├── switchback-domain/      # Canonical types, Clock trait, ProviderId, Sport, Errors
    ├── switchback-engine/      # CTL/ATL/TSB, ACWR, HRV/RHR baselines, VDOT, FTP, CSS, FIT ZIP
    ├── switchback-providers/   # trait HealthDataProvider + Garmin Personal API + Mock
    ├── switchback-ai/          # Jev System One + Gemini/OpenRouter trait LlmProvider + Mocks
    └── switchback-server/      # Axum binary + lib.rs + 7 vertical feature slices
        ├── src/
        │   ├── main.rs         # Bootstrap, config, OTel, DI wiring, graceful shutdown
        │   ├── lib.rs          # Public AppState & build_router(state) for integration tests
        │   ├── config.rs       # Typed AppConfig + env_keys constants + fail-closed validation
        │   ├── error.rs        # RFC 7807 AppError + IntoResponse + extractor rejection mapper
        │   ├── telemetry.rs    # tracing + GCP Cloud Logging JSON + OTel OTLP (non-blocking)
        │   ├── crypto.rs       # trait EnvelopeCrypto + AesGcmEnvelopeCrypto + zeroize
        │   ├── firestore.rs    # Lightweight Firestore v1 REST client + Value codec + emulator support
        │   ├── middleware.rs   # W3C traceparent, x-correlation-id, 3-point logging, rate limiter, auth extractors
        │   ├── router.rs       # Composes /health, /ready, /internal/cron/sync, /api/v1/* + OpenAPI
        │   ├── seed.rs         # Realistic multi-week athlete seed data (local dev / mock mode)
        │   └── features/
        │       ├── mod.rs
        │       ├── auth/
        │       ├── sync/
        │       ├── telemetry/
        │       ├── readiness/
        │       ├── plans/
        │       ├── proposals/
        │       └── coach/
        └── tests/              # Black-box integration tests (public lib.rs API only)
            ├── common/mod.rs
            ├── auth_and_byok_test.rs
            ├── sync_and_telemetry_test.rs
            ├── plans_and_proposals_test.rs
            └── coach_sse_test.rs
```

#### Pinned Workspace Crate Versions (Verified in `.agentwork/scout-tech.md`)

Use major/minor pins (NEVER `*`, NEVER `=x.y.z`):

```toml
[workspace.dependencies]
axum = { version = "0.8", features = ["macros", "multipart"] }                 # latest verified: 0.8.9 (no "ws" — uses SSE)
tower = "0.5"                                                                   # latest verified: 0.5.3 (dev-dep adds "util")
tower-http = { version = "0.7", features = [
    "trace", "cors", "timeout", "request-id", "limit",
    "compression-gzip", "catch-panic", "sensitive-headers"
] }                                                                             # latest verified: 0.7.1
tokio = { version = "1", features = ["rt-multi-thread", "macros", "signal", "time"] } # latest verified: 1.55.1
serde = { version = "1", features = ["derive"] }                                # latest verified: 1.0.230
serde_json = "1"                                                                # latest verified: 1.0.158
thiserror = "2"                                                                 # latest verified: 2.0.28
anyhow = "1"                                                                    # ONLY in switchback-server binary/glue!
tracing = "0.1"                                                                 # latest verified: 0.1.45
tracing-subscriber = { version = "0.3", features = ["env-filter", "json", "registry"] } # latest verified: 0.3.24
tracing-opentelemetry = "0.34"                                                  # requires opentelemetry ^0.33
opentelemetry = { version = "0.33", features = ["trace", "metrics"] }           # latest verified: 0.33.1
opentelemetry_sdk = { version = "0.33", features = ["rt-tokio", "trace", "metrics"] } # latest verified: 0.33.1
opentelemetry-otlp = { version = "0.33", default-features = false, features = [
    "http-proto", "reqwest-client", "reqwest-rustls", "trace", "metrics"
] }                                                                             # CRITICAL: NO default features!
reqwest = { version = "0.13", default-features = false, features = [
    "json", "stream", "gzip", "rustls"
] }                                                                             # 0.13 renamed rustls-tls -> rustls
fitparser = "0.12"                                                              # latest verified: 0.12.0 (pure Rust)
zip = { version = "9", default-features = false, features = ["deflate"] }       # latest verified: 9.10.1 (deflate only)
aes-gcm = "0.11"                                                                # latest verified: 0.11.1
jsonwebtoken = { version = "12", features = ["aws_lc_rs"] }                    # latest verified: 12.0.0 (explicit backend required)
uuid = { version = "1", features = ["v4", "serde"] }                            # latest verified: 1.30.1
chrono = { version = "0.4", features = ["serde"] }                              # latest verified: 0.4.46
chrono-tz = "0.10"                                                              # latest verified: 0.10.4
utoipa = { version = "6", features = ["axum_extras", "chrono", "uuid"] }        # latest verified: 6.0.0
validator = { version = "0.21", features = ["derive"] }                         # latest verified: 0.21.0
```

> **Supplemental utility crates (pin major version & verify via `cargo deny` + `cargo audit` when adding):** `async-trait`, `base64`, `futures-util`, `hex`, `rand`, `rustls`, `tokio-stream`, `tokio-util` (features `["rt"]`), `url`, `zeroize` (for zeroizing plaintext BYOK keys).  
> **Forbidden crates:** `openssl-sys`, `native-tls`, `prost`, `tonic`, `firestore` (gRPC), `gcloud-sdk`, `log` (use `tracing`), `anyhow` inside library crates (`domain`, `engine`, `providers`, `ai`).  
> **`opentelemetry-otlp` trap:** NEVER enable default features — they include `reqwest-blocking-client`, which panics if dropped inside a Tokio runtime thread.  
> **`async-trait` policy:** Per `rust-idioms`, use native `async fn` in traits when static dispatch suffices; use `#[async_trait]` **only** on traits stored as `Arc<dyn Trait>` inside `AppState` for runtime adapter switching (`STORAGE_MODE`, `PROVIDER_MODE`, `AI_MODE`).

### 2.3 Workspace Lint Configuration (`apps/backend/Cargo.toml` & `clippy.toml`)

```toml
# apps/backend/Cargo.toml
[workspace.lints.rust]
missing_docs = "warn"
unsafe_code = "deny"

[workspace.lints.clippy]
pedantic = { level = "warn", priority = -1 }
unwrap_used = "deny"
expect_used = "deny"
```

```toml
# apps/backend/clippy.toml
allow-unwrap-in-tests = true
allow-expect-in-tests = true
```

- Every workspace member crate MUST declare:
  ```toml
  [lints]
  workspace = true
  ```
- Inline unit test modules (`#[cfg(test)] mod tests`) may additionally place `#[allow(clippy::unwrap_used, clippy::expect_used)]` if needed across older/nested helper functions.
- **Forbidden suppressions in production code:** `too_many_lines`, `cognitive_complexity`, `too_many_arguments`, `type_complexity`, `struct_excessive_bools`, `large_enum_variant`. Decompose functions or introduce parameter structs instead.
- `main.rs` returns `Result<(), anyhow::Error>` (use `?`, not `.expect()`).
- Zero warnings under `cargo clippy --workspace --all-targets -- -D warnings`.
- Every `pub` item carries a `///` doc comment (with `# Errors` on fallible functions).

### 2.4 Core I/O Isolation Traits

1. **`Clock` (`switchback-domain`):**
   ```rust
   /// Time abstraction for deterministic unit testing and user-timezone calculations.
   pub trait Clock: Send + Sync {
       fn now_utc(&self) -> DateTime<Utc>;
       fn today_in_tz(&self, tz: Tz) -> NaiveDate {
           self.now_utc().with_timezone(&tz).date_naive()
       }
   }
   // Implementations: SystemClock (prod), FixedClock (tests/seeded dev)
   ```
2. **`HealthDataProvider` (`switchback-providers`):** `#[async_trait]`, `Arc<dyn HealthDataProvider>` — Garmin Connect Personal API adapter (`base_url` configurable) + `MockHealthDataProvider`.
3. **`SystemOneClient` & `LlmProvider` (`switchback-ai`):** `#[async_trait]`, `Arc<dyn ...>` — TypeSafe Jev client (`POST /v1/systemone`, `model: "jev-latest"`), `LlmProvider` JSON fallback, Gemini adapter, OpenRouter adapter, and deterministic mocks.
4. **`EnvelopeCrypto` (`switchback-server::crypto`):** `AesGcmEnvelopeCrypto` (DEK + KEK AES-256-GCM envelope encryption, `zeroize` plaintext on drop) + test adapter.
5. **`TokenVerifier` (`switchback-server::middleware`):** Trait abstracting Firebase ID token verification (Google SecureToken JWKS) and Cloud Scheduler OIDC verification (`oauth2/v3/certs`), enabling zero-network integration tests.
6. **Per-feature Repository traits (`features/<name>/repo.rs`):** `#[async_trait]`, implemented by `Firestore<Name>Repo` (`firestore_repo.rs`) and `Mock<Name>Repo` (`mock_repo.rs`). All queries accept `uid: &UserId` as the first parameter so cross-user access is structurally impossible.

### 2.5 Standard Vertical Slice Layout & Complete `features/auth/` Reference Skeleton

Every one of the 7 backend feature slices (`auth`, `sync`, `telemetry`, `readiness`, `plans`, `proposals`, `coach`) uses this exact file layout:

```text
apps/backend/crates/switchback-server/src/features/auth/
├── mod.rs              # Public re-exports (AuthService, AuthRepo, DTOs) + pub fn routes() -> Router<Arc<AppState>>
├── models.rs           # snake_case API Request/Response DTOs (Serialize, Deserialize, Validate, ToSchema) + From conversions
├── logic.rs            # Pure rules: allowlist email check, API key validation/masking, IANA TZ & HH:MM validation (NO I/O)
├── error.rs            # #[derive(Debug, thiserror::Error)] pub enum AuthError -> impl From<AuthError> for AppError
├── repo.rs             # #[async_trait] pub trait AuthRepo: Send + Sync { ... }
├── firestore_repo.rs   # FirestoreAuthRepo wrapping Arc<FirestoreClient> (paths from db_contracts.md)
├── mock_repo.rs        # MockAuthRepo wrapping Arc<RwLock<MockAuthState>> (used in STORAGE_MODE=memory & unit tests)
├── service.rs          # AuthService (constructor DI: repo, crypto, clock, config, optional verifier probes)
└── handler.rs          # Thin Axum handlers (AuthUser, ValidatedJson, Path, State -> Result<impl IntoResponse, AppError>) + utoipa::path
```

Reference signatures (`features/auth/`):

```rust
// mod.rs
pub mod error;
pub mod firestore_repo;
pub mod handler;
pub mod logic;
pub mod mock_repo;
pub mod models;
pub mod repo;
pub mod service;

pub use error::AuthError;
pub use repo::AuthRepo;
pub use service::AuthService;

/// Registers `/auth/**` routes (mounted under `/api/v1` in `router.rs`).
pub fn routes(dev_login_enabled: bool) -> Router<Arc<AppState>> { /* ... */ }

// service.rs — constructor DI, zero global singletons
pub struct AuthService {
    repo: Arc<dyn AuthRepo>,
    crypto: Arc<dyn EnvelopeCrypto>,
    clock: Arc<dyn Clock>,
    dev_bypass_enabled: bool,
    firebase_project_id: Option<String>,
}

impl AuthService {
    pub fn new(
        repo: Arc<dyn AuthRepo>,
        crypto: Arc<dyn EnvelopeCrypto>,
        clock: Arc<dyn Clock>,
        dev_bypass_enabled: bool,
        firebase_project_id: Option<String>,
    ) -> Self { /* ... */ }
}

// handler.rs — thin handler, body-consuming extractor LAST
#[utoipa::path(put, path = "/api/v1/auth/api-keys/{provider}", ...)]
pub async fn upsert_api_key(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(provider): Path<String>,
    ValidatedJson(body): ValidatedJson<UpsertApiKeyRequest>,
) -> Result<Json<ApiKeyStatusResponse>, AppError> {
    let status = state.auth_service.upsert_api_key(&user.uid, &provider, body).await?;
    Ok(Json(status))
}
```

- **Pure `logic.rs` rule:** Follow **fetch dependencies → call pure `logic::*` → persist result**. Never call I/O, `Utc::now()`, or `tracing::info!` inside `logic.rs`.
- **Unit tests:** Inline `#[cfg(test)] mod tests` at the bottom of each `.rs` file (`fn test_<fn>_<scenario>_<expected>()`).
- **Integration tests:** Crate-level `apps/backend/crates/switchback-server/tests/*.rs` using `tower::ServiceExt::oneshot` against `switchback_server::build_router(state)` with zero external network calls.

### 2.6 Typed Error Handling (`error.rs` → RFC 7807 `AppError`)

Each feature defines a `thiserror` enum (`AuthError`, `SyncError`, `TelemetryError`, `ReadinessError`, `PlansError`, `ProposalsError`, `CoachError`) converted via `From` into the unified `AppError`:

```rust
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct FieldError {
    pub field: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ProblemDetails {
    #[serde(rename = "type")]
    pub problem_type: String,
    pub title: String,
    pub status: u16,
    pub detail: String,
    pub instance: String,
    pub correlation_id: String,
    pub errors: Vec<FieldError>,
}

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("unauthorized: {0}")]
    Unauthorized(String),
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("payload too large: {0}")]
    PayloadTooLarge(String),
    #[error("unsupported media type: {0}")]
    UnsupportedMediaType(String),
    #[error("validation failed")]
    Validation { detail: String, errors: Vec<FieldError> },
    #[error("rate limited")]
    RateLimited { retry_after_secs: u64 },
    #[error("upstream provider error: {0}")]
    BadGateway(String),
    #[error("service unavailable: {0}")]
    ServiceUnavailable(String),
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}
```

- `IntoResponse` ALWAYS sets `Content-Type: application/problem+json`, reads `correlation_id` and `instance` from request context/middleware (or attaches them in error-normalizing middleware), and for `AppError::Internal` logs the full error chain via `tracing::error!` while returning a generic `"An unexpected internal error occurred."` message to the client.
- Custom `ValidatedJson<T>` extractor maps Axum JSON parse errors → `400 BadRequest` and `validator::Validate` errors → `422 Validation` with structured `errors[]`.

### 2.7 Logging & Observability (3-Point Middleware Mandate)

Every operation entry point logs **Start**, **Success**, and **Failure** via Tower middleware (NOT copy-pasted manually in handlers):

1. **Incoming trace extraction:** Parse W3C `traceparent` if valid (`00-<trace_id>-<span_id>-<flags>`), otherwise generate a new OTel trace context.
2. **Correlation ID:** Read valid `x-correlation-id` header (`<= 64` safe ASCII chars) or generate UUID v4; store in request extensions and echo `x-correlation-id` on every response.
3. **Structured JSON fields (GCP Cloud Logging compatible):**
   - `severity`: `"DEBUG" | "INFO" | "WARNING" | "ERROR"`
   - `message`: concise event string (e.g., `"operation started"`, `"operation succeeded"`, `"operation failed"`)
   - `logging.googleapis.com/trace`: `"projects/{GCP_PROJECT_ID}/traces/{trace_id}"` (when `GCP_PROJECT_ID` is set)
   - `logging.googleapis.com/spanId`: 16-hex span ID
   - `correlationId`: UUID v4
   - `operation`: matched route / job name (e.g., `"POST /api/v1/plans"`, `"cron_sync"`)
   - `durationMs`: integer milliseconds (on success/failure)
   - `userId`: authenticated `uid` (when present; never raw email unless needed and sanitized)
   - `error`: error classification/detail on failure
4. **Local vs non-local format:** Pretty colored console logs in `APP_ENV=local` (or JSON when `LOG_FORMAT=json`); strict single-line JSON in `staging`/`production`.
5. **OTLP exporter:** Enabled **only** when `OTEL_EXPORTER_OTLP_ENDPOINT` is non-empty, using `opentelemetry-otlp` async HTTP client (`http-proto`, `reqwest-client`, `reqwest-rustls`). Export failures warn once/rate-limited and **never** block or fail user requests.
6. **Redaction (non-negotiable):** Apply `tower-http::sensitive_headers` to `authorization`, `cookie`, `x-api-key`. **NEVER** log plaintext API keys, Garmin personal tokens, JWTs, OIDC tokens, KEKs/DEKs, passwords, or request bodies on `/api/v1/auth/api-keys/**`.

### 2.8 Exact `AppState` Struct Shape

```rust
/// Shared immutable application state wrapped in `Arc<AppState>` and injected via Axum `State`.
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub clock: Arc<dyn Clock>,
    pub started_at: Instant,
    pub shutdown: CancellationToken,
    pub rate_limiter: Arc<RateLimiter>,
    pub token_verifier: Arc<dyn TokenVerifier>,
    pub crypto: Arc<dyn EnvelopeCrypto>,
    pub auth_service: Arc<AuthService>,
    pub sync_service: Arc<SyncService>,
    pub telemetry_service: Arc<TelemetryService>,
    pub readiness_service: Arc<ReadinessService>,
    pub plans_service: Arc<PlansService>,
    pub proposals_service: Arc<ProposalsService>,
    pub coach_service: Arc<CoachService>,
    pub readiness_probe: Arc<dyn ReadinessCheck>,
}
```

- All construction and wiring happens exclusively in `main.rs` (for the binary) or test helpers (for `tests/` calling `build_router(state)`).
- Never clone `AppState` fields unnecessarily; wrap `AppState` in `Arc<AppState>`.

### 2.9 Environment Variable Contract (`config.rs`)

Define all variable names as `pub const` inside `mod env_keys` in `config.rs` (zero scattered string literals).

| Env Var | Default | Allowed Values / Format | Prod/Staging Requirement (`APP_ENV != local`) |
| :--- | :--- | :--- | :--- |
| `APP_ENV` | `"local"` | `"local" \| "staging" \| "production"` | Explicit `"staging"` or `"production"` |
| `DEV_AUTH_BYPASS` | `"false"` | `"true" \| "false"` | **FAIL CLOSED:** startup error if `"true"` |
| `STORAGE_MODE` | `"memory"` (local) / `"firestore"` (prod) | `"memory" \| "firestore"` | `"memory"` **rejected** in `production` |
| `PROVIDER_MODE` | `"mock"` (local) / `"garmin"` (prod) | `"mock" \| "garmin"` | `"mock"` **rejected** in `production` |
| `AI_MODE` | `"mock"` (local) / `"live"` (prod) | `"mock" \| "live"` | `"mock"` **rejected** in `production` |
| `PORT` | `"8080"` | `1..=65535` | Cloud Run injects `PORT` |
| `ALLOWED_EMAILS` | `""` | Comma-separated emails (trimmed, lowercased) | **Required non-empty** |
| `GCP_PROJECT_ID` | `None` | GCP project ID | **Required** when `STORAGE_MODE=firestore` or non-local |
| `FIRESTORE_EMULATOR_HOST` | `None` | `host:port` (e.g. `127.0.0.1:8085`) | Allowed in `local` only (warn/reject in `production`) |
| `FIREBASE_PROJECT_ID` | `None` | Firebase project ID | **Required** when `DEV_AUTH_BYPASS=false` |
| `FIREBASE_AUTH_EMULATOR_HOST` | `None` | `host:port` (e.g. `127.0.0.1:9099`) | Allowed in `local` only (**rejected** when `APP_ENV != local`) |
| `CRON_OIDC_AUDIENCE` | `None` | Full Cloud Run URL / audience string | **Required** in non-local |
| `CRON_SERVICE_ACCOUNT_EMAIL` | `None` | Service account email | **Required** in non-local |
| `MASTER_KEK_BASE64` | Ephemeral random (local only, warn) | Standard base64 decoding to **exact 32 bytes** | **Required** in non-local (startup error if missing or wrong length) |
| `GARMIN_BASE_URL` | `"https://personal.connectapi.garmin.com"` | HTTPS URL (HTTP allowed only in `local` for loopback tests) | Must be `https://` in non-local |
| `JEV_BASE_URL` | `"https://api.typesafe.ai"` | HTTPS URL (HTTP loopback in `local` only) | Must be `https://` in non-local |
| `GEMINI_BASE_URL` | `"https://generativelanguage.googleapis.com"` | HTTPS URL (HTTP loopback in `local` only) | Must be `https://` in non-local |
| `OPENROUTER_BASE_URL` | `"https://openrouter.ai/api"` | HTTPS URL (HTTP loopback in `local` only) | Must be `https://` in non-local |
| `DEFAULT_JEV_API_KEY` | `None` | Secret Manager env injection (optional owner fallback) | Optional; never logged |
| `DEFAULT_GEMINI_API_KEY` | `None` | Secret Manager env injection (optional owner fallback) | Optional; never logged |
| `DEFAULT_OPENROUTER_API_KEY` | `None` | Secret Manager env injection (optional owner fallback) | Optional; never logged |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | `None` | OTLP HTTP base URL (e.g. `http://localhost:4318`) | Optional; non-blocking |
| `CORS_ALLOWED_ORIGINS` | `"http://localhost:5173,http://127.0.0.1:5173"` (local) / `""` (prod) | Comma-separated explicit origins | **Never** `*` with credentials |
| `LOG_LEVEL` | `"debug"` (local) / `"info"` (prod) | `EnvFilter` directive | Defaults to `"info"` |
| `RATE_LIMIT_GENERAL_PER_MIN` | `"120"` | Positive integer | Enforced per `uid` |
| `RATE_LIMIT_SYNC_PER_HOUR` | `"12"` | Positive integer | Enforced per `uid` |
| `RATE_LIMIT_COACH_PER_MIN` | `"20"` | Positive integer | Enforced per `uid` |
| `REQUEST_TIMEOUT_SECS` | `"45"` | `5..=55` | Bounded under Cloud Run `60s` |
| `MAX_FIT_UPLOAD_BYTES` | `"10485760"` (10 MiB) | `1024..=26214400` | Enforced on upload route |

- **Zero-credential local Red Team / E2E boot command:**
  `APP_ENV=local DEV_AUTH_BYPASS=true STORAGE_MODE=memory PROVIDER_MODE=mock AI_MODE=mock cargo run -p switchback-server`
- `seed.rs` automatically populates realistic multi-week athlete data (`dev-athlete-001`) when `STORAGE_MODE=memory` and `DEV_AUTH_BYPASS=true`.

---

## 3. Frontend Conventions — Vue 3 + TypeScript + Tailwind v4 (`apps/frontend/`)

### 3.1 Pinned Dependencies (Verified in `.agentwork/scout-tech.md`)

- **Runtime:** `vue ^3.5.48`, `vue-router ^5.7.7`, `pinia ^4.1.1`, `lucide-vue-next ^1.0.0`, `chart.js ^4.6.4`, `vue-chartjs ^5.3.7`, `firebase ^13.5.1`, `zod` (latest `^3`/`^4` compatible with TS strict mode).
- **Build & Tooling:** `vite ^8.4.6`, `@vitejs/plugin-vue ^6.1.2`, `tailwindcss ^4.3.5`, `@tailwindcss/vite ^4.3.5`, `vue-tsc ^3.4.5`, `vitest ^5.1.2`, `@vue/test-utils`, `@pinia/testing`, `jsdom`, `eslint`, `eslint-plugin-vue`, `@typescript-eslint/eslint-plugin`, `prettier`.
- **No `@opentelemetry/sdk-trace-web`:** Use a tiny `src/lib/trace.ts` (~30 LOC via `crypto.getRandomValues`) generating valid W3C `traceparent` headers (`00-<32-hex>-<16-hex>-01`).

### 3.2 Directory Layout (`apps/frontend/src/`)

```text
apps/frontend/
├── package.json                # pnpm scripts: dev, build, type-check, lint, format:check, test, audit
├── tsconfig.json               # Strict TS flags (see §3.4)
├── vite.config.ts              # @vitejs/plugin-vue + @tailwindcss/vite + /api proxy to :8080
├── vitest.config.ts            # environment: 'jsdom', co-located *.spec.ts
├── eslint.config.js            # Flat config: vue3-recommended + typescript-eslint strict
├── index.html                  # Instrument Sans, Plus Jakarta Sans, JetBrains Mono fonts
└── src/
    ├── main.ts                 # Pinia, Router, app.provide(API_KEY, adapter), global errorHandler
    ├── App.vue                 # Root shell hosting <RouterView> (no mode="out-in"!)
    ├── env.d.ts
    ├── styles/
    │   ├── main.css            # @import "tailwindcss"; @import "./tokens.css";
    │   └── tokens.css          # Frozen Switchback Tailwind v4 @theme tokens (owned by DES-UX)
    ├── lib/
    │   ├── env.ts              # Zod-validated import.meta.env (single source of truth)
    │   ├── trace.ts            # W3C traceparent generator (~30 LOC)
    │   ├── api-client.ts       # Centralized fetch + SSE client (auth header, traceparent, RFC 7807 ApiError, timeout)
    │   └── format.ts           # Pure telemetry formatters (pace, watts, HRV, durations, dates)
    ├── components/
    │   ├── ui/                 # Dumb design system primitives (zero domain logic) + *.spec.ts
    │   └── layout/             # AppShell, TopBar, SideNav, MobileBottomNav, CoachDrawer, ErrorBoundary, EmptyState
    ├── composables/            # Global useTrace, useAuth, useTheme, useToast
    ├── router/index.ts         # Route table + auth guard + lazy-loaded views
    ├── views/                  # Thin route entry points composing features/*/index.ts
    │   ├── LoginView.vue
    │   ├── DashboardView.vue
    │   ├── ReadinessView.vue
    │   ├── PlansView.vue
    │   ├── ProposalsView.vue
    │   ├── ActivitiesView.vue
    │   ├── ActivityDetailView.vue
    │   ├── CoachView.vue
    │   └── SettingsView.vue
    └── features/               # 8 Vertical Feature Slices
        ├── auth/
        ├── dashboard/
        ├── readiness/
        ├── plans/
        ├── proposals/
        ├── activities/
        ├── coach/
        └── settings/
```

### 3.3 Standard Vue Feature Slice Layout

```text
features/<name>/
├── components/
│   ├── <Name>Card.vue          # <script setup lang="ts">
│   └── <Name>Card.spec.ts      # Co-located Vitest + @vue/test-utils spec
├── store/
│   ├── <name>.store.ts         # Pinia Setup Store using inject<NameApi>(NAME_API_KEY)
│   └── <name>.store.spec.ts    # Co-located store unit test with fake API
├── api/
│   ├── index.ts                # export interface <Name>Api, export const <NAME>_API_KEY, factory(mode, client)
│   ├── backend.ts              # Production adapter calling ApiClient + Zod parse (snake_case DTOs)
│   └── mock.ts                 # Deterministic seeded mock adapter for VITE_API_MODE=mock & tests
├── composables/                # Optional feature-specific use*.ts
├── types.ts                    # snake_case wire DTO types + Zod schemas matching api_contracts.md
└── index.ts                    # Public exports only (stores, types, key, factory, public components)
```

- **Pinia DI rule (non-negotiable):** Stores MUST obtain their API adapter via `inject<FooApi>(FOO_API_KEY)` — never import `backend.ts` or `fetch` directly inside a store. `main.ts` provides adapters using `createFooApi(env.VITE_API_MODE, apiClient)`.
- **Component rules:**
  - Always `<script setup lang="ts">` (NO Options API).
  - Use `defineProps<T>()`, `defineEmits<T>()`, `defineModel<T>()` (Vue 3.4+), `useTemplateRef<T>()` (Vue 3.5+).
  - Use `storeToRefs()` when destructuring reactive store state.
  - Never combine `v-if` and `v-for` on the same element; always use stable unique `:key` (never array index for mutable lists).
  - Pure derived data uses `computed()`; never put business logic in `<template>`.
  - Never render untrusted HTML via `v-html`. Coach markdown renders safe escaped text/tokens only; YouTube links MUST verify prefix `https://www.youtube.com/results?search_query=` before binding `href`, with `target="_blank" rel="noopener noreferrer"`.

### 3.4 Environment Variables (`src/lib/env.ts`)

| Env Var | Values / Default | Purpose |
| :--- | :--- | :--- |
| `VITE_API_MODE` | `"backend" \| "mock"` (default `"backend"`) | Switches all feature API adapters cleanly between live backend and in-memory mock data. |
| `VITE_API_BASE_URL` | `""` (relative `/api/v1` via Vite proxy / Hosting rewrite) or `"http://localhost:8080"` | Base origin for `ApiClient`. |
| `VITE_FIREBASE_API_KEY` | optional string | Firebase Web SDK config (required only in `firebase` auth mode). |
| `VITE_FIREBASE_AUTH_DOMAIN` | optional string | Firebase Auth domain. |
| `VITE_FIREBASE_PROJECT_ID` | optional string | Firebase project ID. |
| `VITE_FIREBASE_APP_ID` | optional string | Firebase Web App ID. |
| `VITE_FIREBASE_AUTH_EMULATOR_HOST` | optional string | Calls `connectAuthEmulator` in local dev only. |

- Validate `import.meta.env` once via Zod in `src/lib/env.ts`; never scatter `import.meta.env.*` across components or stores.

### 3.5 Tailwind v4 + `tokens.css` & Route Transition Rule

- **CSS-first Tailwind v4:** NO `tailwind.config.js`. `src/styles/main.css` MUST import:
  ```css
  @import "tailwindcss";
  @import "./tokens.css";
  ```
- `src/styles/tokens.css` (owned by `DES-UX` / `SC-0-FE`) defines `@theme` tokens (`#FAF9F6`, `#FFFFFF`, `#E5E7EB`, `#1F5E4B`, `#182026`, `#1F7A5A`, `#C97A16`, `#C2413B`, `Instrument Sans`, `Plus Jakarta Sans`, `JetBrains Mono`) and dark-mode overrides (`[data-theme="dark"]` / `.dark`).
- **Tabular numbers:** Every physiological metric (HRV, pace, power, CTL/ATL/TSB, ACWR, duration, dates in tables) MUST apply `font-mono tabular-nums`.
- **Route `<Transition>` × Tailwind v4 `@layer` safety:** Per `vue-idioms`, NEVER use `mode="out-in"` on `<Transition>` wrapping `<RouterView>`. Use simultaneous transition with `:key="$route.path"` and `!important` on transition active/from/to CSS properties, inside a `position: relative` parent.

### 3.6 TypeScript, ESLint, Prettier & Testing Standards

- **`tsconfig.json` strict flags:** `strict`, `noImplicitAny`, `strictNullChecks`, `strictFunctionTypes`, `strictBindCallApply`, `strictPropertyInitialization`, `noImplicitThis`, `useUnknownInCatchVariables`, `noUnusedLocals`, `noUnusedParameters`, `exactOptionalPropertyTypes`, `noImplicitReturns`, `noFallthroughCasesInSwitch`, `noUncheckedIndexedAccess`, `noImplicitOverride`, `forceConsistentCasingInFileNames`.
- **Type checking:** Always run `vue-tsc --noEmit` (NEVER bare `tsc --noEmit`, which ignores `.vue` templates).
- **ESLint:** Zero warnings (`--max-warnings 0`). Forbidden suppressions: `@typescript-eslint/no-explicit-any`, `@typescript-eslint/no-floating-promises`, `@typescript-eslint/no-unsafe-assignment`, `@typescript-eslint/no-unnecessary-condition`, `complexity`.
- **Exports:** Prefer named exports (avoid `export default`). Use `import type` for type-only imports.
- **Runtime boundary validation:** All backend API responses decoded inside `api/backend.ts` MUST pass Zod schema parsing (`schema.parse(data)`), matching `snake_case` wire contracts in `.agentwork/api_contracts.md`.
- **Tests:** Co-located `*.spec.ts` (AAA pattern, Vitest + `@vue/test-utils` + `createTestingPinia`). E2E specs live strictly in `apps/e2e/`.

---

## 4. Verification Gates (Local Host Reality)

| Domain | Command (MUST pass cleanly) | Host Status (per `scout-env.md`) |
| :--- | :--- | :--- |
| Backend Format | `cargo fmt --check` (in `apps/backend`) | Installed |
| Backend Lint | `cargo clippy --workspace --all-targets -- -D warnings` | Installed |
| Backend Tests | `cargo test --workspace` (zero external network!) | Installed |
| Backend Supply Chain | `cargo deny check` & `cargo audit` | Installed |
| Frontend Types | `pnpm vue-tsc --noEmit` (in `apps/frontend`) | Installed |
| Frontend Lint & Format | `pnpm eslint . --max-warnings 0` & `pnpm prettier --check .` | Installed |
| Frontend Tests & Build | `pnpm vitest run` & `pnpm build` | Installed |
| Frontend Audit | `pnpm audit --audit-level=high` | Installed |
| Terraform | `terraform fmt -check` & `terraform validate` | Installed |
| Secrets & Quality | `gitleaks detect` & `qlty check` | Installed |
| CI-only (not on local host) | `lefthook`, `tflint`, `trivy`, `firebase`, `cargo-watch`, `cargo-cyclonedx` | Config authored; executed in CI |

> **Honesty invariant:** Builders MUST report unavailable local binaries accurately and never fabricate passing output for tools not installed locally.
