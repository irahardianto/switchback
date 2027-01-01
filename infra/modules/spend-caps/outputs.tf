output "spend_cap_budget_names" {
  description = "Resource names of the service-scoped spend-cap-eligible budgets."
  value       = { for k, v in google_billing_budget.spend_cap : k => v.name }
}

output "project_alert_budget_name" {
  description = "Resource name of the project-wide alert budget."
  value       = google_billing_budget.project_alert.name
}
