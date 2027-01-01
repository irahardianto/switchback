variable "project_id" {
  description = "GCP project ID."
  type        = string
}

variable "region" {
  description = "GCP region where Artifact Registry is hosted."
  type        = string
}

variable "name_prefix" {
  description = "Resource name prefix."
  type        = string
}

variable "github_repository" {
  description = "Authorized GitHub repository in 'owner/repo' format."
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

variable "artifact_registry_repository" {
  description = "Artifact Registry repository ID the deploy SA may push images to."
  type        = string
}

variable "cloud_run_runtime_service_account_id" {
  description = "Full resource name (projects/.../serviceAccounts/...) of the Cloud Run runtime SA."
  type        = string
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
