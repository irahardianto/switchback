//! Typed application configuration loaded once at startup with fail-closed validation.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use rand::RngCore as _;
use url::Url;
use zeroize::Zeroizing;

/// Central registry of all environment variable names read by `switchback-server`.
pub mod env_keys {
    /// Deployment environment: `local`, `staging`, or `production`.
    pub const APP_ENV: &str = "APP_ENV";
    /// Local-only authentication bypass flag (`true` | `false`).
    pub const DEV_AUTH_BYPASS: &str = "DEV_AUTH_BYPASS";
    /// Storage backend mode: `memory` or `firestore`.
    pub const STORAGE_MODE: &str = "STORAGE_MODE";
    /// Health data provider mode: `mock` or `garmin`.
    pub const PROVIDER_MODE: &str = "PROVIDER_MODE";
    /// AI mode: `mock` or `live`.
    pub const AI_MODE: &str = "AI_MODE";
    /// TCP listening port (`1..=65535`).
    pub const PORT: &str = "PORT";
    /// Comma-separated allowlisted user email addresses.
    pub const ALLOWED_EMAILS: &str = "ALLOWED_EMAILS";
    /// GCP project ID (required for Firestore or non-local envs).
    pub const GCP_PROJECT_ID: &str = "GCP_PROJECT_ID";
    /// Local Firestore emulator host (`host:port`).
    pub const FIRESTORE_EMULATOR_HOST: &str = "FIRESTORE_EMULATOR_HOST";
    /// Firebase project ID used for ID token audience/issuer verification.
    pub const FIREBASE_PROJECT_ID: &str = "FIREBASE_PROJECT_ID";
    /// Local Firebase Auth emulator host (`host:port`).
    pub const FIREBASE_AUTH_EMULATOR_HOST: &str = "FIREBASE_AUTH_EMULATOR_HOST";
    /// Expected Google OIDC audience for `/internal/cron/sync`.
    pub const CRON_OIDC_AUDIENCE: &str = "CRON_OIDC_AUDIENCE";
    /// Expected Google OIDC service account email for `/internal/cron/sync`.
    pub const CRON_SERVICE_ACCOUNT_EMAIL: &str = "CRON_SERVICE_ACCOUNT_EMAIL";
    /// Standard base64-encoded 32-byte master KEK for AES-256-GCM envelope encryption.
    pub const MASTER_KEK_BASE64: &str = "MASTER_KEK_BASE64";
    /// Active KEK version identifier (e.g., `kek-v1`).
    pub const MASTER_KEK_ID: &str = "MASTER_KEK_ID";
    /// Optional JSON object mapping historical `kek_id` strings to base64 32-byte KEKs.
    pub const PREVIOUS_KEKS_JSON: &str = "PREVIOUS_KEKS_JSON";
    /// Garmin Personal API base URL.
    pub const GARMIN_BASE_URL: &str = "GARMIN_BASE_URL";
    /// `TypeSafe` Jev System One base URL.
    pub const JEV_BASE_URL: &str = "JEV_BASE_URL";
    /// Google Gemini API base URL.
    pub const GEMINI_BASE_URL: &str = "GEMINI_BASE_URL";
    /// `OpenRouter` API base URL.
    pub const OPENROUTER_BASE_URL: &str = "OPENROUTER_BASE_URL";
    /// Optional server-side fallback `TypeSafe` Jev API key.
    pub const DEFAULT_JEV_API_KEY: &str = "DEFAULT_JEV_API_KEY";
    /// Optional server-side fallback Gemini API key.
    pub const DEFAULT_GEMINI_API_KEY: &str = "DEFAULT_GEMINI_API_KEY";
    /// Optional server-side fallback `OpenRouter` API key.
    pub const DEFAULT_OPENROUTER_API_KEY: &str = "DEFAULT_OPENROUTER_API_KEY";
    /// Optional model override for deep planning and schedule-adjustment turns.
    pub const AI_PLANNING_MODEL: &str = "AI_PLANNING_MODEL";
    /// Optional model override for fast interactive Coach chat turns.
    pub const AI_CHAT_MODEL: &str = "AI_CHAT_MODEL";
    /// Optional model override for JSON-mode System One fallback triage.
    pub const AI_FALLBACK_TRIAGE_MODEL: &str = "AI_FALLBACK_TRIAGE_MODEL";
    /// Optional OpenTelemetry OTLP HTTP endpoint base URL.
    pub const OTEL_EXPORTER_OTLP_ENDPOINT: &str = "OTEL_EXPORTER_OTLP_ENDPOINT";
    /// Comma-separated explicit CORS allowed origins.
    pub const CORS_ALLOWED_ORIGINS: &str = "CORS_ALLOWED_ORIGINS";
    /// Tracing `EnvFilter` directive.
    pub const LOG_LEVEL: &str = "LOG_LEVEL";
    /// Optional log format override (`pretty` | `json`).
    pub const LOG_FORMAT: &str = "LOG_FORMAT";
    /// General API rate limit per minute per user.
    pub const RATE_LIMIT_GENERAL_PER_MIN: &str = "RATE_LIMIT_GENERAL_PER_MIN";
    /// Manual sync rate limit per hour per user.
    pub const RATE_LIMIT_SYNC_PER_HOUR: &str = "RATE_LIMIT_SYNC_PER_HOUR";
    /// Coach SSE stream rate limit per minute per user.
    pub const RATE_LIMIT_COACH_PER_MIN: &str = "RATE_LIMIT_COACH_PER_MIN";
    /// HTTP request timeout in seconds (`5..=55`).
    pub const REQUEST_TIMEOUT_SECS: &str = "REQUEST_TIMEOUT_SECS";
    /// Maximum FIT/ZIP upload size in bytes (`1024..=26214400`).
    pub const MAX_FIT_UPLOAD_BYTES: &str = "MAX_FIT_UPLOAD_BYTES";
}

/// Deployment environment classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEnv {
    /// Local developer workstation or emulator environment.
    Local,
    /// Staging Cloud Run deployment.
    Staging,
    /// Production Cloud Run deployment.
    Production,
}

impl AppEnv {
    /// Returns the lowercase environment string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Staging => "staging",
            Self::Production => "production",
        }
    }

    /// Returns `true` when running in `staging` or `production`.
    #[must_use]
    pub const fn is_deployed(self) -> bool {
        !matches!(self, Self::Local)
    }
}

/// Storage backend selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageMode {
    /// In-memory repository adapters (local/tests only).
    Memory,
    /// Cloud Firestore v1 REST API adapters.
    Firestore,
}

impl StorageMode {
    /// Returns the lowercase mode identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::Firestore => "firestore",
        }
    }
}

/// Health data provider selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderMode {
    /// Deterministic mock health data provider.
    Mock,
    /// Live Garmin Connect Personal API provider.
    Garmin,
}

impl ProviderMode {
    /// Returns the lowercase mode identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mock => "mock",
            Self::Garmin => "garmin",
        }
    }
}

/// AI intelligence layer selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiMode {
    /// Deterministic mock AI layer.
    Mock,
    /// Live `TypeSafe` Jev / Gemini / `OpenRouter` calls.
    Live,
}

