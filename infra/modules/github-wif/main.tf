locals {
  repo_id            = trimspace(var.github_repository_id)
  prod_environment   = trimspace(var.prod_deploy_environment)
  preview_project_id = trimspace(var.pr_preview_project_id)

  # Enforce strict separation: PR previews must never hold write permissions on the production project.
  has_isolated_preview_project = local.preview_project_id != "" && local.preview_project_id != var.project_id

  attribute_condition = local.repo_id != "" ? "assertion.repository == '${var.github_repository}' && assertion.repository_id == '${local.repo_id}'" : "assertion.repository == '${var.github_repository}'"

  prod_deploy_cel = local.prod_environment != "" ? "(has(assertion.ref) && assertion.ref == '${var.prod_deploy_ref}' && has(assertion.environment) && assertion.environment == '${local.prod_environment}') ? 'allowed' : 'denied'" : "(has(assertion.ref) && assertion.ref == '${var.prod_deploy_ref}') ? 'allowed' : 'denied'"

  pr_preview_cel = "(has(assertion.event_name) && assertion.event_name == 'pull_request' && has(assertion.ref) && assertion.ref.startsWith('refs/pull/')) ? 'allowed' : 'denied'"

  # Minimal project-level roles required by `firebase deploy --only firestore:rules,firestore:indexes,hosting`.
  prod_firebase_roles = toset([
    "roles/firebasehosting.admin",
    "roles/firebaserules.admin",
    "roles/datastore.indexAdmin",
    "roles/serviceusage.serviceUsageConsumer",
  ])
}

resource "google_iam_workload_identity_pool" "github" {
  project                   = var.project_id
  workload_identity_pool_id = "${var.name_prefix}-github-pool"
  display_name              = "GitHub Actions Pool"
  description               = "Keyless OIDC Workload Identity Pool for GitHub Actions"
}

resource "google_iam_workload_identity_pool_provider" "github" {
  project                            = var.project_id
  workload_identity_pool_id          = google_iam_workload_identity_pool.github.workload_identity_pool_id
  workload_identity_pool_provider_id = "${var.name_prefix}-github-oidc"
  display_name                       = "GitHub Actions OIDC"
  description                        = "OIDC provider restricted strictly to ${var.github_repository}"

  attribute_condition = local.attribute_condition

  attribute_mapping = {
    "google.subject"             = "assertion.sub"
    "attribute.actor"            = "assertion.actor"
    "attribute.repository"       = "assertion.repository"
    "attribute.repository_owner" = "assertion.repository_owner"
    "attribute.repository_id"    = "assertion.repository_id"
    "attribute.ref"              = "assertion.ref"
    "attribute.event_name"       = "assertion.event_name"
    "attribute.environment"      = "has(assertion.environment) ? assertion.environment : ''"
    "attribute.prod_deploy"      = local.prod_deploy_cel
    "attribute.pr_preview"       = local.pr_preview_cel
  }

  oidc {
    issuer_uri = "https://token.actions.githubusercontent.com"
  }
}

# Production deployment service account (restricted to prod_deploy_ref + optional environment claim).
resource "google_service_account" "prod_deploy" {
  project      = var.project_id
  account_id   = "${var.name_prefix}-gh-prod"
  display_name = "Switchback GitHub Actions Production Deployer (Least Privilege)"
}

resource "google_service_account_iam_member" "prod_wif_impersonation" {
  service_account_id = google_service_account.prod_deploy.name
  role               = "roles/iam.workloadIdentityUser"
  member             = "principalSet://iam.googleapis.com/${google_iam_workload_identity_pool.github.name}/attribute.prod_deploy/allowed"
}

# Scoped Artifact Registry write permission on the single Switchback repository.
resource "google_artifact_registry_repository_iam_member" "deploy_ar_writer" {
  project    = var.project_id
  location   = var.region
  repository = var.artifact_registry_repository
  role       = "roles/artifactregistry.writer"
  member     = "serviceAccount:${google_service_account.prod_deploy.email}"
}

# Cloud Run developer permissions (deploy revisions without project-wide admin/owner).
resource "google_project_iam_member" "deploy_run_developer" {
  project = var.project_id
  role    = "roles/run.developer"
  member  = "serviceAccount:${google_service_account.prod_deploy.email}"
}

# Scoped ServiceAccountUser ONLY on the Cloud Run runtime service account.
resource "google_service_account_iam_member" "deploy_act_as_runtime" {
  service_account_id = var.cloud_run_runtime_service_account_id
  role               = "roles/iam.serviceAccountUser"
  member             = "serviceAccount:${google_service_account.prod_deploy.email}"
}

# Minimal Firebase Hosting, Firestore Rules, and Firestore Index deploy permissions for prod releases.
resource "google_project_iam_member" "deploy_firebase" {
  for_each = var.grant_firebase_hosting_role ? local.prod_firebase_roles : toset([])

  project = var.project_id
  role    = each.value
  member  = "serviceAccount:${google_service_account.prod_deploy.email}"
}

# PR preview service account: strictly read-only (roles/firebasehosting.viewer) on the production
# project. GCP IAM provides no preview-channel-only or site-scoped Hosting write role, so granting
# roles/firebasehosting.admin on production would let untrusted PR branches overwrite live Hosting
# and /api/** rewrites. Hosting admin is granted ONLY when a separate non-prod pr_preview_project_id
# is explicitly configured.
resource "google_service_account" "pr_preview" {
  project      = var.project_id
  account_id   = "${var.name_prefix}-gh-preview"
  display_name = "Switchback GitHub Actions PR Preview Deployer (Isolated/Read-Only)"
}

resource "google_service_account_iam_member" "pr_preview_wif_impersonation" {
  service_account_id = google_service_account.pr_preview.name
  role               = "roles/iam.workloadIdentityUser"
  member             = "principalSet://iam.googleapis.com/${google_iam_workload_identity_pool.github.name}/attribute.pr_preview/allowed"
}

resource "google_project_iam_member" "pr_preview_prod_viewer" {
  count = var.grant_firebase_hosting_role ? 1 : 0

  project = var.project_id
  role    = "roles/firebasehosting.viewer"
  member  = "serviceAccount:${google_service_account.pr_preview.email}"
}

resource "google_project_iam_member" "pr_preview_isolated_hosting" {
  count = var.grant_firebase_hosting_role && local.has_isolated_preview_project ? 1 : 0

  project = local.preview_project_id
  role    = "roles/firebasehosting.admin"
  member  = "serviceAccount:${google_service_account.pr_preview.email}"
}
