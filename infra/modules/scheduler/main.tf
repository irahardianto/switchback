locals {
  sync_jobs = {
    morning = {
      name        = "${var.name_prefix}-sync-morning"
      description = "Morning Garmin wellness & readiness sync (04:00 default)"
      schedule    = var.morning_cron
    }
    evening = {
      name        = "${var.name_prefix}-sync-evening"
      description = "Evening workout & daily readiness sync (20:00 default)"
      schedule    = var.evening_cron
    }
  }
}

resource "google_cloud_run_v2_service_iam_member" "scheduler_run_invoker" {
  project  = var.project_id
  location = var.cloud_run_location
  name     = var.cloud_run_service_name
  role     = "roles/run.invoker"
  member   = "serviceAccount:${var.invoker_service_account_email}"
}

resource "google_cloud_scheduler_job" "sync" {
  for_each = local.sync_jobs

  project          = var.project_id
  region           = var.region
  name             = each.value.name
  description      = each.value.description
  schedule         = each.value.schedule
  time_zone        = var.time_zone
  attempt_deadline = "${var.attempt_deadline_seconds}s"
  paused           = var.paused

  retry_config {
    retry_count          = 2
    min_backoff_duration = "5s"
    max_backoff_duration = "60s"
    max_retry_duration   = "180s"
  }

  http_target {
    http_method = "POST"
    uri         = "${trimsuffix(var.cloud_run_uri, "/")}/internal/cron/sync"

    headers = {
      "Content-Type" = "application/json"
    }

    body = base64encode(jsonencode({
      slot = each.key
    }))

    oidc_token {
      service_account_email = var.invoker_service_account_email
      audience              = var.oidc_audience
    }
  }

  depends_on = [
    google_cloud_run_v2_service_iam_member.scheduler_run_invoker,
  ]
}
