locals {
  deterministic_uri = "https://${var.service_name}-${var.project_number}.${var.region}.run.app"

  effective_cron_oidc_audience = coalesce(var.cron_oidc_audience, local.deterministic_uri)

  optional_secrets = merge(
    var.enable_default_jev_key_secret ? { DEFAULT_JEV_API_KEY = "${var.service_name}-default-jev-api-key" } : {},
    var.enable_default_gemini_key_secret ? { DEFAULT_GEMINI_API_KEY = "${var.service_name}-default-gemini-api-key" } : {},
    var.enable_default_openrouter_key_secret ? { DEFAULT_OPENROUTER_API_KEY = "${var.service_name}-default-openrouter-api-key" } : {},
  )

  all_secrets = merge(
    { MASTER_KEK_BASE64 = var.master_kek_secret_id },
    local.optional_secrets,
  )

  # Pin ALL secrets (MASTER_KEK_BASE64 and optional fallback AI/Jev keys) to explicit
  # numeric versions (never "latest") so Secret Manager mutations cannot silently alter
  # runtime credentials or swap the active KEK under the same MASTER_KEK_ID.
  # For zero-downtime KEK rotation, mount a Secret Manager JSON keyring as PREVIOUS_KEKS_JSON
  # (e.g. {"kek-v1": "<prior-base64-kek>"}) alongside incrementing master_kek_id ("kek-v2")
  # and master_kek_secret_version before re-wrapping stored envelopes.
  secret_versions = {
    MASTER_KEK_BASE64          = var.master_kek_secret_version
    DEFAULT_JEV_API_KEY        = var.default_jev_key_secret_version
    DEFAULT_GEMINI_API_KEY     = var.default_gemini_key_secret_version
    DEFAULT_OPENROUTER_API_KEY = var.default_openrouter_key_secret_version
  }

  runtime_project_roles = toset([
    "roles/logging.logWriter",
    "roles/cloudtrace.agent",
    "roles/monitoring.metricWriter",
  ])

  optional_ai_model_env_vars = {
    for k, v in {
      AI_PLANNING_MODEL        = trimspace(var.ai_planning_model)
      AI_CHAT_MODEL            = trimspace(var.ai_chat_model)
      AI_FALLBACK_TRIAGE_MODEL = trimspace(var.ai_fallback_triage_model)
    } : k => v if length(v) > 0
  }

  plain_env_vars = merge(
    {
      APP_ENV                    = var.environment
      DEV_AUTH_BYPASS            = "false"
      STORAGE_MODE               = "firestore"
      PROVIDER_MODE              = "garmin"
      AI_MODE                    = "live"
      MASTER_KEK_ID              = var.master_kek_id
      ALLOWED_EMAILS             = join(",", [for e in var.allowed_emails : lower(trimspace(e))])
      GCP_PROJECT_ID             = var.project_id
      FIREBASE_PROJECT_ID        = var.firebase_project_id
      CRON_OIDC_AUDIENCE         = local.effective_cron_oidc_audience
      CRON_SERVICE_ACCOUNT_EMAIL = var.cron_service_account_email
      GARMIN_BASE_URL            = var.garmin_base_url
      JEV_BASE_URL               = var.jev_base_url
      GEMINI_BASE_URL            = var.gemini_base_url
      OPENROUTER_BASE_URL        = var.openrouter_base_url
      CORS_ALLOWED_ORIGINS       = join(",", var.cors_allowed_origins)
      LOG_LEVEL                  = var.log_level
      LOG_FORMAT                 = "json"
      RATE_LIMIT_GENERAL_PER_MIN = tostring(var.rate_limit_general_per_min)
      RATE_LIMIT_SYNC_PER_HOUR   = tostring(var.rate_limit_sync_per_hour)
      RATE_LIMIT_COACH_PER_MIN   = tostring(var.rate_limit_coach_per_min)
      REQUEST_TIMEOUT_SECS       = tostring(var.request_timeout_secs)
      MAX_FIT_UPLOAD_BYTES       = tostring(var.max_fit_upload_bytes)
    },
    length(trimspace(var.otel_exporter_otlp_endpoint)) > 0 ? {
      OTEL_EXPORTER_OTLP_ENDPOINT = trimspace(var.otel_exporter_otlp_endpoint)
    } : {},
    local.optional_ai_model_env_vars,
  )
}

resource "google_service_account" "runtime" {
  project      = var.project_id
  account_id   = "${var.service_name}-runtime"
  display_name = "Switchback Cloud Run Runtime (Least Privilege)"
}

resource "google_project_iam_member" "runtime_observability" {
  for_each = local.runtime_project_roles

  project = var.project_id
  role    = each.value
  member  = "serviceAccount:${google_service_account.runtime.email}"
}

resource "google_secret_manager_secret" "secrets" {
  for_each = local.all_secrets

  project   = var.project_id
  secret_id = each.value

  replication {
    auto {}
  }
}

resource "google_secret_manager_secret_iam_member" "runtime_secret_accessor" {
  for_each = local.all_secrets

  project   = var.project_id
  secret_id = google_secret_manager_secret.secrets[each.key].secret_id
  role      = "roles/secretmanager.secretAccessor"
  member    = "serviceAccount:${google_service_account.runtime.email}"
}

resource "google_cloud_run_v2_service" "api" {
  name                = var.service_name
  location            = var.region
  project             = var.project_id
  ingress             = "INGRESS_TRAFFIC_ALL"
  deletion_protection = var.deletion_protection

  template {
    service_account = google_service_account.runtime.email
    timeout         = "${var.timeout_seconds}s"

    scaling {
      min_instance_count = 0
      max_instance_count = 2
    }

    max_instance_request_concurrency = 80

    containers {
      image = var.container_image

      ports {
        container_port = 8080
      }

      resources {
        limits = {
          cpu    = "1"
          memory = "512Mi"
        }
        cpu_idle          = true
        startup_cpu_boost = true
      }

      dynamic "env" {
        for_each = local.plain_env_vars
        content {
          name  = env.key
          value = env.value
        }
      }

      dynamic "env" {
        for_each = local.all_secrets
        content {
          name = env.key
          value_source {
            secret_key_ref {
              secret  = google_secret_manager_secret.secrets[env.key].secret_id
              version = local.secret_versions[env.key]
            }
          }
        }
      }

      startup_probe {
        initial_delay_seconds = 0
        timeout_seconds       = 3
        period_seconds        = 5
        failure_threshold     = 6

        http_get {
          path = "/health"
        }
      }

      liveness_probe {
        timeout_seconds   = 3
        period_seconds    = 30
        failure_threshold = 3

        http_get {
          path = "/health"
        }
      }
    }
  }

  depends_on = [
    google_project_iam_member.runtime_observability,
    google_secret_manager_secret_iam_member.runtime_secret_accessor,
  ]

  lifecycle {
    ignore_changes = [
      template[0].containers[0].image,
      client,
      client_version,
    ]
  }
}

# Firebase Hosting /api/** rewrites forward the user's Firebase ID token without
# attaching a GCP IAM OIDC token; Axum enforces Firebase Auth + email allowlist
# on /api/v1/* and OIDC verification on /internal/cron/sync (failing closed).
resource "google_cloud_run_v2_service_iam_member" "public_invoker" {
  count = var.allow_unauthenticated_invoker ? 1 : 0

  project  = var.project_id
  location = google_cloud_run_v2_service.api.location
  name     = google_cloud_run_v2_service.api.name
  role     = "roles/run.invoker"
  member   = "allUsers"
}
