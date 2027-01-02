variable "project_id" {
  description = "Target GCP project ID where Switchback resources are provisioned."
  type        = string

  validation {
    condition     = can(regex("^[a-z][a-z0-9-]{4,28}[a-z0-9]$", var.project_id))
    error_message = "project_id must be a valid 6-30 character lowercase GCP project ID."
  }
}

variable "region" {
  description = "Primary GCP region for Cloud Run and Artifact Registry (default: asia-southeast1 for Singapore)."
  type        = string
  default     = "asia-southeast1"

  validation {
    condition     = can(regex("^[a-z]+-[a-z0-9]+[0-9]$", var.region))
    error_message = "region must be a valid GCP region identifier (e.g., asia-southeast1)."
  }
}

variable "firestore_location" {
  description = "Cloud Firestore Native database location ID (default: asia-southeast1 for Singapore; also supports nam5, us-central1, etc.)."
  type        = string
  default     = "asia-southeast1"

  validation {
    condition     = length(trimspace(var.firestore_location)) > 0
    error_message = "firestore_location must be non-empty."
  }
}

variable "scheduler_region" {
  description = "Cloud Scheduler region (must be an App Engine / Cloud Scheduler supported region; defaults to var.region when null)."
  type        = string
  default     = null
}

variable "app_name" {
  description = "Resource name prefix for Switchback infrastructure."
  type        = string
  default     = "switchback"

  validation {
    condition     = can(regex("^[a-z][a-z0-9-]{1,20}$", var.app_name))
    error_message = "app_name must match ^[a-z][a-z0-9-]{1,20}$."
  }
}

variable "environment" {
  description = "Deployment environment passed as APP_ENV to the Rust backend (staging or production)."
  type        = string
  default     = "production"

  validation {
    condition     = contains(["staging", "production"], var.environment)
    error_message = "environment must be either 'staging' or 'production' (never 'local' in Cloud Run)."
  }
}

variable "container_image" {
  description = "Initial container image URI for Cloud Run. CI/CD updates revisions via gcloud run deploy after initial bootstrap."
  type        = string
  default     = "us-docker.pkg.dev/cloudrun/container/hello"

  validation {
    condition     = length(trimspace(var.container_image)) > 0
    error_message = "container_image must be non-empty."
  }
}

variable "artifact_registry_keep_count" {
  description = "Number of most recent container image versions to retain in Artifact Registry (protects 0.5 GB free tier)."
  type        = number
  default     = 3

  validation {
    condition     = var.artifact_registry_keep_count >= 1 && var.artifact_registry_keep_count <= 20 && floor(var.artifact_registry_keep_count) == var.artifact_registry_keep_count
    error_message = "artifact_registry_keep_count must be an integer between 1 and 20."
  }
}

variable "allowed_emails" {
  description = "Non-empty allowlist of verified Google Sign-In email addresses permitted to access Switchback."
  type        = list(string)

  validation {
    condition     = length(var.allowed_emails) > 0 && alltrue([for e in var.allowed_emails : can(regex("^[^@\\s]+@[^@\\s]+\\.[^@\\s]+$", trimspace(e)))])
    error_message = "allowed_emails must contain at least one valid email address."
  }
}

variable "firebase_project_id" {
  description = "Firebase project ID used to verify ID tokens (defaults to var.project_id when null)."
  type        = string
  default     = null
}

variable "cors_allowed_origins" {
  description = "Explicit HTTPS origins allowed by Cloud Run CORS policy (e.g., https://<project>.web.app). Wildcards (*) are rejected."
  type        = list(string)
  default     = []

  validation {
    condition     = alltrue([for o in var.cors_allowed_origins : o != "*" && can(regex("^https://", o))])
    error_message = "cors_allowed_origins must use explicit https:// origins and never '*'."
  }
}

variable "cron_oidc_audience" {
  description = "Optional custom OIDC audience for /internal/cron/sync. Defaults to the deterministic Cloud Run v2 URL."
  type        = string
  default     = null
}

variable "cron_target_base_url" {
  description = "Optional custom base URL for Cloud Scheduler HTTP target. Defaults to the deterministic Cloud Run v2 URL."
  type        = string
  default     = null
}

variable "garmin_base_url" {
  description = "Garmin Connect Personal API base URL (https://personal.connectapi.garmin.com or https://personal.connectapi.garmin.cn)."
  type        = string
  default     = "https://personal.connectapi.garmin.com"

  validation {
    condition     = contains(["https://personal.connectapi.garmin.com", "https://personal.connectapi.garmin.cn"], var.garmin_base_url)
    error_message = "garmin_base_url must be one of Garmin's official HTTPS Personal API endpoints."
  }
}

