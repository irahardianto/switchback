output "job_names" {
  description = "Map of sync slot to Cloud Scheduler job name."
  value       = { for k, v in google_cloud_scheduler_job.sync : k => v.name }
}

output "job_ids" {
  description = "Map of sync slot to Cloud Scheduler job resource ID."
  value       = { for k, v in google_cloud_scheduler_job.sync : k => v.id }
}
