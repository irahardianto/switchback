locals {
  spend_cap_thresholds = [0.5, 0.8, 1.0]

  spend_cap_budgets = {
    cloud_run = {
      display_name = "${var.name_prefix}-cloud-run-spend-cap"
      service_id   = "services/152E-C115-5142"
      cap_usd      = var.cloud_run_cap_usd
    }
    gemini_api = {
      display_name = "${var.name_prefix}-gemini-api-spend-cap"
      service_id   = "services/AEFD-7695-64FA"
      cap_usd      = var.gemini_cap_usd
    }
  }
}

# Service-scoped budgets adhering strictly to GCP Billing Budgets v1 spendCap constraints.
# Note: hashicorp/google v6.x-v8.12.0 does not yet expose the `spend_cap` HCL block
# merged into magic-modules in Dec 2026; run ./enable-spend-caps.sh after apply to
# enforce `"spendCap": { "inputState": "CONFIGURED" }` via the v1 REST API.
resource "google_billing_budget" "spend_cap" {
  for_each = local.spend_cap_budgets

  billing_account = var.billing_account_id
  display_name    = each.value.display_name
  ownership_scope = "ALL_USERS"

  budget_filter {
    projects               = ["projects/${var.project_number}"]
    services               = [each.value.service_id]
    credit_types_treatment = "EXCLUDE_ALL_CREDITS"
    calendar_period        = "MONTH"
  }

  amount {
    specified_amount {
      currency_code = var.currency_code
      units         = tostring(each.value.cap_usd)
    }
  }

  dynamic "threshold_rules" {
    for_each = local.spend_cap_thresholds
    content {
      threshold_percent = threshold_rules.value
      spend_basis       = "CURRENT_SPEND"
    }
  }

  all_updates_rule {
    enable_project_level_recipients  = true
    disable_default_iam_recipients   = false
    monitoring_notification_channels = []
  }
}

# Project-wide alert budget covering ancillary services (Firestore, Trace, Artifact Registry, etc.).
resource "google_billing_budget" "project_alert" {
  billing_account = var.billing_account_id
  display_name    = "${var.name_prefix}-project-alert-budget"
  ownership_scope = "ALL_USERS"

  budget_filter {
    projects               = ["projects/${var.project_number}"]
    credit_types_treatment = "EXCLUDE_ALL_CREDITS"
    calendar_period        = "MONTH"
  }

  amount {
    specified_amount {
      currency_code = var.currency_code
      units         = tostring(var.project_alert_budget_usd)
    }
  }

  dynamic "threshold_rules" {
    for_each = local.spend_cap_thresholds
    content {
      threshold_percent = threshold_rules.value
      spend_basis       = "CURRENT_SPEND"
    }
  }

  all_updates_rule {
    enable_project_level_recipients  = true
    disable_default_iam_recipients   = false
    monitoring_notification_channels = var.alert_notification_channels
  }
}