variable "jev_base_url" {
  description = "TypeSafe Jev System One API HTTPS base URL."
  type        = string
  default     = "https://api.typesafe.ai"

  validation {
    condition     = can(regex("^https://", var.jev_base_url))
    error_message = "jev_base_url must use https://."
  }
}

variable "gemini_base_url" {
  description = "Gemini Developer API HTTPS base URL."
  type        = string
  default     = "https://generativelanguage.googleapis.com"

  validation {
    condition     = can(regex("^https://", var.gemini_base_url))
    error_message = "gemini_base_url must use https://."
  }
}

variable "openrouter_base_url" {
  description = "OpenRouter API HTTPS base URL."
  type        = string
  default     = "https://openrouter.ai/api"

  validation {
    condition     = can(regex("^https://", var.openrouter_base_url))
    error_message = "openrouter_base_url must use https://."
  }
}

variable "ai_planning_model" {
  description = "Optional Cloud Run override for AI_PLANNING_MODEL (leave empty to use backend default)."
  type        = string
  default     = ""
}

variable "ai_chat_model" {
  description = "Optional Cloud Run override for AI_CHAT_MODEL (leave empty to use backend default)."
  type        = string
  default     = ""
}

variable "ai_fallback_triage_model" {
  description = "Optional Cloud Run override for AI_FALLBACK_TRIAGE_MODEL (leave empty to use backend default)."
  type        = string
  default     = ""
}

variable "otel_exporter_otlp_endpoint" {
  description = "Optional OTLP HTTP exporter endpoint (must use https:// when non-empty). Leave empty to rely on Cloud Logging JSON trace correlation."
  type        = string
  default     = ""

  validation {
    condition     = length(trimspace(var.otel_exporter_otlp_endpoint)) == 0 || can(regex("^https://", trimspace(var.otel_exporter_otlp_endpoint)))
    error_message = "otel_exporter_otlp_endpoint must use https:// whenever non-empty."
  }
}

variable "log_level" {
  description = "Rust tracing EnvFilter log level."
  type        = string
  default     = "info"

  validation {
    condition     = contains(["trace", "debug", "info", "warn", "error"], var.log_level)
    error_message = "log_level must be one of: trace, debug, info, warn, error."
  }
}

variable "rate_limit_general_per_min" {
  description = "Per-user general API requests per minute."
  type        = number
  default     = 120

  validation {
    condition     = var.rate_limit_general_per_min >= 1 && floor(var.rate_limit_general_per_min) == var.rate_limit_general_per_min
    error_message = "rate_limit_general_per_min must be a positive integer."
  }
}

variable "rate_limit_sync_per_hour" {
  description = "Per-user manual sync triggers per hour."
  type        = number
  default     = 12

  validation {
    condition     = var.rate_limit_sync_per_hour >= 1 && floor(var.rate_limit_sync_per_hour) == var.rate_limit_sync_per_hour
    error_message = "rate_limit_sync_per_hour must be a positive integer."
  }
}

variable "rate_limit_coach_per_min" {
  description = "Per-user AI Coach turns per minute."
  type        = number
  default     = 20

  validation {
    condition     = var.rate_limit_coach_per_min >= 1 && floor(var.rate_limit_coach_per_min) == var.rate_limit_coach_per_min
    error_message = "rate_limit_coach_per_min must be a positive integer."
  }
}

variable "request_timeout_secs" {
  description = "Backend request timeout in seconds (bounded strictly under Cloud Run 60s limit)."
  type        = number
  default     = 45

  validation {
    condition     = var.request_timeout_secs >= 5 && var.request_timeout_secs <= 55 && floor(var.request_timeout_secs) == var.request_timeout_secs
    error_message = "request_timeout_secs must be an integer between 5 and 55."
  }
}

variable "max_fit_upload_bytes" {
  description = "Maximum FIT file upload size in bytes (1024..=26214400)."
  type        = number
  default     = 10485760

  validation {
    condition     = var.max_fit_upload_bytes >= 1024 && var.max_fit_upload_bytes <= 26214400 && floor(var.max_fit_upload_bytes) == var.max_fit_upload_bytes
    error_message = "max_fit_upload_bytes must be an integer between 1024 and 26214400."
  }
}