impl AiMode {
    /// Returns the lowercase mode identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mock => "mock",
            Self::Live => "live",
        }
    }
}

/// Log output format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    /// Human-readable local console output.
    Pretty,
    /// Single-line GCP Cloud Logging compatible JSON.
    Json,
}

/// Errors produced when loading or validating startup configuration.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    /// An environment variable contained an invalid value or violated a security guard.
    #[error("invalid configuration for {key}: {reason}")]
    Invalid {
        /// Environment variable name.
        key: &'static str,
        /// Safe, non-secret description of the failure.
        reason: String,
    },
}

/// Validated, immutable application configuration.
///
/// Implements a custom [`fmt::Debug`] that redacts cryptographic keys and API tokens.
#[derive(Clone)]
pub struct AppConfig {
    /// Deployment environment.
    pub app_env: AppEnv,
    /// Whether local development auth bypass is active (never true outside `local`).
    pub dev_auth_bypass: bool,
    /// Persistence backend mode.
    pub storage_mode: StorageMode,
    /// Health provider mode.
    pub provider_mode: ProviderMode,
    /// AI mode.
    pub ai_mode: AiMode,
    /// TCP port to bind on `0.0.0.0`.
    pub port: u16,
    /// Lowercased, trimmed allowlisted email addresses.
    pub allowed_emails: BTreeSet<String>,
    /// GCP project identifier.
    pub gcp_project_id: Option<String>,
    /// Firestore emulator `host:port` (disallowed in `production`).
    pub firestore_emulator_host: Option<String>,
    /// Firebase project identifier for ID token validation.
    pub firebase_project_id: Option<String>,
    /// Firebase Auth emulator `host:port` (allowed in `local` only).
    pub firebase_auth_emulator_host: Option<String>,
    /// Expected Google OIDC audience on `/internal/cron/sync`.
    pub cron_oidc_audience: Option<String>,
    /// Expected Google OIDC service account email on `/internal/cron/sync`.
    pub cron_service_account_email: Option<String>,
    /// Master 256-bit KEK for AES-256-GCM envelope encryption (zeroized on drop).
    pub master_kek: Zeroizing<[u8; 32]>,
    /// Active KEK version identifier.
    pub master_kek_id: String,
    /// Optional historical KEKs loaded from `PREVIOUS_KEKS_JSON` for zero-downtime rotation.
    pub previous_keks: BTreeMap<String, Zeroizing<[u8; 32]>>,
    /// `true` when an ephemeral random KEK was generated locally because env var was absent.
    pub used_ephemeral_kek: bool,
    /// Garmin Personal API base URL.
    pub garmin_base_url: Url,
    /// `TypeSafe` Jev base URL.
    pub jev_base_url: Url,
    /// Gemini API base URL.
    pub gemini_base_url: Url,
    /// `OpenRouter` API base URL.
    pub openrouter_base_url: Url,
    /// Optional server-side fallback Jev API key.
    pub default_jev_api_key: Option<Zeroizing<String>>,
    /// Optional server-side fallback Gemini API key.
    pub default_gemini_api_key: Option<Zeroizing<String>>,
    /// Optional server-side fallback `OpenRouter` API key.
    pub default_openrouter_api_key: Option<Zeroizing<String>>,
    /// Optional model override for deep planning and schedule-adjustment turns.
    pub ai_planning_model: Option<String>,
    /// Optional model override for fast interactive Coach chat turns.
    pub ai_chat_model: Option<String>,
    /// Optional model override for JSON-mode System One fallback triage.
    pub ai_fallback_triage_model: Option<String>,
    /// Optional OTLP HTTP exporter endpoint base URL.
    pub otel_exporter_otlp_endpoint: Option<Url>,
    /// Explicit CORS allowed origins (never contains `*`).
    pub cors_allowed_origins: Vec<String>,
    /// Tracing `EnvFilter` directive.
    pub log_level: String,
    /// Log renderer format.
    pub log_format: LogFormat,
    /// General authenticated route limit per minute per `uid`.
    pub rate_limit_general_per_min: u32,
    /// Sync route limit per hour per `uid`.
    pub rate_limit_sync_per_hour: u32,
    /// Coach SSE route limit per minute per `uid`.
    pub rate_limit_coach_per_min: u32,
    /// Global REST HTTP request timeout in seconds (`5..=55`).
    pub request_timeout_secs: u64,
    /// Maximum FIT/ZIP upload size in bytes (`1024..=26_214_400`).
    pub max_fit_upload_bytes: usize,
}

impl fmt::Debug for AppConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppConfig")
            .field("app_env", &self.app_env)
            .field("dev_auth_bypass", &self.dev_auth_bypass)
            .field("storage_mode", &self.storage_mode)
            .field("provider_mode", &self.provider_mode)
            .field("ai_mode", &self.ai_mode)
            .field("port", &self.port)
            .field("allowed_emails_count", &self.allowed_emails.len())
            .field("gcp_project_id", &self.gcp_project_id)
            .field("firestore_emulator_host", &self.firestore_emulator_host)
            .field("firebase_project_id", &self.firebase_project_id)
            .field(
                "firebase_auth_emulator_host",
                &self.firebase_auth_emulator_host,
            )
            .field("cron_oidc_audience", &self.cron_oidc_audience)
            .field(
                "cron_service_account_email",
                &self.cron_service_account_email,
            )
            .field("master_kek", &"[REDACTED]")
            .field("master_kek_id", &self.master_kek_id)
            .field("previous_keks_count", &self.previous_keks.len())
            .field("used_ephemeral_kek", &self.used_ephemeral_kek)
            .field("garmin_base_url", &self.garmin_base_url.as_str())
            .field("jev_base_url", &self.jev_base_url.as_str())
            .field("gemini_base_url", &self.gemini_base_url.as_str())
            .field("openrouter_base_url", &self.openrouter_base_url.as_str())
            .field(
                "default_jev_api_key",
                &self.default_jev_api_key.as_ref().map(|_| "[REDACTED]"),
            )
            .field(
                "default_gemini_api_key",
                &self.default_gemini_api_key.as_ref().map(|_| "[REDACTED]"),
            )
            .field(
                "default_openrouter_api_key",
                &self
                    .default_openrouter_api_key
                    .as_ref()
                    .map(|_| "[REDACTED]"),
            )
            .field("ai_planning_model", &self.ai_planning_model)
            .field("ai_chat_model", &self.ai_chat_model)
            .field("ai_fallback_triage_model", &self.ai_fallback_triage_model)
            .field(
                "otel_exporter_otlp_endpoint",
                &self.otel_exporter_otlp_endpoint.as_ref().map(Url::as_str),
            )
            .field("cors_allowed_origins", &self.cors_allowed_origins)
            .field("log_level", &self.log_level)
            .field("log_format", &self.log_format)
            .field(
                "rate_limit_general_per_min",
                &self.rate_limit_general_per_min,
            )
            .field("rate_limit_sync_per_hour", &self.rate_limit_sync_per_hour)
            .field("rate_limit_coach_per_min", &self.rate_limit_coach_per_min)
            .field("request_timeout_secs", &self.request_timeout_secs)
            .field("max_fit_upload_bytes", &self.max_fit_upload_bytes)
            .finish()
    }
}

