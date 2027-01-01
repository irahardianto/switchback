output "service_name" {
  description = "Cloud Run v2 service name."
  value       = google_cloud_run_v2_service.api.name
}

output "service_uri" {
  description = "Live HTTPS URL assigned by Cloud Run."
  value       = google_cloud_run_v2_service.api.uri
}

output "deterministic_uri" {
  description = "Deterministic Cloud Run v2 URL (https://<service>-<project_number>.<region>.run.app)."
  value       = local.deterministic_uri
}

output "cron_oidc_audience" {
  description = "OIDC audience configured on Cloud Run for /internal/cron/sync."
  value       = local.effective_cron_oidc_audience
}

output "runtime_service_account_email" {
  description = "Runtime service account email."
  value       = google_service_account.runtime.email
}

output "runtime_service_account_name" {
  description = "Full resource name of the runtime service account."
  value       = google_service_account.runtime.name
}

output "secret_ids" {
  description = "Map of env var name to Secret Manager secret ID."
  value       = { for k, v in google_secret_manager_secret.secrets : k => v.secret_id }
}
