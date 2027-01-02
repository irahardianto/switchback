resource "google_firebase_project" "default" {
  provider = google-beta
  project  = var.project_id
}

resource "google_firebase_web_app" "web" {
  provider        = google-beta
  project         = var.project_id
  display_name    = var.web_app_display_name
  deletion_policy = var.deletion_policy

  depends_on = [
    google_firebase_project.default,
  ]
}

locals {
  effective_admin_sdk_sa_email = coalesce(
    var.admin_sdk_service_account_email,
    "firebase-adminsdk-fbsvc@${var.project_id}.iam.gserviceaccount.com",
  )
}

data "google_firebase_web_app_config" "web" {
  provider   = google-beta
  project    = var.project_id
  web_app_id = google_firebase_web_app.web.app_id
}

# Scoped keyless Custom Token signing on the Firebase Admin SDK service account for
# deployed E2E tests. Avoids enabling Firebase Email/Password sign-in or static passwords.
resource "google_service_account_iam_member" "e2e_custom_token_creator" {
  provider = google-beta
  for_each = toset([for m in var.e2e_token_creator_members : trimspace(m)])

  service_account_id = "projects/${var.project_id}/serviceAccounts/${local.effective_admin_sdk_sa_email}"
  role               = "roles/iam.serviceAccountTokenCreator"
  member             = each.value

  depends_on = [
    google_firebase_project.default,
  ]
}

