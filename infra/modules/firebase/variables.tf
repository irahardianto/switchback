variable "project_id" {
  description = "Existing GCP project ID to attach Firebase inline (never creates a new GCP project)."
  type        = string
}

variable "web_app_display_name" {
  description = "Display name for the registered Firebase Web App."
  type        = string
  default     = "Switchback Web"

  validation {
    condition     = length(trimspace(var.web_app_display_name)) > 0
    error_message = "web_app_display_name must be non-empty."
  }
}

variable "deletion_policy" {
  description = "Deletion policy for the Firebase Web App ('DELETE' or 'ABANDON')."
  type        = string
  default     = "DELETE"

  validation {
    condition     = contains(["DELETE", "ABANDON"], var.deletion_policy)
    error_message = "deletion_policy must be 'DELETE' or 'ABANDON'."
  }
}

variable "admin_sdk_service_account_email" {
  description = "Optional override for the Firebase Admin SDK service account email used to sign keyless E2E custom tokens (defaults to firebase-adminsdk-fbsvc@<project_id>.iam.gserviceaccount.com)."
  type        = string
  default     = null
}

variable "e2e_token_creator_members" {
  description = "Explicit IAM user/serviceAccount principals granted roles/iam.serviceAccountTokenCreator on the Firebase Admin SDK service account for keyless deployed E2E authentication."
  type        = list(string)
  default     = []

  validation {
    condition     = alltrue([for m in var.e2e_token_creator_members : can(regex("^(user|serviceAccount):[^\\s]+@[^\\s]+$", trimspace(m)))])
    error_message = "e2e_token_creator_members entries must be explicit 'user:<email>' or 'serviceAccount:<email>' principals."
  }
}

