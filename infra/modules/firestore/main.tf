locals {
  # Mirrors .agentwork/db_contracts.md §4.2 verbatim (22 composite indexes).
  composite_indexes = {
    users_cron_eligible = {
      collection = "users"
      fields = [
        { field_path = "allowlist_status", order = "ASCENDING" },
        { field_path = "sync_enabled", order = "ASCENDING" },
        { field_path = "last_cron_sync_at", order = "ASCENDING" },
      ]
    }
    activities_by_sport_started_at = {
      collection = "activities"
      fields = [
        { field_path = "sport_category", order = "ASCENDING" },
        { field_path = "started_at", order = "DESCENDING" },
      ]
    }
    activities_by_sport_local_date = {
      collection = "activities"
      fields = [
        { field_path = "sport_category", order = "ASCENDING" },
        { field_path = "local_date", order = "DESCENDING" },
      ]
    }
    activities_unparsed_fit = {
      collection = "activities"
      fields = [
        { field_path = "fit_parsed", order = "ASCENDING" },
        { field_path = "started_at", order = "DESCENDING" },
      ]
    }
    benchmarks_metric_trend_asc = {
      collection = "benchmarks"
      fields = [
        { field_path = "metric_key", order = "ASCENDING" },
        { field_path = "recorded_date", order = "ASCENDING" },
      ]
    }
    benchmarks_metric_latest_desc = {
      collection = "benchmarks"
      fields = [
        { field_path = "metric_key", order = "ASCENDING" },
        { field_path = "recorded_date", order = "DESCENDING" },
      ]
    }
    benchmarks_by_sport_desc = {
      collection = "benchmarks"
      fields = [
        { field_path = "sport_category", order = "ASCENDING" },
        { field_path = "recorded_date", order = "DESCENDING" },
      ]
    }
    plans_by_status_priority = {
      collection = "plans"
      fields = [
        { field_path = "status", order = "ASCENDING" },
        { field_path = "priority_rank", order = "ASCENDING" },
        { field_path = "created_at", order = "DESCENDING" },
      ]
    }
    plans_by_status_kind_target = {
      collection = "plans"
      fields = [
        { field_path = "status", order = "ASCENDING" },
        { field_path = "kind", order = "ASCENDING" },
        { field_path = "target_date", order = "ASCENDING" },
      ]
    }
    workouts_calendar_range = {
      collection = "workouts"
      fields = [
        { field_path = "date", order = "ASCENDING" },
        { field_path = "sort_order", order = "ASCENDING" },
      ]
    }
    workouts_by_status_date = {
      collection = "workouts"
      fields = [
        { field_path = "status", order = "ASCENDING" },
        { field_path = "date", order = "ASCENDING" },
      ]
    }
    workouts_by_plan_date = {
      collection = "workouts"
      fields = [
        { field_path = "plan_id", order = "ASCENDING" },
        { field_path = "date", order = "ASCENDING" },
      ]
    }
    workouts_by_plan_status_date = {
      collection = "workouts"
      fields = [
        { field_path = "plan_id", order = "ASCENDING" },
        { field_path = "status", order = "ASCENDING" },
        { field_path = "date", order = "ASCENDING" },
      ]
    }
    life_events_active_end_date = {
      collection = "life_events"
      fields = [
        { field_path = "active", order = "ASCENDING" },
        { field_path = "end_date", order = "ASCENDING" },
      ]
    }
    proposals_by_status_created = {
      collection = "proposals"
      fields = [
        { field_path = "status", order = "ASCENDING" },
        { field_path = "created_at", order = "DESCENDING" },
      ]
    }
    proposals_pending_expiry = {
      collection = "proposals"
      fields = [
        { field_path = "status", order = "ASCENDING" },
        { field_path = "expires_at", order = "ASCENDING" },
      ]
    }
    proposals_by_sync_job = {
      collection = "proposals"
      fields = [
        { field_path = "sync_job_id", order = "ASCENDING" },
        { field_path = "created_at", order = "DESCENDING" },
      ]
    }
    sync_jobs_by_status = {
      collection = "sync_jobs"
      fields = [
        { field_path = "status", order = "ASCENDING" },
        { field_path = "started_at", order = "DESCENDING" },
      ]
    }
    sync_jobs_by_trigger = {
      collection = "sync_jobs"
      fields = [
        { field_path = "trigger", order = "ASCENDING" },
        { field_path = "started_at", order = "DESCENDING" },
      ]
    }
    sync_jobs_by_trigger_status = {
      collection = "sync_jobs"
      fields = [
        { field_path = "trigger", order = "ASCENDING" },
        { field_path = "status", order = "ASCENDING" },
        { field_path = "started_at", order = "DESCENDING" },
      ]
    }
    coach_conversations_active = {
      collection = "coach_conversations"
      fields = [
        { field_path = "archived", order = "ASCENDING" },
        { field_path = "last_message_at", order = "DESCENDING" },
      ]
    }
    messages_thread_order = {
      collection = "messages"
      fields = [
        { field_path = "created_at", order = "ASCENDING" },
        { field_path = "sequence", order = "ASCENDING" },
      ]
    }
  }

  # Exempt high-cardinality telemetry arrays and encrypted base64 blobs from single-field indexing.
  field_overrides = {
    streams_series = {
      collection = "streams"
      field      = "series"
    }
    secrets_wrapped_dek = {
      collection = "secrets"
      field      = "wrapped_dek_b64"
    }
    secrets_dek_nonce = {
      collection = "secrets"
      field      = "dek_nonce_b64"
    }
    secrets_ciphertext = {
      collection = "secrets"
      field      = "ciphertext_b64"
    }
    secrets_data_nonce = {
      collection = "secrets"
      field      = "data_nonce_b64"
    }
  }
}

resource "google_firestore_database" "default" {
  project                           = var.project_id
  name                              = var.database_id
  location_id                       = var.location_id
  type                              = "FIRESTORE_NATIVE"
  concurrency_mode                  = "PESSIMISTIC"
  app_engine_integration_mode       = "DISABLED"
  point_in_time_recovery_enablement = "POINT_IN_TIME_RECOVERY_DISABLED"
  delete_protection_state           = var.delete_protection_enabled ? "DELETE_PROTECTION_ENABLED" : "DELETE_PROTECTION_DISABLED"
  deletion_policy                   = var.delete_protection_enabled ? "ABANDON" : "DELETE"
}

# Least-privilege server-side access for the Cloud Run runtime service account only.
resource "google_project_iam_member" "runtime_datastore_user" {
  project = var.project_id
  role    = "roles/datastore.user"
  member  = "serviceAccount:${var.runtime_service_account_email}"
}

resource "google_firestore_index" "composite" {
  for_each = var.manage_indexes ? local.composite_indexes : {}

  project     = var.project_id
  database    = google_firestore_database.default.name
  collection  = each.value.collection
  query_scope = "COLLECTION"

  dynamic "fields" {
    for_each = each.value.fields
    content {
      field_path = fields.value.field_path
      order      = fields.value.order
    }
  }
}

resource "google_firestore_field" "exemptions" {
  for_each = var.manage_indexes ? local.field_overrides : {}

  project    = var.project_id
  database   = google_firestore_database.default.name
  collection = each.value.collection
  field      = each.value.field

  # Empty index_config disables single-field indexes for this field.
  index_config {}
}
