output "web_app_id" {
  description = "Registered Firebase Web App ID."
  value       = google_firebase_web_app.web.app_id
}

output "web_config" {
  description = "Public Firebase Web SDK client configuration (non-secret browser identifiers)."
  sensitive   = false
  value = {
    api_key             = data.google_firebase_web_app_config.web.api_key
    auth_domain         = data.google_firebase_web_app_config.web.auth_domain
    project_id          = var.project_id
    storage_bucket      = data.google_firebase_web_app_config.web.storage_bucket
    messaging_sender_id = data.google_firebase_web_app_config.web.messaging_sender_id
    app_id              = google_firebase_web_app.web.app_id
  }
}

output "admin_sdk_service_account_email" {
  description = "Firebase Admin SDK service account email used for keyless E2E custom token signing."
  value       = local.effective_admin_sdk_sa_email
}

