variable "project_id" {
  description = "GCP project ID."
  type        = string
}

variable "database_id" {
  description = "Firestore database ID (must be '(default)' for permanent free-tier eligibility)."
  type        = string
  default     = "(default)"
}

variable "location_id" {
  description = "Firestore location ID (free-tier eligible regions include nam5, us-central1, us-east1, us-east4, us-west1)."
  type        = string
  default     = "us-central1"
}

variable "runtime_service_account_email" {
  description = "Cloud Run runtime service account granted roles/datastore.user."
  type        = string
}

variable "manage_indexes" {
  description = "Whether Terraform manages Firestore composite indexes and fieldOverrides."
  type        = bool
  default     = true
}

variable "delete_protection_enabled" {
  description = "Enable Firestore database deletion protection."
  type        = bool
  default     = true
}
