resource "google_artifact_registry_repository" "docker" {
  project       = var.project_id
  location      = var.region
  repository_id = var.repository_id
  description   = "Switchback container images (retains last ${var.keep_count} images for 0.5 GB free-tier protection)"
  format        = "DOCKER"
  mode          = "STANDARD_REPOSITORY"

  cleanup_policy_dry_run = false

  cleanup_policies {
    id     = "keep-most-recent"
    action = "KEEP"

    most_recent_versions {
      keep_count = var.keep_count
    }
  }

  cleanup_policies {
    id     = "delete-untagged-stale"
    action = "DELETE"

    condition {
      tag_state  = "UNTAGGED"
      older_than = var.untagged_delete_after
    }
  }

  cleanup_policies {
    id     = "delete-older-tagged"
    action = "DELETE"

    condition {
      tag_state  = "ANY"
      older_than = var.tagged_delete_after
    }
  }
}