impl AppConfig {
    /// Reads configuration from process environment variables and validates all invariants.
    ///
    /// # Errors
    /// Returns [`ConfigError`] if any required variable is missing or fails validation.
    pub fn from_env() -> Result<Self, ConfigError> {
        let mut map = BTreeMap::new();
        for (key, value) in std::env::vars() {
            map.insert(key, value);
        }
        Self::from_map(&map)
    }

    /// Parses and validates configuration from an explicit map (used by unit tests without
    /// mutating global process environment state).
    ///
    /// # Errors
    /// Returns [`ConfigError`] if any required variable is missing or fails validation.
    pub fn from_map(vars: &BTreeMap<String, String>) -> Result<Self, ConfigError> {
        let app_env = parse_app_env(vars)?;
        let dev_auth_bypass = parse_bool(vars, env_keys::DEV_AUTH_BYPASS, false)?;
        let storage_mode = parse_storage_mode(vars, app_env)?;
        let provider_mode = parse_provider_mode(vars, app_env)?;
        let ai_mode = parse_ai_mode(vars, app_env)?;
        let port = parse_u16_range(vars, env_keys::PORT, 8080, 1, u16::MAX)?;
        let allowed_emails = parse_allowed_emails(vars);
        let gcp_project_id = optional_non_empty(vars, env_keys::GCP_PROJECT_ID);
        let firestore_emulator_host = optional_non_empty(vars, env_keys::FIRESTORE_EMULATOR_HOST);
        let firebase_project_id = optional_non_empty(vars, env_keys::FIREBASE_PROJECT_ID);
        let firebase_auth_emulator_host =
            optional_non_empty(vars, env_keys::FIREBASE_AUTH_EMULATOR_HOST);
        let cron_oidc_audience = optional_non_empty(vars, env_keys::CRON_OIDC_AUDIENCE);
        let cron_service_account_email =
            optional_non_empty(vars, env_keys::CRON_SERVICE_ACCOUNT_EMAIL);

        let posture = SecurityPosture {
            app_env,
            dev_auth_bypass,
            storage_mode,
            provider_mode,
            ai_mode,
            allowed_emails: &allowed_emails,
            gcp_project_id: gcp_project_id.as_deref(),
            firestore_emulator_host: firestore_emulator_host.as_deref(),
            firebase_project_id: firebase_project_id.as_deref(),
            firebase_auth_emulator_host: firebase_auth_emulator_host.as_deref(),
            cron_oidc_audience: cron_oidc_audience.as_deref(),
            cron_service_account_email: cron_service_account_email.as_deref(),
        };
        validate_security_posture(&posture)?;

        let (master_kek, used_ephemeral_kek) = parse_master_kek(vars, app_env)?;
        let master_kek_id = optional_non_empty(vars, env_keys::MASTER_KEK_ID)
            .unwrap_or_else(|| "kek-v1".to_owned());
        if switchback_domain::validate_doc_id(&master_kek_id).is_err() {
            return Err(ConfigError::Invalid {
                key: env_keys::MASTER_KEK_ID,
                reason: "must match [A-Za-z0-9_-]{1,128}".to_owned(),
            });
        }
        let previous_keks = parse_previous_keks(vars, &master_kek_id)?;
        let cors_allowed_origins = parse_cors_origins(vars, app_env)?;
        let log_level = optional_non_empty(vars, env_keys::LOG_LEVEL).unwrap_or_else(|| {
            if app_env == AppEnv::Local {
                "debug".to_owned()
            } else {
                "info".to_owned()
            }
        });
        let log_format = parse_log_format(vars, app_env)?;
        let provider_urls = parse_provider_urls(vars, app_env)?;
        let limits = parse_operational_limits(vars)?;

        Ok(Self {
            app_env,
            dev_auth_bypass,
            storage_mode,
            provider_mode,
            ai_mode,
            port,
            allowed_emails,
            gcp_project_id,
            firestore_emulator_host,
            firebase_project_id,
            firebase_auth_emulator_host,
            cron_oidc_audience,
            cron_service_account_email,
            master_kek,
            master_kek_id,
            previous_keks,
            used_ephemeral_kek,
            garmin_base_url: provider_urls.garmin,
            jev_base_url: provider_urls.jev,
            gemini_base_url: provider_urls.gemini,
            openrouter_base_url: provider_urls.openrouter,
            default_jev_api_key: optional_secret(vars, env_keys::DEFAULT_JEV_API_KEY),
            default_gemini_api_key: optional_secret(vars, env_keys::DEFAULT_GEMINI_API_KEY),
            default_openrouter_api_key: optional_secret(vars, env_keys::DEFAULT_OPENROUTER_API_KEY),
            ai_planning_model: parse_optional_model_id(vars, env_keys::AI_PLANNING_MODEL)?,
            ai_chat_model: parse_optional_model_id(vars, env_keys::AI_CHAT_MODEL)?,
            ai_fallback_triage_model: parse_optional_model_id(
                vars,
                env_keys::AI_FALLBACK_TRIAGE_MODEL,
            )?,
            otel_exporter_otlp_endpoint: parse_optional_url(
                vars,
                env_keys::OTEL_EXPORTER_OTLP_ENDPOINT,
                app_env.is_deployed(),
            )?,
            cors_allowed_origins,
            log_level,
            log_format,
            rate_limit_general_per_min: limits.general_per_min,
            rate_limit_sync_per_hour: limits.sync_per_hour,
            rate_limit_coach_per_min: limits.coach_per_min,
            request_timeout_secs: limits.request_timeout_secs,
            max_fit_upload_bytes: limits.max_fit_upload_bytes,
        })
    }

    /// Returns `true` when `POST /api/v1/auth/dev-login` may be mounted.
    #[must_use]
    pub const fn dev_login_enabled(&self) -> bool {
        matches!(self.app_env, AppEnv::Local) && self.dev_auth_bypass
    }
}

