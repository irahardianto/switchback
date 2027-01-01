variable "billing_account_id" {
  description = "First-party GCP Billing Account ID (XXXXXX-XXXXXX-XXXXXX)."
  type        = string

  validation {
    condition     = can(regex("^[0-9A-Z]{6}-[0-9A-Z]{6}-[0-9A-Z]{6}$", var.billing_account_id))
    error_message = "billing_account_id must match XXXXXX-XXXXXX-XXXXXX."
  }
}

variable "project_number" {
  description = "Numeric GCP project number (single project filter required by spendCap)."
  type        = string

  validation {
    condition     = can(regex("^[0-9]+$", var.project_number))
    error_message = "project_number must be numeric."
  }
}

variable "name_prefix" {
  description = "Display name prefix for billing budgets."
  type        = string
}

variable "currency_code" {
  description = "ISO-4217 currency code matching the billing account."
  type        = string
  default     = "USD"
}

variable "cloud_run_cap_usd" {
  description = "Monthly spend cap for Cloud Run (services/152E-C115-5142)."
  type        = number
  default     = 20

  validation {
    condition     = var.cloud_run_cap_usd >= 0 && floor(var.cloud_run_cap_usd) == var.cloud_run_cap_usd
    error_message = "cloud_run_cap_usd must be a non-negative integer."
  }
}

variable "gemini_cap_usd" {
  description = "Monthly spend cap for Gemini API (services/AEFD-7695-64FA)."
  type        = number
  default     = 30

  validation {
    condition     = var.gemini_cap_usd >= 0 && floor(var.gemini_cap_usd) == var.gemini_cap_usd
    error_message = "gemini_cap_usd must be a non-negative integer."
  }
}

variable "project_alert_budget_usd" {
  description = "Monthly project-wide alert budget covering ancillary services."
  type        = number
  default     = 50

  validation {
    condition     = var.project_alert_budget_usd >= 1 && floor(var.project_alert_budget_usd) == var.project_alert_budget_usd
    error_message = "project_alert_budget_usd must be a positive integer."
  }
}

variable "alert_notification_channels" {
  description = "Optional Cloud Monitoring notification channel resource names for the project-wide alert budget ONLY (must remain empty on spend-cap budgets)."
  type        = list(string)
  default     = []
}