variable "master_kek_secret_version" {
  description = "Explicit numeric Secret Manager version for MASTER_KEK_BASE64 (never 'latest')."
  type        = string
  default     = "1"

  validation {
    condition     = can(regex("^[0-9]+$", var.master_kek_secret_version))
    error_message = "master_kek_secret_version must be an explicit numeric Secret Manager version (e.g., '1')."
  }
}

variable "master_kek_id" {
  description = "Logical key ID bound into envelope AAD for MASTER_KEK_BASE64 (e.g., 'kek-v1')."
  type        = string
  default     = "kek-v1"

  validation {
    condition     = can(regex("^[A-Za-z0-9_-]{1,64}$", var.master_kek_id))
    error_message = "master_kek_id must match ^[A-Za-z0-9_-]{1,64}$."
  }
}

variable "enable_default_jev_key_secret" {
  description = "Provision Secret Manager secret and Cloud Run env binding for optional server-default DEFAULT_JEV_API_KEY."
  type        = bool
  default     = false
}

variable "default_jev_key_secret_version" {
  description = "Explicit numeric Secret Manager version for DEFAULT_JEV_API_KEY (never 'latest')."
  type        = string
  default     = "1"

  validation {
    condition     = can(regex("^[0-9]+$", var.default_jev_key_secret_version))
    error_message = "default_jev_key_secret_version must be an explicit numeric Secret Manager version (e.g., '1')."
  }
}

variable "enable_default_gemini_key_secret" {
  description = "Provision Secret Manager secret and Cloud Run env binding for optional server-default DEFAULT_GEMINI_API_KEY."
  type        = bool
  default     = false
}

variable "default_gemini_key_secret_version" {
  description = "Explicit numeric Secret Manager version for DEFAULT_GEMINI_API_KEY (never 'latest')."
  type        = string
  default     = "1"

  validation {
    condition     = can(regex("^[0-9]+$", var.default_gemini_key_secret_version))
    error_message = "default_gemini_key_secret_version must be an explicit numeric Secret Manager version (e.g., '1')."
  }
}

variable "enable_default_openrouter_key_secret" {
  description = "Provision Secret Manager secret and Cloud Run env binding for optional server-default DEFAULT_OPENROUTER_API_KEY."
  type        = bool
  default     = false
}

variable "default_openrouter_key_secret_version" {
  description = "Explicit numeric Secret Manager version for DEFAULT_OPENROUTER_API_KEY (never 'latest')."
  type        = string
  default     = "1"

  validation {
    condition     = can(regex("^[0-9]+$", var.default_openrouter_key_secret_version))
    error_message = "default_openrouter_key_secret_version must be an explicit numeric Secret Manager version (e.g., '1')."
  }
}

variable "allow_unauthenticated_invoker" {
  description = "Grant roles/run.invoker to allUsers on Cloud Run so Firebase Hosting /api/** rewrites can forward Firebase ID tokens."
  type        = bool
  default     = true
}

variable "cloud_run_deletion_protection" {
  description = "Enable Terraform deletion protection on the Cloud Run v2 service."
  type        = bool
  default     = false
}

variable "firestore_delete_protection_enabled" {
  description = "Enable Firestore database deletion protection to prevent accidental data loss."
  type        = bool
  default     = true
}

variable "manage_firestore_indexes_in_terraform" {
  description = "Manage Firestore composite indexes and fieldOverrides in Terraform. Set false if Firebase CLI deploys firestore.indexes.json instead (pick ONE owner to avoid drift)."
  type        = bool
  default     = true
}

variable "scheduler_morning_cron" {
  description = "Morning sync cron schedule."
  type        = string
  default     = "0 4 * * *"
}

variable "scheduler_evening_cron" {
  description = "Evening sync cron schedule."
  type        = string
  default     = "0 20 * * *"
}

variable "scheduler_timezone" {
  description = "IANA timezone for Cloud Scheduler jobs."
  type        = string
  default     = "Asia/Singapore"
}

variable "github_repository" {
  description = "GitHub repository (owner/repo) authorized to authenticate via Workload Identity Federation."
  type        = string

  validation {
    condition     = can(regex("^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$", var.github_repository))
    error_message = "github_repository must be in 'owner/repo' format."
  }
}

variable "github_repository_id" {
  description = "Optional numeric GitHub repository ID for immutable assertion.repository_id WIF verification (prevents repository rename/recreation attacks)."
  type        = string
  default     = ""

  validation {
    condition     = length(trimspace(var.github_repository_id)) == 0 || can(regex("^[0-9]+$", trimspace(var.github_repository_id)))
    error_message = "github_repository_id must be empty or a numeric GitHub repository ID."
  }
}

