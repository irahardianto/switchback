terraform {
  required_version = ">= 1.10"

  required_providers {
    google = {
      source  = "hashicorp/google"
      version = "~> 8.0"
    }
    google-beta = {
      source  = "hashicorp/google-beta"
      version = "~> 8.0"
    }
  }

  # Configure remote GCS state before applying in shared/CI environments:
  #   terraform init -backend-config="bucket=<YOUR_TFSTATE_BUCKET>" -backend-config="prefix=switchback/prod"
  # backend "gcs" {}
}
