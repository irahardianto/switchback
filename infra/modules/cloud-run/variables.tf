variable "project_id" {
  description = "GCP project ID."
  type        = string
}

variable "project_number" {
  description = "Numeric GCP project number used to construct the deterministic Cloud Run v2 URL."
  type        = string
}

variable "region" {
  description = "GCP region for Cloud Run v2."
  type        = string
}

variable "environment" {
  description = "APP_ENV value ('staging' or 'production')."
  type        = string

  validation {
    condition     = contains(["staging", "production"], var.environment)
    error_message = "environment must be 'staging' or 'production'."
  }
}

variable "service_name" {
  description = "Cloud Run v2 service name."
  type        = string
}

variable "container_image" {
  description = "Container image URI."
  type        = string
}

variable "timeout_seconds" {
  description = "Cloud Run request timeout in seconds."
  type        = number
  default     = 60

  validation {
    condition     = var.timeout_seconds >= 1 && var.timeout_seconds <= 60
    error_message = "timeout_seconds must be <= 60s for Switchback."
  }
}

variable "master_kek_secret_id" {
  description = "Secret Manager secret ID storing MASTER_KEK_BASE64 (32-byte base64 AES-256-GCM key)."
  type        = string
  default     = "switchback-master-kek"
}

variable "master_kek_secret_version" {
  description = "Explicit numeric Secret Manager version for MASTER_KEK_BASE64 (never 'latest', preventing accidental KEK mismatch during rotation)."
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

variable "allowed_emails" {
  description = "Allowlisted Google Sign-In email addresses."
  type        = list(string)

  validation {
    condition     = length(var.allowed_emails) > 0
    error_message = "allowed_emails must be non-empty in non-local environments."
  }
}

variable "firebase_project_id" {
  description = "Firebase project ID for ID token verification."
  type        = string
}

variable "cors_allowed_origins" {
  description = "Explicit HTTPS origins for CORS."
  type        = list(string)
  default     = []
}

variable "cron_service_account_email" {
  description = "Service account email authorized to call /internal/cron/sync."
  type        = string
}

variable "cron_oidc_audience" {
  description = "Optional custom OIDC audience override for /internal/cron/sync."
  type        = string
  default     = null
}

variable "garmin_base_url" {
  description = "Garmin Personal API base URL."
  type        = string
}

variable "jev_base_url" {
  description = "TypeSafe Jev System One base URL."
  type        = string
}

variable "gemini_base_url" {
  description = "Gemini Developer API base URL."
  type        = string
}

variable "openrouter_base_url" {
  description = "OpenRouter API base URL."
  type        = string
}

variable "ai_planning_model" {
  description = "Optional override for AI_PLANNING_MODEL (leave empty to use backend default)."
  type        = string
  default     = ""
}

variable "ai_chat_model" {
  description = "Optional override for AI_CHAT_MODEL (leave empty to use backend default)."
  type        = string
  default     = ""
}

variable "ai_fallback_triage_model" {
  description = "Optional override for AI_FALLBACK_TRIAGE_MODEL (leave empty to use backend default)."
  type        = string
  default     = ""
}

variable "otel_exporter_otlp_endpoint" {
  description = "Optional OTLP HTTP exporter endpoint (must use https:// when non-empty)."
  type        = string
  default     = ""

  validation {
    condition     = length(trimspace(var.otel_exporter_otlp_endpoint)) == 0 || can(regex("^https://", trimspace(var.otel_exporter_otlp_endpoint)))
    error_message = "otel_exporter_otlp_endpoint must use https:// whenever non-empty."
  }
}

variable "log_level" {
  description = "Rust tracing log level."
  type        = string
  default     = "info"
}

variable "rate_limit_general_per_min" {
  description = "General API rate limit per user per minute."
  type        = number
  default     = 120
}

variable "rate_limit_sync_per_hour" {
  description = "Manual sync rate limit per user per hour."
  type        = number
  default     = 12
}

variable "rate_limit_coach_per_min" {
  description = "AI Coach rate limit per user per minute."
  type        = number
  default     = 20
}

variable "request_timeout_secs" {
  description = "Axum inner request timeout in seconds (must stay below Cloud Run timeout)."
  type        = number
  default     = 45
}

variable "max_fit_upload_bytes" {
  description = "Maximum FIT upload size in bytes."
  type        = number
  default     = 10485760
}

variable "enable_default_jev_key_secret" {
  description = "Create Secret Manager binding for DEFAULT_JEV_API_KEY."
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
  description = "Create Secret Manager binding for DEFAULT_GEMINI_API_KEY."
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
  description = "Create Secret Manager binding for DEFAULT_OPENROUTER_API_KEY."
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
  description = "Allow allUsers transport invocation (required for Firebase Hosting rewrites; Axum enforces Firebase Auth)."
  type        = bool
  default     = true
}

variable "deletion_protection" {
  description = "Enable Terraform deletion protection on Cloud Run service."
  type        = bool
  default     = false
}
