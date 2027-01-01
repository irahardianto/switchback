variable "project_id" {
  description = "GCP project ID."
  type        = string
}

variable "region" {
  description = "Artifact Registry location/region."
  type        = string
}

variable "repository_id" {
  description = "Artifact Registry repository ID."
  type        = string
}

variable "keep_count" {
  description = "Minimum number of most recent image versions to retain."
  type        = number
  default     = 3

  validation {
    condition     = var.keep_count >= 1 && var.keep_count <= 20 && floor(var.keep_count) == var.keep_count
    error_message = "keep_count must be an integer between 1 and 20."
  }
}

variable "untagged_delete_after" {
  description = "Duration after which untagged manifests not covered by keep-most-recent are deleted."
  type        = string
  default     = "3600s"
}

variable "tagged_delete_after" {
  description = "Duration after which image versions beyond keep_count are eligible for deletion."
  type        = string
  default     = "86400s"
}
