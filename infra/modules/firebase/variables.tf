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