fn optional_non_empty(vars: &BTreeMap<String, String>, key: &'static str) -> Option<String> {
    vars.get(key)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn optional_secret(
    vars: &BTreeMap<String, String>,
    key: &'static str,
) -> Option<Zeroizing<String>> {
    optional_non_empty(vars, key).map(Zeroizing::new)
}

fn parse_optional_model_id(
    vars: &BTreeMap<String, String>,
    key: &'static str,
) -> Result<Option<String>, ConfigError> {
    let Some(model) = optional_non_empty(vars, key) else {
        return Ok(None);
    };
    if model.len() > 128
        || model.contains("..")
        || !model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/' | b':'))
    {
        return Err(ConfigError::Invalid {
            key,
            reason: "must be 1..=128 ASCII chars matching [A-Za-z0-9._:/-] without '..'".to_owned(),
        });
    }
    Ok(Some(model))
}

fn parse_app_env(vars: &BTreeMap<String, String>) -> Result<AppEnv, ConfigError> {
    match optional_non_empty(vars, env_keys::APP_ENV)
        .unwrap_or_else(|| "local".to_owned())
        .to_ascii_lowercase()
        .as_str()
    {
        "local" => Ok(AppEnv::Local),
        "staging" => Ok(AppEnv::Staging),
        "production" => Ok(AppEnv::Production),
        other => Err(ConfigError::Invalid {
            key: env_keys::APP_ENV,
            reason: format!("must be 'local', 'staging', or 'production' (got '{other}')"),
        }),
    }
}

fn parse_bool(
    vars: &BTreeMap<String, String>,
    key: &'static str,
    default: bool,
) -> Result<bool, ConfigError> {
    let Some(raw) = optional_non_empty(vars, key) else {
        return Ok(default);
    };
    match raw.to_ascii_lowercase().as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(ConfigError::Invalid {
            key,
            reason: format!("must be 'true' or 'false' (got '{other}')"),
        }),
    }
}

fn parse_storage_mode(
    vars: &BTreeMap<String, String>,
    app_env: AppEnv,
) -> Result<StorageMode, ConfigError> {
    let default = if app_env == AppEnv::Local {
        "memory"
    } else {
        "firestore"
    };
    match optional_non_empty(vars, env_keys::STORAGE_MODE)
        .unwrap_or_else(|| default.to_owned())
        .to_ascii_lowercase()
        .as_str()
    {
        "memory" => Ok(StorageMode::Memory),
        "firestore" => Ok(StorageMode::Firestore),
        other => Err(ConfigError::Invalid {
            key: env_keys::STORAGE_MODE,
            reason: format!("must be 'memory' or 'firestore' (got '{other}')"),
        }),
    }
}

fn parse_provider_mode(
    vars: &BTreeMap<String, String>,
    app_env: AppEnv,
) -> Result<ProviderMode, ConfigError> {
    let default = if app_env == AppEnv::Local {
        "mock"
    } else {
        "garmin"
    };
    match optional_non_empty(vars, env_keys::PROVIDER_MODE)
        .unwrap_or_else(|| default.to_owned())
        .to_ascii_lowercase()
        .as_str()
    {
        "mock" => Ok(ProviderMode::Mock),
        "garmin" => Ok(ProviderMode::Garmin),
        other => Err(ConfigError::Invalid {
            key: env_keys::PROVIDER_MODE,
            reason: format!("must be 'mock' or 'garmin' (got '{other}')"),
        }),
    }
}

fn parse_ai_mode(vars: &BTreeMap<String, String>, app_env: AppEnv) -> Result<AiMode, ConfigError> {
    let default = if app_env == AppEnv::Local {
        "mock"
    } else {
        "live"
    };
    match optional_non_empty(vars, env_keys::AI_MODE)
        .unwrap_or_else(|| default.to_owned())
        .to_ascii_lowercase()
        .as_str()
    {
        "mock" => Ok(AiMode::Mock),
        "live" => Ok(AiMode::Live),
        other => Err(ConfigError::Invalid {
            key: env_keys::AI_MODE,
            reason: format!("must be 'mock' or 'live' (got '{other}')"),
        }),
    }
}

fn parse_log_format(
    vars: &BTreeMap<String, String>,
    app_env: AppEnv,
) -> Result<LogFormat, ConfigError> {
    let default = if app_env == AppEnv::Local {
        LogFormat::Pretty
    } else {
        LogFormat::Json
    };
    let Some(raw) = optional_non_empty(vars, env_keys::LOG_FORMAT) else {
        return Ok(default);
    };
    match raw.to_ascii_lowercase().as_str() {
        "pretty" => Ok(LogFormat::Pretty),
        "json" => Ok(LogFormat::Json),
        other => Err(ConfigError::Invalid {
            key: env_keys::LOG_FORMAT,
            reason: format!("must be 'pretty' or 'json' (got '{other}')"),
        }),
    }
}

