output "database_name" {
  description = "Firestore database ID."
  value       = google_firestore_database.default.name
}

output "database_location" {
  description = "Firestore database location ID."
  value       = google_firestore_database.default.location_id
}

output "composite_index_count" {
  description = "Number of composite indexes managed by Terraform."
  value       = length(google_firestore_index.composite)
}
