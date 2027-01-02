provider "google" {
  project               = var.project_id
  region                = var.region
  user_project_override = true
  billing_project       = var.project_id
}

provider "google-beta" {
  project               = var.project_id
  region                = var.region
  user_project_override = true
  billing_project       = var.project_id
}

locals {
  required_apis = toset([
    "artifactregistry.googleapis.com",
    "billingbudgets.googleapis.com",
    "cloudresourcemanager.googleapis.com",
    "cloudscheduler.googleapis.com",
    "cloudtrace.googleapis.com",
    "firebase.googleapis.com",
    "firebasehosting.googleapis.com",
    "firebaserules.googleapis.com",
    "firestore.googleapis.com",
    "generativelanguage.googleapis.com",
    "iam.googleapis.com",
    "iamcredentials.googleapis.com",
    "identitytoolkit.googleapis.com",
    "logging.googleapis.com",
    "monitoring.googleapis.com",
    "run.googleapis.com",
    "secretmanager.googleapis.com",
    "serviceusage.googleapis.com",
  ])
}

resource "google_project_service" "apis" {
  for_each = local.required_apis

  project            = var.project_id
  service            = each.value
  disable_on_destroy = false
}

data "google_project" "current" {
  project_id = var.project_id

  depends_on = [
    google_project_service.apis["cloudresourcemanager.googleapis.com"],
  ]
}

# Created in root to keep the module dependency graph strictly acyclic between
# cloud-run (needs CRON_SERVICE_ACCOUNT_EMAIL env var) and scheduler (needs cloud_run URI).
resource "google_service_account" "cron_invoker" {
  project      = var.project_id
  account_id   = "${var.app_name}-cron-invoker"
  display_name = "Switchback Cloud Scheduler OIDC Invoker"

  depends_on = [
    google_project_service.apis["iam.googleapis.com"],
  ]
}

module "artifact_registry" {
  source = "./modules/artifact-registry"

  project_id    = var.project_id
  region        = var.region
  repository_id = "${var.app_name}-backend"
  keep_count    = var.artifact_registry_keep_count

  depends_on = [
    google_project_service.apis["artifactregistry.googleapis.com"],
  ]
}

module "cloud_run" {
  source = "./modules/cloud-run"

  project_id                  = var.project_id
  project_number              = data.google_project.current.number
  region                      = var.region
  environment                 = var.environment
  service_name                = "${var.app_name}-api"
  container_image             = var.container_image
  allowed_emails              = var.allowed_emails
  firebase_project_id         = coalesce(var.firebase_project_id, var.project_id)
  cors_allowed_origins        = var.cors_allowed_origins
  cron_service_account_email  = google_service_account.cron_invoker.email
  cron_oidc_audience          = var.cron_oidc_audience
  garmin_base_url             = var.garmin_base_url
  jev_base_url                = var.jev_base_url
  gemini_base_url             = var.gemini_base_url
  openrouter_base_url         = var.openrouter_base_url
  ai_planning_model           = var.ai_planning_model
  ai_chat_model               = var.ai_chat_model
  ai_fallback_triage_model    = var.ai_fallback_triage_model
  otel_exporter_otlp_endpoint = var.otel_exporter_otlp_endpoint
  log_level                   = var.log_level
  rate_limit_general_per_min  = var.rate_limit_general_per_min
  rate_limit_sync_per_hour    = var.rate_limit_sync_per_hour
  rate_limit_coach_per_min    = var.rate_limit_coach_per_min
  request_timeout_secs        = var.request_timeout_secs
  max_fit_upload_bytes        = var.max_fit_upload_bytes
  master_kek_secret_version   = var.master_kek_secret_version
  master_kek_id               = var.master_kek_id

  enable_default_jev_key_secret         = var.enable_default_jev_key_secret
  default_jev_key_secret_version        = var.default_jev_key_secret_version
  enable_default_gemini_key_secret      = var.enable_default_gemini_key_secret
  default_gemini_key_secret_version     = var.default_gemini_key_secret_version
  enable_default_openrouter_key_secret  = var.enable_default_openrouter_key_secret
  default_openrouter_key_secret_version = var.default_openrouter_key_secret_version

