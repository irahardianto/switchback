variable "project_id" {
  description = "GCP project ID."
  type        = string
}

variable "region" {
  description = "Cloud Scheduler region."
  type        = string
}

variable "name_prefix" {
  description = "Name prefix for scheduler jobs."
  type        = string
}

variable "cloud_run_service_name" {
  description = "Target Cloud Run service name."
  type        = string
}

variable "cloud_run_location" {
  description = "Target Cloud Run region."
  type        = string
}

variable "cloud_run_uri" {
  description = "Base HTTPS URI of the Cloud Run service."
  type        = string

  validation {
    condition     = can(regex("^https://", var.cloud_run_uri))
    error_message = "cloud_run_uri must use https://."
  }
}

variable "oidc_audience" {
  description = "OIDC audience expected by Cloud Run CRON_OIDC_AUDIENCE."
  type        = string
}

variable "invoker_service_account_email" {
  description = "Service account email used to sign Cloud Scheduler OIDC tokens."
  type        = string
}

variable "morning_cron" {
  description = "Morning cron expression."
  type        = string
  default     = "0 4 * * *"
}

variable "evening_cron" {
  description = "Evening cron expression."
  type        = string
  default     = "0 20 * * *"
}

variable "time_zone" {
  description = "IANA time zone for scheduler schedules."
  type        = string
  default     = "UTC"
}

variable "attempt_deadline_seconds" {
  description = "HTTP attempt deadline in seconds."
  type        = number
  default     = 60
}

variable "paused" {
  description = "Create scheduler jobs in paused state."
  type        = bool
  default     = false
}
