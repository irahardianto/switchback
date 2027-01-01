# Switchback GCP Infrastructure (Terraform)

Zero-idle-cost, least-privilege GCP infrastructure for Switchback (`Cloud Run v2`, `Firebase`, `Firestore Native`, `Secret Manager`, `Cloud Scheduler`, `Artifact Registry`, `GitHub WIF`, and `Native Spend Caps`) defaulting to Singapore (`asia-southeast1` / `Asia/Singapore`).

## Modules

| Module | Purpose |
| :--- | :--- |
| [`artifact-registry`](./modules/artifact-registry) | Docker repository with keep-last-3 cleanup policy (`0.5 GB` free tier protection). |
| [`cloud-run`](./modules/cloud-run) | `google_cloud_run_v2_service` (`min=0`, `max=2`, `512Mi`, `60s`), non-privileged SA, Secret Manager bindings, strict env config, and optional `AI_*_MODEL` overrides. |
| [`firebase`](./modules/firebase) | Attaches Firebase inline to `var.project_id` (`google-beta` with `user_project_override`), registers the Web App (`Switchback Web`), and exports public `firebase_web_config` (`VITE_FIREBASE_*`). |
| [`firestore`](./modules/firestore) | `(default)` `FIRESTORE_NATIVE` database, `roles/datastore.user` binding, 22 composite indexes + 5 `fieldOverrides`. |
| [`scheduler`](./modules/scheduler) | Morning (`0 4 * * *`) and evening (`0 20 * * *`) OIDC jobs calling `/internal/cron/sync` (default `Asia/Singapore`). |
| [`github-wif`](./modules/github-wif) | Keyless GitHub Actions OIDC Workload Identity Pool & Provider restricted to `owner/repo` (plus optional `github_repository_id`), splitting `prod_deploy` (`refs/heads/main` + `production` env, including `roles/serviceusage.serviceUsageConsumer` for Firebase CLI) and `pr_preview` (read-only on prod; Hosting admin only when isolated `pr_preview_project_id` is set). |
| [`spend-caps`](./modules/spend-caps) | Cloud Run (`$20/mo`) & Gemini API (`$30/mo`) cap-compliant budgets + `$50/mo` project alert + `enable-spend-caps.sh`. |

## Prerequisites

1. **Terraform `>= 1.10`** (`hashicorp/google ~> 8.0` and `hashicorp/google-beta ~> 8.0`) and `gcloud` CLI authenticated with permissions to enable APIs, attach Firebase inline, manage IAM, and manage Billing Budgets.
2. **Secret Manager values populated BEFORE first `cloud-run` apply:**
   Cloud Run v2 requires every referenced Secret Manager secret (`MASTER_KEK_BASE64` pinned to explicit numeric `master_kek_secret_version`, default `"1"`) to contain that version when a revision deploys. After creating the secret shells (or targeting `module.cloud_run.google_secret_manager_secret.secrets` first), upload `MASTER_KEK_BASE64`:
   ```bash
   # Target secret shells first on a fresh project
   terraform apply -target=google_project_service.apis -target=module.cloud_run.google_secret_manager_secret.secrets

   # Generate a 32-byte AES-256-GCM master KEK (never store in tfvars!)
   openssl rand -base64 32 | tr -d '\n' | gcloud secrets versions add switchback-master-kek --data-file=- --project="$PROJECT_ID"
   ```
   If you enable `enable_default_jev_key_secret`, `enable_default_gemini_key_secret`, or `enable_default_openrouter_key_secret`, add a version to each corresponding secret (and set its explicit numeric `default_*_key_secret_version`, default `"1"`) before the full `terraform apply`.

## Quickstart (Singapore `asia-southeast1`)

`region`, `firestore_location` (`asia-southeast1`), and `scheduler_timezone` (`Asia/Singapore`) default to Singapore. Firebase is attached **inline** to `var.project_id` (no separate Firebase GCP project is created).

```bash
cd infra
cp terraform.tfvars.example terraform.tfvars
# Edit terraform.tfvars (git-ignored)

terraform init
terraform plan
terraform apply
```

### Inline Firebase Outputs

After `terraform apply`, retrieve the registered Web App config for frontend builds (`VITE_FIREBASE_*`):

```bash
terraform output -raw firebase_web_app_id
terraform output -json firebase_web_config
```

Note: Firebase Web SDK config keys (`api_key`, `auth_domain`, `storage_bucket`, `messaging_sender_id`, `app_id`) are public client identifiers (not server secrets). Enable Google Sign-In in Firebase Authentication for `var.project_id` before first login.

### GitHub Actions WIF Outputs

After `terraform apply`, configure your GitHub repository variables from the Terraform outputs:

- `GCP_WORKLOAD_IDENTITY_PROVIDER`: `$(terraform output -raw github_wif_provider_name)`
- `GCP_PROD_DEPLOY_SA`: `$(terraform output -raw prod_deploy_service_account_email)` (Cloud Run, Artifact Registry, runtime `ServiceAccountUser`, Firebase Hosting, Firestore Rules, Firestore Indexes, and `serviceUsageConsumer` — restricted to `prod_deploy_ref` + `prod_deploy_environment`)
- `GCP_PR_PREVIEW_SA`: `$(terraform output -raw pr_preview_service_account_email)` (Read-only `roles/firebasehosting.viewer` on prod; `roles/firebasehosting.admin` only if an isolated non-prod `pr_preview_project_id` and GitHub `FIREBASE_PREVIEW_PROJECT_ID` variable are configured)

### Enable Enforced Native GCP Spend Caps

See [`modules/spend-caps/README.md`](./modules/spend-caps/README.md) for the `hashicorp/google` `spend_cap` provider gap and run:

```bash
./modules/spend-caps/enable-spend-caps.sh \
  --billing-account "$BILLING_ACCOUNT_ID" \
  --project-number "$(terraform output -raw project_number)" \
  --cloud-run-usd 20 \
  --gemini-usd 30
```

## Firestore Index Ownership (Drift Avoidance)

`manage_firestore_indexes_in_terraform` defaults to `true`, provisioning all 22 composite indexes and 5 `fieldOverrides` from `.agentwork/db_contracts.md`. If you prefer `firebase deploy --only firestore:indexes` in CI, set `manage_firestore_indexes_in_terraform = false` so only **one** tool manages indexes.

## Verification

```bash
terraform fmt -check -recursive
terraform init -backend=false
terraform validate
bash -n modules/spend-caps/enable-spend-caps.sh
```
