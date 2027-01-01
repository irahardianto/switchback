# GCP Native Spend Caps Module (`spend-caps`)

Provisions three monthly Cloud Billing Budgets for Switchback:

1. **Cloud Run Spend Cap** (`services/152E-C115-5142`, default `$20/mo`)
2. **Gemini API Spend Cap** (`services/AEFD-7695-64FA`, default `$30/mo`)
3. **Project-Wide Alert Budget** (all services, default `$50/mo`, alerts at 50% / 80% / 100%)

## Terraform Provider Gap & `enable-spend-caps.sh`

- **Upstream status:** `spendCap` (`spend_cap`) was merged into `GoogleCloudPlatform/magic-modules` in December 2026 (closing `hashicorp/terraform-provider-google#28575`).
- **Released provider gap:** Released `hashicorp/google` versions (`v6.x`–`v8.12.0`) do **not** yet expose the `spend_cap` HCL block on `google_billing_budget`.
- **REST API constraint:** An existing non-cap budget **cannot** be converted into a spend-cap budget via `PATCH` (`400 FAILED_PRECONDITION`); it must be created with `"spendCap": { "inputState": "CONFIGURED" }` (or deleted and recreated).

### Enabling Enforced Spend Caps

After `terraform apply`, run the companion idempotent script (requires `gcloud`, `jq`, `curl`, and Billing Account Admin / Budgets Editor permissions on a **first-party** GCP billing account):

```bash
chmod +x ./enable-spend-caps.sh
./enable-spend-caps.sh \
  --billing-account "$BILLING_ACCOUNT_ID" \
  --project-number "$GCP_PROJECT_NUMBER" \
  --cloud-run-usd 20 \
  --gemini-usd 30
```

If the script replaces Terraform-created non-cap budgets, run the printed `terraform import` commands so Terraform state points to the new budget resource IDs.

## Hard v1 API Constraints Satisfied by This Module

- `budget_filter.projects`: exactly **1** project (`projects/{project_number}`)
- `budget_filter.services`: exactly **1** eligible service (`services/152E-C115-5142` or `services/AEFD-7695-64FA`)
- `budget_filter.credit_types_treatment = "EXCLUDE_ALL_CREDITS"`
- `budget_filter.calendar_period = "MONTH"`
- `amount.specified_amount` with integer `units >= 0` in account currency (`USD`)
- `threshold_rules`: **exactly 3** `CURRENT_SPEND` thresholds at `0.5`, `0.8`, `1.0`
- `all_updates_rule`: `enable_project_level_recipients = true`, `disable_default_iam_recipients = false`, empty Pub/Sub topic and monitoring notification channels
- `ownership_scope = "ALL_USERS"`
- **Billing account eligibility:** First-party Google Cloud billing accounts only (reseller accounts do not support enforced spend caps).

## Lift-Before-Delete Lifecycle Rule

When a spend cap reaches `spendCap.outputState == "ENFORCED"`, GCP **blocks deletion** of that budget (`terraform destroy` will fail) until the cap is lifted for the next billing period via `PATCH ...?updateMask=spendCap.inputState` with `{"spendCap":{"inputState":"AWAITING_NEXT_PERIOD"}}`.

Use the built-in `--lift` flag before destroying budgets:

```bash
./enable-spend-caps.sh \
  --billing-account "$BILLING_ACCOUNT_ID" \
  --project-number "$GCP_PROJECT_NUMBER" \
  --lift
```

## Future Migration to Native Terraform HCL

Once `hashicorp/google` releases the Dec 2026 `magic-modules` sync (`v8.13.0+`), bump the constraint in `infra/versions.tf` and add the native block inside `google_billing_budget.spend_cap`:

```hcl
spend_cap {
  input_state = "CONFIGURED"
}
```
