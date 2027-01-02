output "project_number" {
  description = "Resolved numeric GCP project number."
  value       = data.google_project.current.number
}

output "artifact_registry_repository_url" {
  description = "Docker repository URL for pushing backend images."
  value       = module.artifact_registry.repository_url
}

output "cloud_run_service_name" {
  description = "Cloud Run v2 service name."
  value       = module.cloud_run.service_name
}

output "cloud_run_service_uri" {
  description = "Live HTTPS URL assigned to the Cloud Run service."
  value       = module.cloud_run.service_uri
}

output "cloud_run_runtime_service_account_email" {
  description = "Least-privilege runtime service account email attached to Cloud Run."
  value       = module.cloud_run.runtime_service_account_email
}

output "secret_ids" {
  description = "Secret Manager secret IDs provisioned for Switchback."
  value       = module.cloud_run.secret_ids
}

output "firestore_database_name" {
  description = "Provisioned Cloud Firestore Native database name."
  value       = module.firestore.database_name
}

output "scheduler_job_names" {
  description = "Names of the Cloud Scheduler cron jobs."
  value       = module.scheduler.job_names
}

output "scheduler_invoker_service_account_email" {
  description = "OIDC service account email used by Cloud Scheduler."
  value       = google_service_account.cron_invoker.email
}

output "github_wif_provider_name" {
  description = "Full Workload Identity Provider resource name for GitHub Actions google-github-actions/auth."
  value       = module.github_wif.workload_identity_provider
}

output "prod_deploy_service_account_email" {
  description = "Least-privilege production deploy service account email impersonated by GitHub Actions on prod_deploy_ref."
  value       = module.github_wif.prod_deploy_service_account_email
}

output "pr_preview_service_account_email" {
  description = "PR preview service account email (read-only on prod; Hosting admin only on isolated pr_preview_project_id if configured)."
  value       = module.github_wif.pr_preview_service_account_email
}

output "spend_cap_budget_names" {
  description = "Resource names of the service-scoped budgets eligible for enforced spend caps."
  value       = module.spend_caps.spend_cap_budget_names
}

output "project_alert_budget_name" {
  description = "Resource name of the project-wide alert budget."
  value       = module.spend_caps.project_alert_budget_name
}

output "firebase_web_app_id" {
  description = "Registered inline Firebase Web App ID."
  value       = module.firebase.web_app_id
}

output "firebase_web_config" {
  description = "Public Firebase Web SDK client configuration for frontend Vite environment variables."
  sensitive   = false
  value       = module.firebase.web_config
}

output "firebase_admin_sdk_service_account_email" {
  description = "Firebase Admin SDK service account email used for keyless E2E custom token signing."
  value       = module.firebase.admin_sdk_service_account_email
}

