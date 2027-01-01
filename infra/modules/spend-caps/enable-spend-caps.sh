#!/usr/bin/env bash
set -euo pipefail

# Switchback — Idempotent GCP Native Spend Cap Bootstrapper
# Configures enforced Cloud Billing Budgets v1 spendCap budgets for:
#   1. Cloud Run  (services/152E-C115-5142)
#   2. Gemini API (services/AEFD-7695-64FA)
#
# Required until hashicorp/terraform-provider-google ships the Dec 2026
# magic-modules `spend_cap` field. See ./README.md for details.

umask 077

BILLING_ACCOUNT_ID="${BILLING_ACCOUNT_ID:-}"
PROJECT_NUMBER="${GCP_PROJECT_NUMBER:-}"
CLOUD_RUN_USD="${CLOUD_RUN_USD:-20}"
GEMINI_USD="${GEMINI_USD:-30}"
CURRENCY_CODE="${CURRENCY_CODE:-USD}"
NAME_PREFIX="${NAME_PREFIX:-switchback}"
DRY_RUN="false"
LIFT_CAPS="false"

usage() {
  cat <<'EOF'
Usage: enable-spend-caps.sh --billing-account <ID> --project-number <NUM> [OPTIONS]

Required:
  --billing-account <ID>   GCP Billing Account ID (XXXXXX-XXXXXX-XXXXXX)
  --project-number <NUM>   Numeric GCP project number

Options:
  --cloud-run-usd <INT>    Cloud Run monthly cap in CURRENCY (default: 20)
  --gemini-usd <INT>       Gemini API monthly cap in CURRENCY (default: 30)
  --currency <CODE>        ISO-4217 3-letter currency code (default: USD)
  --name-prefix <PREFIX>   Budget displayName prefix (default: switchback)
  --lift                   Lift ENFORCED caps to AWAITING_NEXT_PERIOD before deletion
  --dry-run                Print planned API operations without mutating budgets
  -h, --help               Show this help message
EOF
}

