#!/usr/bin/env bash
# Defense-in-depth structural lint and suppression guard.
#
# Usage:
#   bash scripts/structural-guard.sh [--ci] [--with-smells]
#
# Modes:
#   default (pre-commit): Layer 1 (index-native staged diff scan via `git diff --cached`)
#                         + Layer 2 (full-codebase scan via `git ls-files`)
#   --ci                : Layer 2 (full-codebase scan) only
#   --with-smells       : Also enforce zero Qlty code smells / duplication

set -euo pipefail

CI_MODE=false
WITH_SMELLS=false

usage() {
  cat <<'EOF'
Usage: scripts/structural-guard.sh [--ci] [--with-smells] [--help]

Options:
  --ci           Run Layer 2 full-codebase checks only (skip Layer 1 staged diff scan).
  --with-smells  Also run `qlty smells` and fail if any smells or duplication are reported.
  -h, --help     Show this help message.
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --ci)
      CI_MODE=true
      ;;
    --with-smells)
      WITH_SMELLS=true
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      printf 'structural-guard: unknown option: %s\n' "$1" >&2
      usage >&2
      exit 2
      ;;
  esac
  shift
done

REPO_ROOT="$(git rev-parse --show-toplevel)"
cd "$REPO_ROOT"

FAILURES=0

record_failure() {
  local heading="$1"
  local details="$2"
  printf '\n[structural-guard] FAIL: %s\n' "$heading" >&2
  printf '%s\n' "$details" >&2
  FAILURES=$((FAILURES + 1))
}

# POSIX-awk function for detecting forbidden Rust lint suppressions.
# Matches any non-comment #[allow(...)] / #![allow(...)] / #[expect(...)] /
# #[cfg_attr(..., allow(...))] attribute referencing a forbidden structural,
# hygiene, or blanket lint (including `warnings`).
RUST_FORBIDDEN_AWK_FN='
function rust_violation(line) {
  return (line !~ /^[[:space:]]*\/\// && line ~ /#!?\[[[:space:]]*(cfg_attr\([^)]*,[[:space:]]*)?(allow|expect)[[:space:]]*\(/ && line ~ /(^|[^[:alnum:]_])(too_many_lines|too_many_arguments|cognitive_complexity|type_complexity|struct_excessive_bools|large_enum_variant|clippy::pedantic|clippy::complexity|clippy::all|clippy::dbg_macro|clippy::todo|clippy::unimplemented|clippy::print_stdout|clippy::exit|unsafe_code|warnings)([^[:alnum:]_]|$)/)
}
'

# POSIX-awk function for detecting forbidden Frontend lint/type suppressions.
FRONTEND_SUPPRESSION_AWK_FN='
function frontend_violation(line,    after, rest) {
  if (line ~ /(\/\/|\/\*|\*)[[:space:]]*@ts-(ignore|nocheck)([^[:alnum:]_-]|$)/) {
    return "forbidden @ts-ignore / @ts-nocheck directive"
  }
  if (match(line, /(\/\/|\/\*|\*|<!--)[[:space:]]*eslint-disable(-next-line|-line)?/)) {
    after = substr(line, RSTART + RLENGTH)
    rest = after
    sub(/(\*\/|-->|--).*$/, "", rest)
    gsub(/^[[:space:]]+|[[:space:]]+$/, "", rest)
    if (rest == "") {
      return "blanket eslint-disable without explicit rule name"
    }
    if (rest ~ /(@typescript-eslint\/no-explicit-any|@typescript-eslint\/no-unsafe-(assignment|call|member-access|return)|no-floating-promises|no-unsafe-assignment|no-unnecessary-condition|@typescript-eslint\/max-params|vue\/no-v-html|switchback\/|(^|[^[:alnum:]_\/-])(complexity|max-depth|max-lines-per-function|max-params|no-restricted-syntax)([^[:alnum:]_-]|$))/) {
      return "forbidden eslint-disable rule suppression"
    }
    if (after !~ /--[[:space:]]*SUPPRESS:[[:space:]]*[^[:space:]]/) {
      return "eslint-disable missing -- SUPPRESS: rationale"
    }
  }
  return ""
}
'

check_staged_rust_suppressions() {
  local matches
  matches="$(
    git diff --cached -U0 --no-color -- ':(glob)apps/backend/crates/**/*.rs' |
      awk "
        ${RUST_FORBIDDEN_AWK_FN}
        /^\+\+\+ b\// { file = substr(\$0, 7); next }
        /^\+/ && !/^\+\+\+/ {
          line = substr(\$0, 2)
          if (rust_violation(line)) {
            printf \"%s: %s\\n\", file, line
          }
        }
      "
  )"
  if [ -n "$matches" ]; then
    record_failure \
      "Layer 1 (staged Rust diff): forbidden Clippy or unsafe_code suppression introduced" \
      "$matches"
  fi
}