fn parse_allowed_emails(vars: &BTreeMap<String, String>) -> BTreeSet<String> {
    optional_non_empty(vars, env_keys::ALLOWED_EMAILS)
        .map(|raw| {
            raw.split(',')
                .map(|entry| entry.trim().to_ascii_lowercase())
                .filter(|entry| !entry.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

struct SecurityPosture<'a> {
    app_env: AppEnv,
    dev_auth_bypass: bool,
    storage_mode: StorageMode,
    provider_mode: ProviderMode,
    ai_mode: AiMode,
    allowed_emails: &'a BTreeSet<String>,
    gcp_project_id: Option<&'a str>,
    firestore_emulator_host: Option<&'a str>,
    firebase_project_id: Option<&'a str>,
    firebase_auth_emulator_host: Option<&'a str>,
    cron_oidc_audience: Option<&'a str>,
    cron_service_account_email: Option<&'a str>,
}

fn validate_security_posture(posture: &SecurityPosture<'_>) -> Result<(), ConfigError> {
    if posture.app_env.is_deployed() && posture.dev_auth_bypass {
        return Err(ConfigError::Invalid {
            key: env_keys::DEV_AUTH_BYPASS,
            reason: "DEV_AUTH_BYPASS=true is strictly forbidden outside APP_ENV=local".to_owned(),
        });
    }
    validate_production_modes(posture)?;
    if posture.app_env.is_deployed() && posture.firebase_auth_emulator_host.is_some() {
        return Err(ConfigError::Invalid {
            key: env_keys::FIREBASE_AUTH_EMULATOR_HOST,
            reason: "Firebase Auth emulator is allowed in APP_ENV=local only".to_owned(),
        });
    }
    if posture.app_env.is_deployed() && posture.firestore_emulator_host.is_some() {
        return Err(ConfigError::Invalid {
            key: env_keys::FIRESTORE_EMULATOR_HOST,
            reason: "FIRESTORE_EMULATOR_HOST is allowed in APP_ENV=local only".to_owned(),
        });
    }
    validate_required_identifiers(posture)
}

fn validate_production_modes(posture: &SecurityPosture<'_>) -> Result<(), ConfigError> {
    if posture.app_env != AppEnv::Production {
        return Ok(());
    }
    if posture.storage_mode == StorageMode::Memory {
        return Err(ConfigError::Invalid {
            key: env_keys::STORAGE_MODE,
            reason: "STORAGE_MODE=memory is forbidden in production".to_owned(),
        });
    }
    if posture.provider_mode == ProviderMode::Mock {
        return Err(ConfigError::Invalid {
            key: env_keys::PROVIDER_MODE,
            reason: "PROVIDER_MODE=mock is forbidden in production".to_owned(),
        });
    }
    if posture.ai_mode == AiMode::Mock {
        return Err(ConfigError::Invalid {
            key: env_keys::AI_MODE,
            reason: "AI_MODE=mock is forbidden in production".to_owned(),
        });
    }
    Ok(())
}

fn validate_required_identifiers(posture: &SecurityPosture<'_>) -> Result<(), ConfigError> {
    if posture.app_env.is_deployed() && posture.allowed_emails.is_empty() {
        return Err(ConfigError::Invalid {
            key: env_keys::ALLOWED_EMAILS,
            reason: "must contain at least one email outside APP_ENV=local".to_owned(),
        });
    }
    if (posture.app_env.is_deployed() || posture.storage_mode == StorageMode::Firestore)
        && posture.gcp_project_id.is_none()
    {
        return Err(ConfigError::Invalid {
            key: env_keys::GCP_PROJECT_ID,
            reason: "required when STORAGE_MODE=firestore or outside APP_ENV=local".to_owned(),
        });
    }
    if !posture.dev_auth_bypass && posture.firebase_project_id.is_none() {
        return Err(ConfigError::Invalid {
            key: env_keys::FIREBASE_PROJECT_ID,
            reason: "required when DEV_AUTH_BYPASS=false".to_owned(),
        });
    }
    if posture.app_env.is_deployed() && posture.cron_oidc_audience.is_none() {
        return Err(ConfigError::Invalid {
            key: env_keys::CRON_OIDC_AUDIENCE,
            reason: "required outside APP_ENV=local".to_owned(),
        });
    }
    if posture.app_env.is_deployed() && posture.cron_service_account_email.is_none() {
        return Err(ConfigError::Invalid {
            key: env_keys::CRON_SERVICE_ACCOUNT_EMAIL,
            reason: "required outside APP_ENV=local".to_owned(),
        });
    }
    Ok(())
}

fn parse_master_kek(
    vars: &BTreeMap<String, String>,
    app_env: AppEnv,
) -> Result<(Zeroizing<[u8; 32]>, bool), ConfigError> {
    let Some(raw) = optional_secret(vars, env_keys::MASTER_KEK_BASE64) else {
        if app_env.is_deployed() {
            return Err(ConfigError::Invalid {
                key: env_keys::MASTER_KEK_BASE64,
                reason: "required outside APP_ENV=local".to_owned(),
            });
        }
        let mut ephemeral = Zeroizing::new([0u8; 32]);
        rand::rng().fill_bytes(ephemeral.as_mut());
        return Ok((ephemeral, true));
    };

    let decoded = Zeroizing::new(BASE64_STANDARD.decode(raw.as_bytes()).map_err(|_| {
        ConfigError::Invalid {
            key: env_keys::MASTER_KEK_BASE64,
            reason: "must be valid standard RFC 4648 base64".to_owned(),
        }
    })?);
    let key: [u8; 32] = decoded
        .as_slice()
        .try_into()
        .map_err(|_| ConfigError::Invalid {
            key: env_keys::MASTER_KEK_BASE64,
            reason: "decoded key must be exactly 32 bytes (256 bits)".to_owned(),
        })?;
    Ok((Zeroizing::new(key), false))
}

fn parse_previous_keks(
    vars: &BTreeMap<String, String>,
    active_kek_id: &str,
) -> Result<BTreeMap<String, Zeroizing<[u8; 32]>>, ConfigError> {
    let Some(raw) = optional_secret(vars, env_keys::PREVIOUS_KEKS_JSON) else {
        return Ok(BTreeMap::new());
    };
    let parsed: BTreeMap<String, String> =
        serde_json::from_str(raw.as_str()).map_err(|_| ConfigError::Invalid {
            key: env_keys::PREVIOUS_KEKS_JSON,
            reason: "must be a valid JSON object mapping kek_id to base64 key".to_owned(),
        })?;
    let mut ring = BTreeMap::new();
    for (raw_id, raw_b64) in parsed {
        let kek_id = raw_id.trim();
        if switchback_domain::validate_doc_id(kek_id).is_err() {
            return Err(ConfigError::Invalid {
                key: env_keys::PREVIOUS_KEKS_JSON,
                reason: "every kek_id must match [A-Za-z0-9_-]{1,128}".to_owned(),
            });
        }
        if kek_id == active_kek_id {
            return Err(ConfigError::Invalid {
                key: env_keys::PREVIOUS_KEKS_JSON,
                reason: "must not duplicate MASTER_KEK_ID".to_owned(),
            });
        }
        let secret_b64 = Zeroizing::new(raw_b64);
        let decoded = Zeroizing::new(
            BASE64_STANDARD
                .decode(secret_b64.trim().as_bytes())
                .map_err(|_| ConfigError::Invalid {
                    key: env_keys::PREVIOUS_KEKS_JSON,
                    reason: format!("key '{kek_id}' must be valid standard RFC 4648 base64"),
                })?,
        );
        let key: [u8; 32] = decoded
            .as_slice()
            .try_into()
            .map_err(|_| ConfigError::Invalid {
                key: env_keys::PREVIOUS_KEKS_JSON,
                reason: format!("key '{kek_id}' must decode to exactly 32 bytes (256 bits)"),
            })?;
        ring.insert(kek_id.to_owned(), Zeroizing::new(key));
    }
    Ok(ring)
}

fn parse_cors_origins(
    vars: &BTreeMap<String, String>,
    app_env: AppEnv,
) -> Result<Vec<String>, ConfigError> {
    let raw = optional_non_empty(vars, env_keys::CORS_ALLOWED_ORIGINS).unwrap_or_else(|| {
        if app_env == AppEnv::Local {
            "http://localhost:5173,http://127.0.0.1:5173".to_owned()
        } else {
            String::new()
        }
    });
    if raw.is_empty() {
        return Ok(Vec::new());
    }

    let mut origins = Vec::new();
    for part in raw.split(',') {
        let origin = part.trim();
        if origin.is_empty() {
            continue;
        }
        if origin == "*" {
            return Err(ConfigError::Invalid {
                key: env_keys::CORS_ALLOWED_ORIGINS,
                reason: "wildcard '*' origin is forbidden with credentials".to_owned(),
            });
        }
        let parsed = Url::parse(origin).map_err(|_| ConfigError::Invalid {
            key: env_keys::CORS_ALLOWED_ORIGINS,
            reason: format!("invalid origin URL '{origin}'"),
        })?;
        validate_cors_origin(origin, &parsed, app_env)?;
        origins.push(origin.to_owned());
    }
    Ok(origins)
}

fn validate_cors_origin(origin: &str, parsed: &Url, app_env: AppEnv) -> Result<(), ConfigError> {
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(ConfigError::Invalid {
            key: env_keys::CORS_ALLOWED_ORIGINS,
            reason: format!("origin must use http or https scheme: '{origin}'"),
        });
    }
    if !parsed.has_host() {
        return Err(ConfigError::Invalid {
            key: env_keys::CORS_ALLOWED_ORIGINS,
            reason: format!("origin must include a host: '{origin}'"),
        });
    }
    if app_env.is_deployed() {
        if parsed.scheme() != "https" {
            return Err(ConfigError::Invalid {
                key: env_keys::CORS_ALLOWED_ORIGINS,
                reason: format!("origin must use https scheme outside APP_ENV=local: '{origin}'"),
            });
        }
        if !parsed.username().is_empty() || parsed.password().is_some() {
            return Err(ConfigError::Invalid {
                key: env_keys::CORS_ALLOWED_ORIGINS,
                reason: format!("origin must not contain userinfo: '{origin}'"),
            });
        }
        if !matches!(parsed.path(), "" | "/") {
            return Err(ConfigError::Invalid {
                key: env_keys::CORS_ALLOWED_ORIGINS,
                reason: format!("origin must not contain a path: '{origin}'"),
            });
        }
        if parsed.query().is_some() || parsed.fragment().is_some() {
            return Err(ConfigError::Invalid {
                key: env_keys::CORS_ALLOWED_ORIGINS,
                reason: format!("origin must not contain query or fragment: '{origin}'"),
            });
        }
    }
    Ok(())
}

struct ProviderUrls {
    garmin: Url,
    jev: Url,
    gemini: Url,
    openrouter: Url,
}

struct OperationalLimits {
    general_per_min: u32,
    sync_per_hour: u32,
    coach_per_min: u32,
    request_timeout_secs: u64,
    max_fit_upload_bytes: usize,
}

fn parse_provider_urls(
    vars: &BTreeMap<String, String>,
    app_env: AppEnv,
) -> Result<ProviderUrls, ConfigError> {
    Ok(ProviderUrls {
        garmin: parse_provider_url(
            vars,
            env_keys::GARMIN_BASE_URL,
            "https://personal.connectapi.garmin.com",
            app_env,
        )?,
        jev: parse_provider_url(
            vars,
            env_keys::JEV_BASE_URL,
            "https://api.typesafe.ai",
            app_env,
        )?,
        gemini: parse_provider_url(
            vars,
            env_keys::GEMINI_BASE_URL,
            "https://generativelanguage.googleapis.com",
            app_env,
        )?,
        openrouter: parse_provider_url(
            vars,
            env_keys::OPENROUTER_BASE_URL,
            "https://openrouter.ai/api",
            app_env,
        )?,
    })
}

fn parse_operational_limits(
    vars: &BTreeMap<String, String>,
) -> Result<OperationalLimits, ConfigError> {
    Ok(OperationalLimits {
        general_per_min: parse_u32_min(vars, env_keys::RATE_LIMIT_GENERAL_PER_MIN, 120, 1)?,
        sync_per_hour: parse_u32_min(vars, env_keys::RATE_LIMIT_SYNC_PER_HOUR, 12, 1)?,
        coach_per_min: parse_u32_min(vars, env_keys::RATE_LIMIT_COACH_PER_MIN, 20, 1)?,
        request_timeout_secs: parse_u64_range(vars, env_keys::REQUEST_TIMEOUT_SECS, 45, 5, 55)?,
        max_fit_upload_bytes: parse_usize_range(
            vars,
            env_keys::MAX_FIT_UPLOAD_BYTES,
            10_485_760,
            1024,
            26_214_400,
        )?,
    })
}

fn parse_provider_url(
    vars: &BTreeMap<String, String>,
    key: &'static str,
    default: &str,
    app_env: AppEnv,
) -> Result<Url, ConfigError> {
    let raw = optional_non_empty(vars, key).unwrap_or_else(|| default.to_owned());
    let parsed = Url::parse(&raw).map_err(|_| ConfigError::Invalid {
        key,
        reason: "must be a valid URL".to_owned(),
    })?;
    match parsed.scheme() {
        "https" => Ok(parsed),
        "http" if app_env == AppEnv::Local && is_loopback_host(&parsed) => Ok(parsed),
        "http" => Err(ConfigError::Invalid {
            key,
            reason: "must use https:// outside local loopback testing".to_owned(),
        }),
        other => Err(ConfigError::Invalid {
            key,
            reason: format!("unsupported URL scheme '{other}'"),
        }),
    }
}

fn parse_optional_url(
    vars: &BTreeMap<String, String>,
    key: &'static str,
    require_https: bool,
) -> Result<Option<Url>, ConfigError> {
    let Some(raw) = optional_non_empty(vars, key) else {
        return Ok(None);
    };
    let parsed = Url::parse(&raw).map_err(|_| ConfigError::Invalid {
        key,
        reason: "must be a valid URL".to_owned(),
    })?;
    if require_https && parsed.scheme() != "https" {
        return Err(ConfigError::Invalid {
            key,
            reason: "must use https://".to_owned(),
        });
    }
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(ConfigError::Invalid {
            key,
            reason: "must use http:// or https://".to_owned(),
        });
    }
    Ok(Some(parsed))
}

fn is_loopback_host(url: &Url) -> bool {
    matches!(
        url.host_str(),
        Some("localhost" | "127.0.0.1" | "::1" | "[::1]")
    )
}

fn parse_u16_range(
    vars: &BTreeMap<String, String>,
    key: &'static str,
    default: u16,
    min: u16,
    max: u16,
) -> Result<u16, ConfigError> {
    let Some(raw) = optional_non_empty(vars, key) else {
        return Ok(default);
    };
    let value = raw.parse::<u16>().map_err(|_| ConfigError::Invalid {
        key,
        reason: format!("must be an integer between {min} and {max}"),
    })?;
    if value < min || value > max {
        return Err(ConfigError::Invalid {
            key,
            reason: format!("must be between {min} and {max}"),
        });
    }
    Ok(value)
}

fn parse_u32_min(
    vars: &BTreeMap<String, String>,
    key: &'static str,
    default: u32,
    min: u32,
) -> Result<u32, ConfigError> {
    let Some(raw) = optional_non_empty(vars, key) else {
        return Ok(default);
    };
    let value = raw.parse::<u32>().map_err(|_| ConfigError::Invalid {
        key,
        reason: format!("must be an integer >= {min}"),
    })?;
    if value < min {
        return Err(ConfigError::Invalid {
            key,
            reason: format!("must be >= {min}"),
        });
    }
    Ok(value)
}

fn parse_u64_range(
    vars: &BTreeMap<String, String>,
    key: &'static str,
    default: u64,
    min: u64,
    max: u64,
) -> Result<u64, ConfigError> {
    let Some(raw) = optional_non_empty(vars, key) else {
        return Ok(default);
    };
    let value = raw.parse::<u64>().map_err(|_| ConfigError::Invalid {
        key,
        reason: format!("must be an integer between {min} and {max}"),
    })?;
    if value < min || value > max {
        return Err(ConfigError::Invalid {
            key,
            reason: format!("must be between {min} and {max}"),
        });
    }
    Ok(value)
}

fn parse_usize_range(
    vars: &BTreeMap<String, String>,
    key: &'static str,
    default: usize,
    min: usize,
    max: usize,
) -> Result<usize, ConfigError> {
    let Some(raw) = optional_non_empty(vars, key) else {
        return Ok(default);
    };
    let value = raw.parse::<usize>().map_err(|_| ConfigError::Invalid {
        key,
        reason: format!("must be an integer between {min} and {max}"),
    })?;
    if value < min || value > max {
        return Err(ConfigError::Invalid {
            key,
            reason: format!("must be between {min} and {max}"),
        });
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prod_base_map() -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        map.insert(env_keys::APP_ENV.to_owned(), "production".to_owned());
        map.insert(env_keys::DEV_AUTH_BYPASS.to_owned(), "false".to_owned());
        map.insert(env_keys::STORAGE_MODE.to_owned(), "firestore".to_owned());
        map.insert(env_keys::PROVIDER_MODE.to_owned(), "garmin".to_owned());
        map.insert(env_keys::AI_MODE.to_owned(), "live".to_owned());
        map.insert(
            env_keys::ALLOWED_EMAILS.to_owned(),
            "Owner@Example.com".to_owned(),
        );
        map.insert(
            env_keys::GCP_PROJECT_ID.to_owned(),
            "switchback-prod".to_owned(),
        );
        map.insert(
            env_keys::FIREBASE_PROJECT_ID.to_owned(),
            "switchback-prod".to_owned(),
        );
        map.insert(
            env_keys::CRON_OIDC_AUDIENCE.to_owned(),
            "https://api.switchback.example/internal/cron/sync".to_owned(),
        );
        map.insert(
            env_keys::CRON_SERVICE_ACCOUNT_EMAIL.to_owned(),
            "cron@switchback-prod.iam.gserviceaccount.com".to_owned(),
        );
        map.insert(
            env_keys::MASTER_KEK_BASE64.to_owned(),
            BASE64_STANDARD.encode([7u8; 32]),
        );
        map
    }

    #[test]
    fn test_local_defaults_boot_zero_credential_with_ephemeral_kek() {
        let mut map = BTreeMap::new();
        map.insert(env_keys::DEV_AUTH_BYPASS.to_owned(), "true".to_owned());
        let cfg = AppConfig::from_map(&map).unwrap();

        assert_eq!(cfg.app_env, AppEnv::Local);
        assert!(cfg.dev_auth_bypass);
        assert!(cfg.dev_login_enabled());
        assert_eq!(cfg.port, 8080);
        assert!(cfg.used_ephemeral_kek);
        assert_eq!(cfg.storage_mode, StorageMode::Memory);
        assert_eq!(cfg.provider_mode, ProviderMode::Mock);
        assert_eq!(cfg.ai_mode, AiMode::Mock);
    }

    #[test]
    fn test_prod_valid_config_succeeds_and_redacts_secrets_in_debug() {
        let cfg = AppConfig::from_map(&prod_base_map()).unwrap();
        assert_eq!(cfg.app_env, AppEnv::Production);
        assert!(cfg.allowed_emails.contains("owner@example.com"));
        assert!(!cfg.used_ephemeral_kek);
        assert!(!cfg.dev_login_enabled());
        let dbg = format!("{cfg:?}");
        assert!(dbg.contains("[REDACTED]"));
        assert!(!dbg.contains(&BASE64_STANDARD.encode([7u8; 32])));
    }

    #[test]
    fn test_non_local_rejects_dev_auth_bypass() {
        let mut map = prod_base_map();
        map.insert(env_keys::DEV_AUTH_BYPASS.to_owned(), "true".to_owned());
        assert!(matches!(
            AppConfig::from_map(&map),
            Err(ConfigError::Invalid {
                key: env_keys::DEV_AUTH_BYPASS,
                ..
            })
        ));

        map.insert(env_keys::APP_ENV.to_owned(), "staging".to_owned());
        assert!(AppConfig::from_map(&map).is_err());
    }

    #[test]
    fn test_production_rejects_memory_mock_and_emulators() {
        let cases = [
            (env_keys::STORAGE_MODE, "memory"),
            (env_keys::PROVIDER_MODE, "mock"),
            (env_keys::AI_MODE, "mock"),
            (env_keys::FIRESTORE_EMULATOR_HOST, "127.0.0.1:8085"),
            (env_keys::FIREBASE_AUTH_EMULATOR_HOST, "127.0.0.1:9099"),
        ];
        for (key, value) in cases {
            let mut map = prod_base_map();
            map.insert(key.to_owned(), value.to_owned());
            let err = AppConfig::from_map(&map).unwrap_err();
            assert_eq!(
                err,
                ConfigError::Invalid {
                    key,
                    reason: match err.clone() {
                        ConfigError::Invalid { reason, .. } => reason,
                    }
                }
            );
        }
    }

    #[test]
    fn test_staging_rejects_emulators_and_missing_required_vars() {
        let mut map = prod_base_map();
        map.insert(env_keys::APP_ENV.to_owned(), "staging".to_owned());
        for (key, value) in [
            (env_keys::FIREBASE_AUTH_EMULATOR_HOST, "127.0.0.1:9099"),
            (env_keys::FIRESTORE_EMULATOR_HOST, "127.0.0.1:8080"),
        ] {
            let mut emu = map.clone();
            emu.insert(key.to_owned(), value.to_owned());
            assert!(
                matches!(AppConfig::from_map(&emu), Err(ConfigError::Invalid { key: k, .. }) if k == key),
                "expected staging to reject {key}"
            );
        }

        for required in [
            env_keys::ALLOWED_EMAILS,
            env_keys::GCP_PROJECT_ID,
            env_keys::FIREBASE_PROJECT_ID,
            env_keys::CRON_OIDC_AUDIENCE,
            env_keys::CRON_SERVICE_ACCOUNT_EMAIL,
            env_keys::MASTER_KEK_BASE64,
        ] {
            let mut missing = prod_base_map();
            missing.insert(env_keys::APP_ENV.to_owned(), "staging".to_owned());
            missing.remove(required);
            assert!(
                AppConfig::from_map(&missing).is_err(),
                "expected error when {required} missing"
            );
        }
    }

    #[test]
    fn test_master_kek_must_decode_to_32_bytes() {
        let mut map = prod_base_map();
        map.insert(
            env_keys::MASTER_KEK_BASE64.to_owned(),
            BASE64_STANDARD.encode([1u8; 16]),
        );
        assert!(AppConfig::from_map(&map).is_err());

        map.insert(
            env_keys::MASTER_KEK_BASE64.to_owned(),
            "not-valid-base64!!!".to_owned(),
        );
        assert!(AppConfig::from_map(&map).is_err());
    }

    #[test]
    fn test_provider_urls_require_https_in_prod_and_allow_loopback_in_local() {
        let mut prod = prod_base_map();
        prod.insert(
            env_keys::GARMIN_BASE_URL.to_owned(),
            "http://127.0.0.1:9000".to_owned(),
        );
        assert!(AppConfig::from_map(&prod).is_err());

        let mut local = BTreeMap::new();
        local.insert(env_keys::DEV_AUTH_BYPASS.to_owned(), "true".to_owned());
        local.insert(
            env_keys::GARMIN_BASE_URL.to_owned(),
            "http://127.0.0.1:9000".to_owned(),
        );
        assert!(AppConfig::from_map(&local).is_ok());

        local.insert(
            env_keys::GARMIN_BASE_URL.to_owned(),
            "http://example.com".to_owned(),
        );
        assert!(AppConfig::from_map(&local).is_err());
    }

    #[test]
    fn test_cors_rejects_wildcard_and_non_https_or_non_origin_urls_in_deployed_envs() {
        let invalid = [
            "*",
            "http://insecure.example.com",
            "https://user:pass@app.example.com",
            "https://app.example.com/api",
            "https://app.example.com?foo=bar",
            "https://app.example.com#section",
        ];
        for env in ["staging", "production"] {
            for origin in invalid {
                let mut map = prod_base_map();
                map.insert(env_keys::APP_ENV.to_owned(), env.to_owned());
                map.insert(env_keys::CORS_ALLOWED_ORIGINS.to_owned(), origin.to_owned());
                assert!(
                    matches!(
                        AppConfig::from_map(&map),
                        Err(ConfigError::Invalid {
                            key: env_keys::CORS_ALLOWED_ORIGINS,
                            ..
                        })
                    ),
                    "expected {env} to reject CORS origin '{origin}'"
                );
            }
            let mut valid = prod_base_map();
            valid.insert(env_keys::APP_ENV.to_owned(), env.to_owned());
            valid.insert(
                env_keys::CORS_ALLOWED_ORIGINS.to_owned(),
                "https://app.example.com,https://staging.example.com/".to_owned(),
            );
            assert!(AppConfig::from_map(&valid).is_ok());
        }
    }

    #[test]
    fn test_previous_keks_keyring_and_validation() {
        use crate::crypto::{AesGcmEnvelopeCrypto, EnvelopeCrypto as _, InMemoryKeySource};

        let mut base = prod_base_map();
        let old_key_b64 = BASE64_STANDARD.encode([3u8; 32]);
        let new_key_b64 = BASE64_STANDARD.encode([9u8; 32]);

        // Backwards compatible with single MASTER_KEK_BASE64.
        let single_cfg = AppConfig::from_map(&base).unwrap();
        assert_eq!(single_cfg.master_kek_id, "kek-v1");
        assert!(single_cfg.previous_keks.is_empty());

        // Encrypt with old key v1, rotate active key to v2, keep v1 in PREVIOUS_KEKS_JSON.
        let old_crypto = AesGcmEnvelopeCrypto::new(std::sync::Arc::new(InMemoryKeySource::single(
            "kek-v1",
            Zeroizing::new([3u8; 32]),
        )));
        let env = old_crypto
            .encrypt("athlete-1", "gemini", b"rotated-secret")
            .unwrap();

        base.insert(env_keys::MASTER_KEK_ID.to_owned(), "kek-v2".to_owned());
        base.insert(env_keys::MASTER_KEK_BASE64.to_owned(), new_key_b64);
        base.insert(
            env_keys::PREVIOUS_KEKS_JSON.to_owned(),
            format!(r#"{{"kek-v1":"{old_key_b64}"}}"#),
        );
        let rotated_cfg = AppConfig::from_map(&base).unwrap();
        assert_eq!(rotated_cfg.master_kek_id, "kek-v2");
        assert_eq!(rotated_cfg.previous_keks.len(), 1);
        let dbg = format!("{rotated_cfg:?}");
        assert!(dbg.contains("previous_keks_count: 1"));
        assert!(!dbg.contains(&old_key_b64));

        let mut ring = InMemoryKeySource::single(
            rotated_cfg.master_kek_id.clone(),
            rotated_cfg.master_kek.clone(),
        );
        for (id, key) in &rotated_cfg.previous_keks {
            ring.add_key(id.clone(), Zeroizing::new(**key));
        }
        let rotated_crypto = AesGcmEnvelopeCrypto::new(std::sync::Arc::new(ring));
        let decrypted = rotated_crypto.decrypt("athlete-1", "gemini", &env).unwrap();
        assert_eq!(decrypted.as_slice(), b"rotated-secret");

        // Rejects duplicate active kek_id, invalid JSON, invalid kek_id, and wrong length.
        for bad_json in [
            "not-json".to_owned(),
            format!(r#"{{"kek-v2":"{old_key_b64}"}}"#),
            format!(r#"{{"bad:id":"{old_key_b64}"}}"#),
            format!(r#"{{"kek-v1":"{}"}}"#, BASE64_STANDARD.encode([1u8; 16])),
        ] {
            let mut bad = base.clone();
            bad.insert(env_keys::PREVIOUS_KEKS_JSON.to_owned(), bad_json);
            assert!(matches!(
                AppConfig::from_map(&bad),
                Err(ConfigError::Invalid {
                    key: env_keys::PREVIOUS_KEKS_JSON,
                    ..
                })
            ));
        }
    }

    #[test]
    fn test_otlp_endpoint_requires_https_outside_local() {
        let mut prod = prod_base_map();
        prod.insert(
            env_keys::OTEL_EXPORTER_OTLP_ENDPOINT.to_owned(),
            "http://collector.internal:4318".to_owned(),
        );
        assert!(matches!(
            AppConfig::from_map(&prod),
            Err(ConfigError::Invalid {
                key: env_keys::OTEL_EXPORTER_OTLP_ENDPOINT,
                ..
            })
        ));

        prod.insert(
            env_keys::OTEL_EXPORTER_OTLP_ENDPOINT.to_owned(),
            "https://collector.example.com:4318".to_owned(),
        );
        assert!(AppConfig::from_map(&prod).is_ok());

        let mut local = BTreeMap::new();
        local.insert(env_keys::DEV_AUTH_BYPASS.to_owned(), "true".to_owned());
        local.insert(
            env_keys::OTEL_EXPORTER_OTLP_ENDPOINT.to_owned(),
            "http://127.0.0.1:4318".to_owned(),
        );
        assert!(AppConfig::from_map(&local).is_ok());
    }

    #[test]
    fn test_ai_role_model_overrides_parse_and_validate() {
        let mut map = BTreeMap::new();
        map.insert(env_keys::DEV_AUTH_BYPASS.to_owned(), "true".to_owned());
        map.insert(
            env_keys::AI_PLANNING_MODEL.to_owned(),
            "gemini-4-neon".to_owned(),
        );
        map.insert(
            env_keys::AI_CHAT_MODEL.to_owned(),
            "minimax/minimax-m3.1-flash".to_owned(),
        );
        map.insert(
            env_keys::AI_FALLBACK_TRIAGE_MODEL.to_owned(),
            "qwen/qwen4-35b".to_owned(),
        );
        let cfg = AppConfig::from_map(&map).unwrap();
        assert_eq!(cfg.ai_planning_model.as_deref(), Some("gemini-4-neon"));
        assert_eq!(
            cfg.ai_chat_model.as_deref(),
            Some("minimax/minimax-m3.1-flash")
        );
        assert_eq!(
            cfg.ai_fallback_triage_model.as_deref(),
            Some("qwen/qwen4-35b")
        );

        for bad in ["../admin", "bad model", "x".repeat(129).as_str()] {
            let mut invalid = map.clone();
            invalid.insert(env_keys::AI_CHAT_MODEL.to_owned(), bad.to_owned());
            assert!(matches!(
                AppConfig::from_map(&invalid),
                Err(ConfigError::Invalid {
                    key: env_keys::AI_CHAT_MODEL,
                    ..
                })
            ));
        }
    }
}