die() {
  printf 'ERROR: %s\n' "$1" >&2
  exit 1
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --billing-account)
      [[ $# -ge 2 ]] || die "--billing-account requires a value"
      BILLING_ACCOUNT_ID="$2"
      shift 2
      ;;
    --project-number)
      [[ $# -ge 2 ]] || die "--project-number requires a value"
      PROJECT_NUMBER="$2"
      shift 2
      ;;
    --cloud-run-usd)
      [[ $# -ge 2 ]] || die "--cloud-run-usd requires a value"
      CLOUD_RUN_USD="$2"
      shift 2
      ;;
    --gemini-usd)
      [[ $# -ge 2 ]] || die "--gemini-usd requires a value"
      GEMINI_USD="$2"
      shift 2
      ;;
    --currency)
      [[ $# -ge 2 ]] || die "--currency requires a value"
      CURRENCY_CODE="$2"
      shift 2
      ;;
    --name-prefix)
      [[ $# -ge 2 ]] || die "--name-prefix requires a value"
      NAME_PREFIX="$2"
      shift 2
      ;;
    --lift)
      LIFT_CAPS="true"
      shift
      ;;
    --dry-run)
      DRY_RUN="true"
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      die "Unknown argument: $1"
      ;;
  esac
done

# Strict boundary input validation
[[ "$BILLING_ACCOUNT_ID" =~ ^[0-9A-Z]{6}-[0-9A-Z]{6}-[0-9A-Z]{6}$ ]] || \
  die "Invalid --billing-account '$BILLING_ACCOUNT_ID' (expected XXXXXX-XXXXXX-XXXXXX)"
[[ "$PROJECT_NUMBER" =~ ^[0-9]+$ ]] || \
  die "Invalid --project-number '$PROJECT_NUMBER' (expected numeric project number)"
[[ "$CLOUD_RUN_USD" =~ ^[0-9]+$ ]] || \
  die "Invalid --cloud-run-usd '$CLOUD_RUN_USD' (expected non-negative integer)"
[[ "$GEMINI_USD" =~ ^[0-9]+$ ]] || \
  die "Invalid --gemini-usd '$GEMINI_USD' (expected non-negative integer)"
[[ "$CURRENCY_CODE" =~ ^[A-Z]{3}$ ]] || \
  die "Invalid --currency '$CURRENCY_CODE' (expected 3-letter uppercase ISO code)"
[[ "$NAME_PREFIX" =~ ^[a-z0-9-]+$ ]] || \
  die "Invalid --name-prefix '$NAME_PREFIX' (expected ^[a-z0-9-]+$)"

for bin in gcloud jq curl; do
  command -v "$bin" >/dev/null 2>&1 || die "Required dependency '$bin' not found in PATH"
done

TMP_DIR="$(mktemp -d)"
AUTH_CFG="${TMP_DIR}/curl-auth.cfg"

cleanup() {
  rm -rf "$TMP_DIR"
}
trap cleanup EXIT

ACCESS_TOKEN="$(gcloud auth print-access-token)"
[[ -n "$ACCESS_TOKEN" ]] || die "Failed to obtain gcloud OAuth access token"

# Store bearer token and quota project header in a 0600 temp config file so credentials never appear in ps/argv.
printf 'header = "Authorization: Bearer %s"\nheader = "x-goog-user-project: %s"\n' "$ACCESS_TOKEN" "$PROJECT_NUMBER" >"$AUTH_CFG"
unset ACCESS_TOKEN

API_BASE="https://billingbudgets.googleapis.com/v1"
PARENT_PATH="billingAccounts/${BILLING_ACCOUNT_ID}"

api_request() {
  local method="$1"
  local url="$2"
  local body_file="${3:-}"
  local resp_file="${TMP_DIR}/resp.json"
  local status

  if [[ -n "$body_file" ]]; then
    status="$(curl -sS -K "$AUTH_CFG" -X "$method" \
      -H "Content-Type: application/json" \
      -o "$resp_file" -w '%{http_code}' \
      --data-binary "@${body_file}" \
      "$url")"
  else
    status="$(curl -sS -K "$AUTH_CFG" -X "$method" \
      -o "$resp_file" -w '%{http_code}' \
      "$url")"
  fi

  if [[ "$status" -lt 200 || "$status" -ge 300 ]]; then
    printf 'HTTP %s from %s %s:\n' "$status" "$method" "$url" >&2
    cat "$resp_file" >&2
    printf '\n' >&2
    return 1
  fi

  cat "$resp_file"
}

list_all_budgets() {
  local page_token=""
  local all_budgets='[]'
  local page_json

  while :; do
    local url="${API_BASE}/${PARENT_PATH}/budgets?pageSize=100"
    if [[ -n "$page_token" ]]; then
      url="${url}&pageToken=${page_token}"
    fi
    page_json="$(api_request GET "$url")"
    all_budgets="$(jq -s '.[0] + (.[1].budgets // [])' <(printf '%s' "$all_budgets") <(printf '%s' "$page_json"))"
    page_token="$(printf '%s' "$page_json" | jq -r '.nextPageToken // empty')"
    [[ -n "$page_token" ]] || break
  done

  printf '%s' "$all_budgets"
}

build_spend_cap_payload() {
  local display_name="$1"
  local service_id="$2"
  local amount_units="$3"

  jq -n \
    --arg display_name "$display_name" \
    --arg project "projects/${PROJECT_NUMBER}" \
    --arg service "$service_id" \
    --arg currency "$CURRENCY_CODE" \
    --arg units "$amount_units" \
    '{
      displayName: $display_name,
      ownershipScope: "ALL_USERS",
      budgetFilter: {
        projects: [$project],
        services: [$service],
        creditTypesTreatment: "EXCLUDE_ALL_CREDITS",
        calendarPeriod: "MONTH"
      },
      amount: {
        specifiedAmount: {
          currencyCode: $currency,
          units: $units
        }
      },
      thresholdRules: [
        { thresholdPercent: 0.5, spendBasis: "CURRENT_SPEND" },
        { thresholdPercent: 0.8, spendBasis: "CURRENT_SPEND" },
        { thresholdPercent: 1.0, spendBasis: "CURRENT_SPEND" }
      ],
      notificationsRule: {
        enableProjectLevelRecipients: true,
        disableDefaultIamRecipients: false
      },
      spendCap: {
        inputState: "CONFIGURED"
      }
    }'
}

lift_budget_cap() {
  local budget_json="$1"
  local name display_name input_state output_state patch_file

  name="$(printf '%s' "$budget_json" | jq -r '.name')"
  display_name="$(printf '%s' "$budget_json" | jq -r '.displayName')"
  input_state="$(printf '%s' "$budget_json" | jq -r '.spendCap.inputState // empty')"
  output_state="$(printf '%s' "$budget_json" | jq -r '.spendCap.outputState // empty')"

  if [[ -z "$input_state" ]]; then
    printf '[SKIP] %s (%s) has no spendCap.\n' "$display_name" "$name"
    return 0
  fi

  if [[ "$input_state" == "AWAITING_NEXT_PERIOD" ]]; then
    printf '[OK]   %s already awaiting next period (outputState=%s).\n' "$display_name" "${output_state:-unknown}"
    return 0
  fi

  if [[ "$DRY_RUN" == "true" ]]; then
    printf '[DRY-RUN] Would PATCH %s?updateMask=spendCap.inputState -> AWAITING_NEXT_PERIOD\n' "$name"
    return 0
  fi

  patch_file="${TMP_DIR}/lift.json"
  printf '{"spendCap":{"inputState":"AWAITING_NEXT_PERIOD"}}\n' >"$patch_file"
  api_request PATCH "${API_BASE}/${name}?updateMask=spendCap.inputState" "$patch_file" >/dev/null
  printf '[LIFTED] %s (%s) -> inputState=AWAITING_NEXT_PERIOD\n' "$display_name" "$name"
}

reconcile_spend_cap() {
  local tf_key="$1"
  local display_name="$2"
  local service_id="$3"
  local target_units="$4"
  local existing_budgets="$5"

  local match_count existing_json existing_name existing_input_state existing_output_state
  local existing_units existing_currency payload_file created_json created_name

  match_count="$(printf '%s' "$existing_budgets" | jq --arg dn "$display_name" '[.[] | select(.displayName == $dn)] | length')"
  if [[ "$match_count" -gt 1 ]]; then
    die "Multiple budgets share displayName '$display_name'. Resolve duplicates manually before re-running."
  fi

  existing_json="$(printf '%s' "$existing_budgets" | jq -c --arg dn "$display_name" '.[] | select(.displayName == $dn)' || true)"

  if [[ "$LIFT_CAPS" == "true" ]]; then
    if [[ -z "$existing_json" ]]; then
      printf '[SKIP] %s does not exist.\n' "$display_name"
      return 0
    fi
    lift_budget_cap "$existing_json"
    return 0
  fi

  if [[ -n "$existing_json" ]]; then
    existing_name="$(printf '%s' "$existing_json" | jq -r '.name')"
    existing_input_state="$(printf '%s' "$existing_json" | jq -r '.spendCap.inputState // empty')"
    existing_output_state="$(printf '%s' "$existing_json" | jq -r '.spendCap.outputState // empty')"
    existing_units="$(printf '%s' "$existing_json" | jq -r '.amount.specifiedAmount.units // "0"')"
    existing_currency="$(printf '%s' "$existing_json" | jq -r '.amount.specifiedAmount.currencyCode // ""')"

    if [[ -n "$existing_input_state" ]]; then
      if [[ "$existing_input_state" == "CONFIGURED" && "$existing_units" == "$target_units" && "$existing_currency" == "$CURRENCY_CODE" ]]; then
        printf '[OK]   %s already configured (%s %s/mo, outputState=%s).\n' \
          "$display_name" "$target_units" "$CURRENCY_CODE" "${existing_output_state:-unknown}"
        return 0
      fi

      if [[ "$DRY_RUN" == "true" ]]; then
        printf '[DRY-RUN] Would PATCH %s to %s %s/mo with spendCap.inputState=CONFIGURED\n' \
          "$existing_name" "$target_units" "$CURRENCY_CODE"
        return 0
      fi

      payload_file="${TMP_DIR}/patch-${tf_key}.json"
      jq -n \
        --arg currency "$CURRENCY_CODE" \
        --arg units "$target_units" \
        '{
          amount: { specifiedAmount: { currencyCode: $currency, units: $units } },
          spendCap: { inputState: "CONFIGURED" }
        }' >"$payload_file"
      api_request PATCH "${API_BASE}/${existing_name}?updateMask=amount.specifiedAmount,spendCap.inputState" "$payload_file" >/dev/null
      printf '[UPDATED] %s -> %s %s/mo (CONFIGURED)\n' "$display_name" "$target_units" "$CURRENCY_CODE"
      return 0
    fi

    # Regular budget cannot be PATCHed into a spendCap budget (400 FAILED_PRECONDITION); replace it.
    if [[ "$DRY_RUN" == "true" ]]; then
      printf '[DRY-RUN] Would DELETE non-cap budget %s and recreate with spendCap.inputState=CONFIGURED (%s %s/mo)\n' \
        "$existing_name" "$target_units" "$CURRENCY_CODE"
      return 0
    fi

    printf '[REPLACE] Deleting non-cap budget %s before creating enforced spend cap...\n' "$existing_name"
    api_request DELETE "${API_BASE}/${existing_name}" >/dev/null
  fi

  if [[ "$DRY_RUN" == "true" ]]; then
    printf '[DRY-RUN] Would POST new spendCap budget %s (%s, %s %s/mo)\n' \
      "$display_name" "$service_id" "$target_units" "$CURRENCY_CODE"
    return 0
  fi

  payload_file="${TMP_DIR}/create-${tf_key}.json"
  build_spend_cap_payload "$display_name" "$service_id" "$target_units" >"$payload_file"
  created_json="$(api_request POST "${API_BASE}/${PARENT_PATH}/budgets" "$payload_file")"
  created_name="$(printf '%s' "$created_json" | jq -r '.name')"
  printf '[CREATED] %s -> %s (%s %s/mo, spendCap=CONFIGURED)\n' \
    "$display_name" "$created_name" "$target_units" "$CURRENCY_CODE"
  printf '          Sync Terraform state if replaced: terraform import '\''module.spend_caps.google_billing_budget.spend_cap["%s"]'\'' '\''%s'\''\n' \
    "$tf_key" "$created_name"
}

EXISTING_BUDGETS="$(list_all_budgets)"

reconcile_spend_cap "cloud_run"  "${NAME_PREFIX}-cloud-run-spend-cap"  "services/152E-C115-5142" "$CLOUD_RUN_USD" "$EXISTING_BUDGETS"
reconcile_spend_cap "gemini_api" "${NAME_PREFIX}-gemini-api-spend-cap" "services/AEFD-7695-64FA" "$GEMINI_USD"    "$EXISTING_BUDGETS"