check_staged_frontend_suppressions() {
  local matches
  matches="$(
    git diff --cached -U0 --no-color -- \
      ':(glob)apps/frontend/src/**/*.ts' \
      ':(glob)apps/frontend/src/**/*.tsx' \
      ':(glob)apps/frontend/src/**/*.vue' \
      ':(exclude)apps/frontend/src/repoPolicy.spec.ts' |
      awk "
        ${FRONTEND_SUPPRESSION_AWK_FN}
        /^\+\+\+ b\// { file = substr(\$0, 7); next }
        /^\+/ && !/^\+\+\+/ {
          line = substr(\$0, 2)
          reason = frontend_violation(line)
          if (reason != \"\") {
            printf \"%s: (%s) %s\\n\", file, reason, line
          }
        }
      "
  )"
  if [ -n "$matches" ]; then
    record_failure \
      "Layer 1 (staged frontend diff): forbidden ESLint or TypeScript suppression introduced" \
      "$matches"
  fi
}

check_codebase_rust_suppressions() {
  local files=()
  local file
  while IFS= read -r -d '' file; do
    if [ -f "$file" ]; then
      files+=("$file")
    fi
  done < <(git ls-files -z --cached --others --exclude-standard -- ':(glob)apps/backend/crates/**/*.rs')

  if [ "${#files[@]}" -eq 0 ]; then
    return 0
  fi

  local matches
  matches="$(
    awk "
      ${RUST_FORBIDDEN_AWK_FN}
      rust_violation(\$0) {
        printf \"%s:%d: %s\\n\", FILENAME, FNR, \$0
      }
    " "${files[@]}"
  )"
  if [ -n "$matches" ]; then
    record_failure \
      "Layer 2 (codebase Rust scan): forbidden Clippy or unsafe_code suppression found" \
      "$matches"
  fi
}

check_codebase_frontend_suppressions() {
  local files=()
  local file
  while IFS= read -r -d '' file; do
    if [ -f "$file" ]; then
      files+=("$file")
    fi
  done < <(
    git ls-files -z --cached --others --exclude-standard -- \
      ':(glob)apps/frontend/src/**/*.ts' \
      ':(glob)apps/frontend/src/**/*.tsx' \
      ':(glob)apps/frontend/src/**/*.vue' \
      ':(exclude)apps/frontend/src/repoPolicy.spec.ts'
  )

  if [ "${#files[@]}" -eq 0 ]; then
    return 0
  fi

  local matches
  matches="$(
    awk "
      ${FRONTEND_SUPPRESSION_AWK_FN}
      {
        reason = frontend_violation(\$0)
        if (reason != \"\") {
          printf \"%s:%d: (%s) %s\\n\", FILENAME, FNR, reason, \$0
        }
      }
    " "${files[@]}"
  )"
  if [ -n "$matches" ]; then
    record_failure \
      "Layer 2 (codebase frontend scan): forbidden ESLint or TypeScript suppression found" \
      "$matches"
  fi
}

check_rust_allow_rationales() {
  local files=()
  local file
  while IFS= read -r -d '' file; do
    if [ -f "$file" ]; then
      files+=("$file")
    fi
  done < <(
    git ls-files -z --cached --others --exclude-standard -- \
      ':(glob)apps/backend/crates/*/src/**/*.rs' \
      ':(exclude,glob)**/*_test.rs'
  )

  if [ "${#files[@]}" -eq 0 ]; then
    return 0
  fi

  # POSIX-compatible awk (avoids gawk-only ENDFILE).
  # Every production #[allow(clippy::...)] / #[expect(clippy::...)] before #[cfg(test)]
  # must carry a `// ALLOW:` rationale on the same, preceding, or immediately following line.
  local matches
  matches="$(
    awk '
      FNR == 1 {
        if (pending_line > 0) {
          printf "%s:%d: %s\n", prev_file, pending_line, pending_text
          pending_line = 0
          pending_text = ""
        }
        in_test = 0
        prev_line = ""
        prev_file = FILENAME
      }
      {
        if ($0 ~ /^[[:space:]]*#\[cfg\(test\)\]/) {
          in_test = 1
        }
        if (pending_line > 0) {
          if ($0 !~ /\/\/[[:space:]]*ALLOW:/) {
            printf "%s:%d: %s\n", FILENAME, pending_line, pending_text
          }
          pending_line = 0
          pending_text = ""
        }
        if (!in_test && $0 ~ /#!?\[(allow|expect)\([^)]*clippy::/) {
          if ($0 !~ /\/\/[[:space:]]*ALLOW:/ && prev_line !~ /\/\/[[:space:]]*ALLOW:/) {
            pending_line = FNR
            pending_text = $0
          }
        }
        prev_line = $0
      }
      END {
        if (pending_line > 0) {
          printf "%s:%d: %s\n", prev_file, pending_line, pending_text
        }
      }
    ' "${files[@]}"
  )"
  if [ -n "$matches" ]; then
    record_failure \
      "Layer 2 (Rust allow rationale): production #[allow(clippy::...)] missing '// ALLOW:' rationale" \
      "$matches"
  fi
}