  allow_unauthenticated_invoker = var.allow_unauthenticated_invoker
  deletion_protection           = var.cloud_run_deletion_protection

  depends_on = [
    google_project_service.apis["run.googleapis.com"],
    google_project_service.apis["secretmanager.googleapis.com"],
    google_project_service.apis["iam.googleapis.com"],
    google_project_service.apis["cloudtrace.googleapis.com"],
    google_project_service.apis["logging.googleapis.com"],
    google_project_service.apis["monitoring.googleapis.com"],
  ]
}

module "firestore" {
  source = "./modules/firestore"

  project_id                    = var.project_id
  location_id                   = var.firestore_location
  database_id                   = "(default)"
  runtime_service_account_email = module.cloud_run.runtime_service_account_email
  manage_indexes                = var.manage_firestore_indexes_in_terraform
  delete_protection_enabled     = var.firestore_delete_protection_enabled

  depends_on = [
    google_project_service.apis["firestore.googleapis.com"],
  ]
}

module "scheduler" {
  source = "./modules/scheduler"

  project_id                    = var.project_id
  region                        = coalesce(var.scheduler_region, var.region)
  name_prefix                   = var.app_name
  cloud_run_service_name        = module.cloud_run.service_name
  cloud_run_location            = var.region
  cloud_run_uri                 = coalesce(var.cron_target_base_url, module.cloud_run.deterministic_uri)
  oidc_audience                 = module.cloud_run.cron_oidc_audience
  invoker_service_account_email = google_service_account.cron_invoker.email
  morning_cron                  = var.scheduler_morning_cron
  evening_cron                  = var.scheduler_evening_cron
  time_zone                     = var.scheduler_timezone

  depends_on = [
    google_project_service.apis["cloudscheduler.googleapis.com"],
  ]
}

module "github_wif" {
  source = "./modules/github-wif"

  project_id                           = var.project_id
  region                               = var.region
  name_prefix                          = var.app_name
  github_repository                    = var.github_repository
  github_repository_id                 = var.github_repository_id
  prod_deploy_ref                      = var.prod_deploy_ref
  prod_deploy_environment              = var.prod_deploy_environment
  artifact_registry_repository         = module.artifact_registry.repository_id
  cloud_run_runtime_service_account_id = module.cloud_run.runtime_service_account_name
  grant_firebase_hosting_role          = var.grant_firebase_hosting_role
  pr_preview_project_id                = var.pr_preview_project_id

  depends_on = [
    google_project_service.apis["iamcredentials.googleapis.com"],
    google_project_service.apis["iam.googleapis.com"],
  ]
}

module "spend_caps" {
  source = "./modules/spend-caps"

  billing_account_id       = var.billing_account_id
  project_number           = data.google_project.current.number
  name_prefix              = var.app_name
  currency_code            = var.budget_currency_code
  cloud_run_cap_usd        = var.cloud_run_monthly_cap_usd
  gemini_cap_usd           = var.gemini_monthly_cap_usd
  project_alert_budget_usd = var.project_alert_budget_usd

  depends_on = [
    google_project_service.apis["billingbudgets.googleapis.com"],
  ]
}

module "firebase" {
  source = "./modules/firebase"

  providers = {
    google-beta = google-beta
  }

  project_id = var.project_id
  e2e_token_creator_members = concat(
    var.e2e_token_creator_members,
    var.grant_prod_deploy_e2e_token_creator ? ["serviceAccount:${module.github_wif.prod_deploy_service_account_email}"] : [],
  )

  depends_on = [
    google_project_service.apis["firebase.googleapis.com"],
    google_project_service.apis["firebasehosting.googleapis.com"],
    google_project_service.apis["firebaserules.googleapis.com"],
    google_project_service.apis["identitytoolkit.googleapis.com"],
    google_project_service.apis["iamcredentials.googleapis.com"],
  ]
}

