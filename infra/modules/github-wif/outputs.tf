output "workload_identity_pool_name" {
  description = "Full resource name of the Workload Identity Pool."
  value       = google_iam_workload_identity_pool.github.name
}

output "workload_identity_provider" {
  description = "Full resource name of the Workload Identity Provider for google-github-actions/auth."
  value       = google_iam_workload_identity_pool_provider.github.name
}

output "prod_deploy_service_account_email" {
  description = "Email of the least-privilege GitHub Actions production deploy service account."
  value       = google_service_account.prod_deploy.email
}

output "pr_preview_service_account_email" {
  description = "Email of the GitHub Actions PR preview service account (read-only on prod; Hosting admin only on isolated pr_preview_project_id if set)."
  value       = google_service_account.pr_preview.email
}