check_rust_workspace_lints() {
  local manifests=()
  local manifest
  while IFS= read -r -d '' manifest; do
    if [ -f "$manifest" ]; then
      manifests+=("$manifest")
    fi
  done < <(git ls-files -z --cached --others --exclude-standard -- ':(glob)apps/backend/crates/*/Cargo.toml')

  if [ "${#manifests[@]}" -eq 0 ]; then
    record_failure \
      "Layer 2 (workspace lints): no crate manifests found under apps/backend/crates/*/Cargo.toml" \
      "Expected at least one workspace member crate manifest."
  else
    local missing_inherit=""
    for manifest in "${manifests[@]}"; do
      if ! awk '
        /^\[lints\][[:space:]]*$/ { in_lints = 1; next }
        /^\[/ { in_lints = 0 }
        in_lints && /^[[:space:]]*workspace[[:space:]]*=[[:space:]]*true([[:space:]]*(#.*)?)?$/ { found = 1 }
        END { exit(found ? 0 : 1) }
      ' "$manifest"; then
        missing_inherit="${missing_inherit}${manifest}: missing [lints] workspace = true"$'\n'
      fi
    done
    if [ -n "$missing_inherit" ]; then
      record_failure \
        "Layer 2 (workspace lint inheritance): crate manifest(s) missing '[lints] workspace = true'" \
        "${missing_inherit%$'\n'}"
    fi
  fi

  local root_manifest="apps/backend/Cargo.toml"
  if [ ! -f "$root_manifest" ]; then
    record_failure \
      "Layer 2 (workspace lints): root manifest missing" \
      "Expected ${root_manifest} to exist."
    return 0
  fi

  local missing_lints
  missing_lints="$(
    awk '
      BEGIN {
        required[1] = "too_many_lines"
        required[2] = "too_many_arguments"
        required[3] = "cognitive_complexity"
        required[4] = "type_complexity"
        required[5] = "struct_excessive_bools"
        required[6] = "large_enum_variant"
        required[7] = "dbg_macro"
        required[8] = "todo"
        required[9] = "unimplemented"
        required[10] = "print_stdout"
        required[11] = "exit"
        req_count = 11
      }
      /^\[workspace\.lints\.clippy\][[:space:]]*$/ { in_clippy = 1; next }
      /^\[/ { in_clippy = 0 }
      in_clippy {
        for (i = 1; i <= req_count; i++) {
          name = required[i]
          if ($0 ~ "^[[:space:]]*" name "[[:space:]]*=[[:space:]]*(\"deny\"|\\{[^}]*level[[:space:]]*=[[:space:]]*\"deny\")") {
            found[name] = 1
          }
        }
      }
      END {
        for (i = 1; i <= req_count; i++) {
          name = required[i]
          if (!found[name]) {
            printf "%s: missing %s = { level = \"deny\", ... } under [workspace.lints.clippy]\n", FILENAME, name
          }
        }
      }
    ' "$root_manifest"
  )"
  if [ -n "$missing_lints" ]; then
    record_failure \
      "Layer 2 (workspace structural lints): required Clippy deny lints missing or downgraded" \
      "$missing_lints"
  fi
}

check_qlty_smells() {
  if ! command -v qlty >/dev/null 2>&1; then
    record_failure \
      "Qlty smells check: qlty CLI not found on PATH" \
      "Install Qlty CLI (https://qlty.sh) or run inside CI."
    return 0
  fi

  local output
  if [ "$CI_MODE" = true ]; then
    output="$(qlty smells --all --quiet --no-snippets --no-upgrade-check)"
  else
    output="$(qlty smells --quiet --no-snippets --no-upgrade-check)"
  fi

  if [ -n "$output" ]; then
    record_failure \
      "Qlty smells check: code smells or duplication detected" \
      "$output"
  fi
}

if [ "$CI_MODE" = false ]; then
  check_staged_rust_suppressions
  check_staged_frontend_suppressions
fi

check_codebase_rust_suppressions
check_codebase_frontend_suppressions
check_rust_allow_rationales
check_rust_workspace_lints

if [ "$WITH_SMELLS" = true ]; then
  check_qlty_smells
fi

if [ "$FAILURES" -gt 0 ]; then
  printf '\n[structural-guard] Blocked with %d policy violation group(s). Refactor instead of suppressing structural lints.\n' "$FAILURES" >&2
  exit 1
fi

printf '[structural-guard] All structural lint and suppression checks passed.\n'