variable "prod_deploy_ref" {
  description = "Git ref authorized to impersonate the production deploy service account via WIF."
  type        = string
  default     = "refs/heads/main"

  validation {
    condition     = can(regex("^refs/(heads|tags)/.+", var.prod_deploy_ref))
    error_message = "prod_deploy_ref must be a full Git ref (e.g., refs/heads/main)."
  }
}

variable "prod_deploy_environment" {
  description = "GitHub Deployment Environment name required for production deploy SA impersonation (set empty string to check ref only)."
  type        = string
  default     = "production"

  validation {
    condition     = length(trimspace(var.prod_deploy_environment)) == 0 || can(regex("^[A-Za-z0-9_.-]+$", trimspace(var.prod_deploy_environment)))
    error_message = "prod_deploy_environment must be empty or a valid GitHub environment name."
  }
}

variable "grant_firebase_hosting_role" {
  description = "Grant Firebase Hosting, Firestore Rules, and Firestore Index deploy roles to prod_deploy SA (never granted to pr_preview on prod)."
  type        = bool
  default     = true
}

variable "pr_preview_project_id" {
  description = "Optional dedicated non-production GCP/Firebase project ID for PR preview Hosting channels. Must differ from project_id; when empty, pr_preview receives only read-only roles/firebasehosting.viewer on prod."
  type        = string
  default     = ""

  validation {
    condition     = length(trimspace(var.pr_preview_project_id)) == 0 || (can(regex("^[a-z][a-z0-9-]{4,28}[a-z0-9]$", trimspace(var.pr_preview_project_id))) && trimspace(var.pr_preview_project_id) != var.project_id)
    error_message = "pr_preview_project_id must be empty or a valid non-production GCP project ID distinct from project_id."
  }
}

variable "billing_account_id" {
  description = "First-party GCP Billing Account ID (format XXXXXX-XXXXXX-XXXXXX) for spend-cap budgets."
  type        = string

  validation {
    condition     = can(regex("^[0-9A-Z]{6}-[0-9A-Z]{6}-[0-9A-Z]{6}$", var.billing_account_id))
    error_message = "billing_account_id must match XXXXXX-XXXXXX-XXXXXX."
  }
}

variable "budget_currency_code" {
  description = "Billing account ISO-4217 currency code (e.g., USD)."
  type        = string
  default     = "USD"

  validation {
    condition     = can(regex("^[A-Z]{3}$", var.budget_currency_code))
    error_message = "budget_currency_code must be a 3-letter uppercase ISO currency code."
  }
}

variable "cloud_run_monthly_cap_usd" {
  description = "Monthly spend cap for Cloud Run (services/152E-C115-5142)."
  type        = number
  default     = 20

  validation {
    condition     = var.cloud_run_monthly_cap_usd >= 0 && floor(var.cloud_run_monthly_cap_usd) == var.cloud_run_monthly_cap_usd
    error_message = "cloud_run_monthly_cap_usd must be a non-negative integer."
  }
}

variable "gemini_monthly_cap_usd" {
  description = "Monthly spend cap for Gemini API (services/AEFD-7695-64FA)."
  type        = number
  default     = 30

  validation {
    condition     = var.gemini_monthly_cap_usd >= 0 && floor(var.gemini_monthly_cap_usd) == var.gemini_monthly_cap_usd
    error_message = "gemini_monthly_cap_usd must be a non-negative integer."
  }
}

variable "project_alert_budget_usd" {
  description = "Project-wide monthly alert budget covering ancillary services."
  type        = number
  default     = 50

  validation {
    condition     = var.project_alert_budget_usd >= 1 && floor(var.project_alert_budget_usd) == var.project_alert_budget_usd
    error_message = "project_alert_budget_usd must be a positive integer."
  }
}

variable "e2e_token_creator_members" {
  description = "Optional explicit IAM user/serviceAccount principals granted roles/iam.serviceAccountTokenCreator on the Firebase Admin SDK SA for keyless deployed E2E auth."
  type        = list(string)
  default     = []

  validation {
    condition     = alltrue([for m in var.e2e_token_creator_members : can(regex("^(user|serviceAccount):[^\\s]+@[^\\s]+$", trimspace(m)))])
    error_message = "e2e_token_creator_members entries must be explicit 'user:<email>' or 'serviceAccount:<email>' principals."
  }
}

variable "grant_prod_deploy_e2e_token_creator" {
  description = "Grant the GitHub Actions production deploy service account roles/iam.serviceAccountTokenCreator on the Firebase Admin SDK SA for keyless post-deploy E2E verification."
  type        = bool
  default     = false
}

