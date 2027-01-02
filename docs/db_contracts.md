# Switchback — Cloud Firestore Database Contract (`DES-DB`)

> **Status:** FROZEN v1.0.0  
> **Database:** Cloud Firestore (Native mode), database ID `(default)`  
> **Access Protocol:** Official Firestore v1 REST API via `reqwest` (`rustls`) — compatible with `FIRESTORE_EMULATOR_HOST`  
> **Owner:** `@database-expert`  
> **Consumers:** `SC-GOV` (materializes `firestore.rules` & `firestore.indexes.json`), `SC-INFRA` (`infra/modules/firestore`), `SC-0-BE`, `SC-BE-SYNC-TEL`, `SC-BE-PLAN-PROP`, `SC-BE-COACH`, `SC-DOCS` (ADR-0003)  
> **Boundary Note:** This document is a design contract only. Do **not** treat it as deployed config; `SC-GOV` materializes the verbatim `firestore.rules` and `firestore.indexes.json` files at the repository root.

---

## 1. Architecture, Isolation & Hierarchy Overview

Switchback uses **strict per-user tenant isolation** under `/users/{uid}/...` with zero cross-user `collectionGroup` queries in v1. All application reads and writes execute server-side through the Rust/Axum Cloud Run API authenticating as a least-privilege service account (`roles/datastore.user`).

- **No gRPC / `firestore` crate:** Uses Firestore v1 REST JSON over TLS (`rustls`), eliminating `protoc`, `tonic`, `prost`, and `gcloud-sdk` bloat while retaining full parity with the local Firebase Firestore Emulator (`FIRESTORE_EMULATOR_HOST`).
- **No direct client SDK DB access (v1):** The Vue 3 frontend uses `firebase/app` + `firebase/auth` exclusively for Google Sign-In and ID tokens; `firestore.rules` denies all client SDK reads and writes by default (see [§5](#5-security-rules-firestorerules-specification)).
- **Denormalization discipline:** Entities start normalized (one collection per aggregate root). The **only** intentional denormalizations are documented inline:
  1. `ReadinessSnapshot` embedded inside `/users/{uid}/wellness/{YYYY-MM-DD}` (`readiness` map) to load daily wellness + readiness in 1 read.
  2. `workouts/{workoutId}.plan_priority` mirrored from parent `plans/{planId}` to render unified daily schedules and evaluate adaptation priority without N+1 plan lookups.
  3. `users/{uid}.providers.{provider}` non-secret status summary mirrored from `secrets/{provider}` so Settings UI never reads the `secrets` subcollection.
  4. `activities/{activityId}` summary metrics + bounded `laps` summary so list/detail screens avoid loading `streams/*` chunks.
  5. `usage_monthly/{YYYY-MM}` aggregate counters updated via atomic `increment` transforms.

### Collection Hierarchy

```mermaid
flowchart TB
    Root["Firestore Root (Native Mode)"]
    Root --> Users["/users/{uid}"]
    Root --> System["/system/{docId} (allowlist, config)"]

    Users --> Secrets["/secrets/{provider}\n(AES-256-GCM envelope)"]
    Users --> Wellness["/wellness/{YYYY-MM-DD}\n(DailyWellness + ReadinessSnapshot)"]
    Users --> Activities["/activities/{activityId}\n({provider}__{provider_activity_id})"]
    Activities --> Streams["/streams/{chunk_NNNN}\n(<=600 samples, unindexed series)"]
    Users --> Physio["/physio_zones/current\n(singleton zones + biometrics)"]
    Users --> Benchmarks["/benchmarks/{YYYY-MM-DD}__{metric_key}"]
    Users --> Plans["/plans/{planId}"]
    Users --> Workouts["/workouts/{workoutId}"]
    Users --> LifeEvents["/life_events/{eventId}"]
    Users --> Proposals["/proposals/{proposalId}"]
    Users --> SyncJobs["/sync_jobs/{jobId}"]
    Users --> SyncLocks["/sync_locks/current\n(singleton lease)"]
    Users --> Convs["/coach_conversations/{conversationId}"]
    Convs --> Msgs["/messages/{messageId}"]
    Users --> Usage["/usage_monthly/{YYYY-MM}\n(atomic micro-USD & token counters)"]
```

---

## 2. Collection & Document Schema Contracts

Every document includes these baseline audit/evolution fields:
- `id`: `stringValue` — matches the final document ID segment (simplifies Serde mapping & pagination cursor construction).
- `schema_version`: `integerValue` — currently `"1"`.
- `created_at`: `timestampValue` — UTC RFC 3339, set on insert, never mutated.
- `updated_at`: `timestampValue` — UTC RFC 3339, updated on every mutation.

All IDs interpolated into Firestore REST paths **must** match the strict allowlist regex `^[A-Za-z0-9_-]{1,128}$` and reject `.`, `..`, `/`, and reserved `__.*__` names.

---

### 2.1 `/users/{uid}` — User Profile, Preferences & Provider Metadata

- **Document ID:** Firebase Auth `uid` (`^[A-Za-z0-9_-]{1,128}$`).
- **Cardinality:** 1 per allowlisted user.

| Field | Firestore Type | Null? | Constraints / Values | Description |
| :--- | :--- | :--- | :--- | :--- |
| `id` | `stringValue` | No | `== uid` | Firebase Auth UID. |
| `email` | `stringValue` | No | Lowercase trimmed RFC 5322 email | Verified Google Sign-In email (display/audit; auth checks token + allowlist). |
| `display_name` | `stringValue` | Yes | Max 120 chars | Profile display name. |
| `allowlist_status` | `stringValue` | No | `"allowed" \| "revoked" \| "pending"` | Server-written mirror; never sole auth gate without allowlist check. |
| `timezone` | `stringValue` | No | Valid IANA TZ (`chrono-tz`), default `"UTC"` | Governs `YYYY-MM-DD` local dates & cron schedule. |
| `units` | `stringValue` | No | `"metric" \| "imperial"`, default `"metric"` | Display preference only; stored telemetry is always SI/metric. |
| `theme` | `stringValue` | No | `"light" \| "dark" \| "system"`, default `"light"` | Light-first UI preference. |
| `sync_enabled` | `booleanValue` | No | Default `true` | Enables scheduled cron syncs for this user. |
| `sync_cadence` | `mapValue` | No | `{ times_local: string[], backfill_days: int, auto_fit_parse: bool }` | Default `times_local: ["04:00", "20:00"]` (strict `^([01]\d\|2[0-3]):[0-5]\d$`, max 4 entries), `backfill_days: 90` (`1..=365`), `auto_fit_parse: true`. |
| `last_cron_sync_at` | `timestampValue` | Yes | UTC RFC 3339 | Timestamp of last completed/attempted cron sync. |
| `last_cron_slot` | `stringValue` | Yes | `YYYY-MM-DDTHH` in user local TZ | Prevents duplicate cron trigger in same local hour. |
| `enabled_metrics` | `arrayValue<string>` | No | Subset of allowlist | Default: `["sleep","hrv","rhr","body_battery","stress","spo2","vo2_max","weight","strength_load"]`. |
| `enabled_sports` | `arrayValue<string>` | No | Subset of allowlist | Default: `["running","cycling","swimming","triathlon","strength"]`. |
| `active_llm_provider` | `stringValue` | No | `"gemini" \| "openrouter" \| "server_default"` | Preferred Layer 3 provider (falls back only if configured). |
| `providers` | `mapValue` | No | Keys: `garmin_personal_api`, `typesafe_jev`, `gemini`, `openrouter` | Non-secret metadata per provider: `{ configured: bool, masked_suffix: string\|null, region: "global"\|"cn"\|null, model_override: string\|null, status: "active"\|"error"\|"unconfigured", last_error_code: string\|null, updated_at: timestamp }`. |
| `backfill` | `mapValue` | Yes | Optional progressive multi-year backfill state | Absent on legacy docs (decodes to `None`); see sub-schema below. |
| `schema_version` | `integerValue` | No | `"1"` | Schema version. |
| `created_at` | `timestampValue` | No | UTC | Creation timestamp. |
| `updated_at` | `timestampValue` | No | UTC | Last update timestamp. |

#### Optional `backfill` Map Schema (`/users/{uid}.backfill`)

| Sub-Field | Firestore Type | Null? | Constraints / Values | Description |
| :--- | :--- | :--- | :--- | :--- |
| `horizon_days` | `integerValue` | No | `42 \| 90 \| 365 \| 1095 \| 1825` | Selected lookback horizon preset in days. |
| `status` | `stringValue` | No | `"idle" \| "in_progress" \| "paused" \| "completed" \| "cancelled"` | Current backfill lifecycle status. |
| `backfill_target_date` | `stringValue` | No | `^\d{4}-\d{2}-\d{2}$` | Oldest inclusive local calendar date targeted by this backfill. |
| `backfill_cursor_date` | `stringValue` | Yes | `^\d{4}-\d{2}-\d{2}$` or `nullValue` | Inclusive end date of the next historical chunk (`null` when completed/cancelled/idle). |
| `background_assist` | `booleanValue` | No | Default `true` for `horizon_days > 42`, `false` for `42` | Enables scheduled cron ticks to advance 1 bounded 30-day chunk when `in_progress`. |
| `chunks_completed` | `integerValue` | No | `>= 0` | Count of historical chunks completed in the current sequence. |
| `chunks_total` | `integerValue` | No | `>= 0` | Estimated total historical chunks for the selected horizon. |
| `activities_imported` | `integerValue` | No | `>= 0` | Cumulative activities upserted by historical backfill chunks. |
| `wellness_days_imported` | `integerValue` | No | `>= 0` | Cumulative wellness days upserted by historical backfill chunks. |
| `earliest_synced_date` | `stringValue` | Yes | `^\d{4}-\d{2}-\d{2}$` or `nullValue` | Earliest local calendar date covered by completed historical or baseline sync. |
| `updated_at` | `timestampValue` | No | UTC RFC 3339 | Timestamp of the last backfill state transition or chunk advancement. |

- **Backward-compatible decode:** Missing, `nullValue`, or malformed `backfill` maps (including unrecognized `horizon_days` or `status` values) decode safely to `None` without failing user reads. Legacy `sync_cadence.backfill_days` remains preserved for existing readers.
- **Narrow persistence (`update_backfill_state`):** Mutations write only `backfill` and `updated_at` via `upsert_document` with `updateMask.fieldPaths = ["backfill", "updated_at"]`, preventing full-document overwrite races against profile or settings updates.

> **SSRF Invariant:** `providers.garmin_personal_api.region` is strictly an enum (`"global"` → `https://personal.connectapi.garmin.com`, `"cn"` → `https://personal.connectapi.garmin.cn`). Arbitrary base URLs are never accepted from users or stored in Firestore.

---

### 2.2 `/users/{uid}/secrets/{provider}` — BYOK Envelope-Encrypted Secrets

- **Document ID:** Allowlisted enum: `garmin_personal_api`, `typesafe_jev`, `gemini`, `openrouter`.
- **Access:** **Server-only** (Cloud Run IAM). **Strictly denied** to all client SDKs. Never logged, never returned in API responses.
- **Garmin JWT rule:** Exchanged Garmin short-lived JWTs (`~24h`) are **never** persisted to Firestore; they live only in bounded in-memory cache with 1h proactive refresh. Only the static `personalApiToken` is envelope-encrypted here.

| Field | Firestore Type | Null? | Constraints | Description |
| :--- | :--- | :--- | :--- | :--- |
| `id` | `stringValue` | No | `== provider` | Matches doc ID. |
| `provider` | `stringValue` | No | `"garmin_personal_api" \| "typesafe_jev" \| "gemini" \| "openrouter"` | Provider key identifier. |
| `wrapped_dek_b64` | `stringValue` | No | RFC 4648 base64 (`stringValue`, **not** `bytesValue`) | 32-byte random DEK encrypted with AES-256-GCM under master KEK (includes 16-byte tag → 48 bytes decoded). |
| `dek_nonce_b64` | `stringValue` | No | RFC 4648 base64, 12 bytes decoded | Unique OS-CSPRNG 96-bit nonce for KEK wrapping. |
| `ciphertext_b64` | `stringValue` | No | RFC 4648 base64, max 16 KiB | Secret payload JSON (e.g. `{"api_key":"..."}`) encrypted with AES-256-GCM under plaintext DEK (includes 16-byte tag). |
| `data_nonce_b64` | `stringValue` | No | RFC 4648 base64, 12 bytes decoded | Unique OS-CSPRNG 96-bit nonce for data encryption. |
| `aad_version` | `integerValue` | No | `"1"` | Identifies AAD canonical format bound into **both** wrap & data GCM tags. |
| `kek_id` | `stringValue` | No | e.g. `"kek-v1"` (max 128 chars) | Secret Manager KEK version identifier for key rotation. |
| `masked_suffix` | `stringValue` | No | Max 12 chars, e.g. `"••••9a2f"` | Display hint only; empty string `""` if raw key length `< 8`. |
| `key_expires_at` | `timestampValue` | Yes | UTC RFC 3339 | Optional user-recorded expiry (e.g., Garmin 30/90/180/365d token expiry). |
| `last_verified_at` | `timestampValue` | Yes | UTC RFC 3339 | Last successful live auth check / sync. |
| `schema_version` | `integerValue` | No | `"1"` | Schema version. |
| `created_at` | `timestampValue` | No | UTC | First stored timestamp. |
| `updated_at` | `timestampValue` | No | UTC | Last write/rotation timestamp. |

**Mandatory AAD Binding (`aad_version = 1`):**
- Canonical UTF-8 bytes passed as AAD to AES-256-GCM:
  - Wrap AAD: `switchback:dek:v1:{uid}:{provider}:{kek_id}`
  - Data AAD: `switchback:secret:v1:{uid}:{provider}:{kek_id}`
- Binding `uid`, `provider`, and `kek_id` prevents cross-user or cross-provider ciphertext swapping even with database write tampering.
- All four `*_b64` fields are exempted from single-field indexing via `fieldOverrides` (no index bloat on random ciphertext).

---

### 2.3 `/users/{uid}/wellness/{YYYY-MM-DD}` — Daily Wellness & Readiness Snapshot

- **Document ID:** Local calendar date `YYYY-MM-DD` (in user's configured IANA timezone).
- **Cardinality:** 365 docs/user/year.

| Field | Firestore Type | Null? | Constraints / Notes | Description |
| :--- | :--- | :--- | :--- | :--- |
| `id` | `stringValue` | No | `^\d{4}-\d{2}-\d{2}$` | Equals `date`. |
| `date` | `stringValue` | No | `^\d{4}-\d{2}-\d{2}$` | Local calendar date (string, never timestamp). |
| `sleep` | `mapValue` | Yes | Nested nullable numerics | `{ duration_sec: int, deep_sec: int\|null, light_sec: int\|null, rem_sec: int\|null, awake_sec: int\|null, score: int\|null, efficiency_pct: double\|null, start_at: timestamp\|null, end_at: timestamp\|null }`. |
| `hrv` | `mapValue` | Yes | Nested nullable numerics | `{ weekly_avg_ms: double\|null, last_night_avg_ms: double\|null, last_night_5min_high_ms: double\|null, baseline_low_ms: double\|null, baseline_high_ms: double\|null, status: "balanced"\|"unbalanced"\|"low"\|"poor"\|"unknown" }`. |
| `rhr_bpm` | `integerValue` | Yes | `25..=140` | Resting heart rate (bpm). |
| `body_battery` | `mapValue` | Yes | `0..=100` | `{ charged: int\|null, drained: int\|null, morning_high: int\|null, evening_low: int\|null, current: int\|null }`. |
| `stress` | `mapValue` | Yes | `0..=100` levels, sec durations | `{ avg_level: int\|null, max_level: int\|null, rest_sec: int\|null, low_sec: int\|null, medium_sec: int\|null, high_sec: int\|null }`. |
| `spo2` | `mapValue` | Yes | `50.0..=100.0` | `{ avg_pct: double\|null, lowest_pct: double\|null, latest_pct: double\|null }`. |
| `weight_kg` | `doubleValue` | Yes | `20.0..=350.0` | Converted from Garmin's **grams** (`grams / 1000.0`). |
| `steps` | `integerValue` | Yes | `>= 0` | Daily step count. |
| `hydration_ml` | `integerValue` | Yes | `>= 0` | Daily fluid intake (mL). |
| `active_kcal` | `integerValue` | Yes | `>= 0` | Active calories burned. |
| `vo2_max` | `mapValue` | Yes | `{ running: double\|null, cycling: double\|null }` | Prefer FIT exact float over rounded Garmin summary JSON. |
| `total_daily_tss` | `doubleValue` | No | `>= 0.0` | Aggregate daily training load across all synced activities on `date`. |
| `readiness` | `mapValue` | Yes | Engine-computed (`switchback-engine`) | **Denormalized `ReadinessSnapshot`:** `{ score: double (0..100), band: "ready"\|"caution"\|"rest", ctl: double, atl: double, tsb: double, acwr: double\|null, hrv_baseline_7d_ms: double\|null, hrv_baseline_30d_ms: double\|null, hrv_delta_pct: double\|null, rhr_baseline_7d_bpm: double\|null, rhr_baseline_30d_bpm: double\|null, rhr_delta_bpm: double\|null, sleep_debt_sec: int\|null, strength_load_7d: double\|null, risk_flags: string[], engine_version: string, computed_at: timestamp }`. |
| `sources` | `arrayValue<string>` | No | e.g. `["garmin_personal_api"]` | Contributing providers for this date. |
| `schema_version` | `integerValue` | No | `"1"` | Schema version. |
| `created_at` | `timestampValue` | No | UTC | Insert timestamp. |
| `updated_at` | `timestampValue` | No | UTC | Last update timestamp. |

> **Partial-Sync Preservation:** Sync jobs update only non-null provider sub-fields via `updateMask.fieldPaths` (e.g., an evening sync with absent sleep data never wipes morning `sleep`!). `readiness` is written separately after engine recomputation.

---

### 2.4 `/users/{uid}/activities/{activityId}` — Activity Summary

- **Document ID:** Deterministic upsert key: `{provider}__{provider_activity_id}` (e.g., `garmin_personal_api__18492017482`). For manual entries: `manual__{uuid_v4}`.
- **Cardinality:** ~100–600 docs/user/year.

| Field | Firestore Type | Null? | Constraints / Values | Description |
| :--- | :--- | :--- | :--- | :--- |
| `id` | `stringValue` | No | Matches doc ID | Unique per user. |
| `provider` | `stringValue` | No | `"garmin_personal_api" \| "mock" \| "manual"` | Source ecosystem. |
| `provider_activity_id` | `stringValue` | No | `^[A-Za-z0-9_-]{1,64}$` | Upstream ID (integer stringified for Garmin). |
| `dedup_fingerprint` | `stringValue` | No | 16-hex SHA-256 prefix | Hash of `sport_category \| started_at_min \| duration_10s` for future cross-provider dedup. |
| `name` | `stringValue` | No | Max 200 chars | Activity title. |
| `sport_category` | `stringValue` | No | `"running" \| "cycling" \| "swimming" \| "triathlon" \| "strength" \| "other"` | Canonical Switchback sport bucket. |
| `provider_activity_type` | `stringValue` | No | Max 64 chars | Raw upstream type (e.g., `"trail_running"`). |
| `started_at` | `timestampValue` | No | UTC RFC 3339 | Start timestamp. |
| `ended_at` | `timestampValue` | Yes | UTC RFC 3339 | End timestamp. |
| `local_date` | `stringValue` | No | `^\d{4}-\d{2}-\d{2}$` | Local calendar date in activity/user timezone. |
| `timezone_offset_sec` | `integerValue` | Yes | `-43200..=50400` | Offset at activity location if available. |
| `duration_sec` | `integerValue` | No | `>= 0` | Elapsed/timer duration in seconds. |
| `moving_duration_sec` | `integerValue` | Yes | `>= 0` | Moving duration in seconds. |
| `distance_m` | `doubleValue` | Yes | `>= 0.0` | Distance in meters. |
| `elevation_gain_m` | `doubleValue` | Yes | `>= 0.0` | Total ascent in meters. |
| `avg_hr_bpm` | `integerValue` | Yes | `25..=250` | Average HR. |
| `max_hr_bpm` | `integerValue` | Yes | `25..=260` | Max HR. |
| `avg_power_w` | `integerValue` | Yes | `>= 0` | Average power (W). |
| `normalized_power_w` | `integerValue` | Yes | `>= 0` | Normalized power (W). |
| `max_power_w` | `integerValue` | Yes | `>= 0` | Peak power (W). |
| `avg_pace_sec_per_km` | `doubleValue` | Yes | `> 0.0` | Running pace. |
| `avg_swim_pace_sec_per_100m` | `doubleValue` | Yes | `> 0.0` | Swim pace. |
| `avg_cadence` | `doubleValue` | Yes | `>= 0.0` | spm / rpm depending on sport. |
| `calories_kcal` | `integerValue` | Yes | `>= 0` | Total energy expenditure. |
| `training_load_tss` | `doubleValue` | Yes | `>= 0.0` | Canonical load (TSS / hrTSS / rTSS / sTSS). |
| `intensity_factor` | `doubleValue` | Yes | `0.0..=3.0` | Intensity factor (`IF`). |
| `tss_source` | `stringValue` | No | `"power" \| "pace" \| "hr" \| "rpe" \| "provider" \| "estimated"` | Calculation provenance. |
| `strength_volume_kg` | `doubleValue` | Yes | `>= 0.0` | Total lifted volume (strength activities). |
| `strength_sets` | `integerValue` | Yes | `>= 0` | Total working sets. |
| `hr_zones_sec` | `arrayValue<int>` | No | 5–7 elements (sec) | Time spent per HR zone. |
| `power_zones_sec` | `arrayValue<int>` | Yes | 7 elements (sec) | Time spent per power zone (cycling/running power). |
| `laps` | `arrayValue<map>` | Yes | Max **200** laps | Bounded lap summaries (`{ index, start_offset_sec, duration_sec, distance_m, avg_hr_bpm, avg_power_w, avg_pace_sec_per_km }`). |
| `matched_workout_id` | `stringValue` | Yes | FK → `workouts/{id}` | Linked planned session. |
| `matched_plan_id` | `stringValue` | Yes | FK → `plans/{id}` | Denormalized plan link for plan progress rollups. |
| `adherence_status` | `stringValue` | No | `"unlinked" \| "matched" \| "partial" \| "exceeded" \| "extra"` | Workout-to-plan matching outcome. |
| `adherence_score` | `doubleValue` | Yes | `0.0..=1.0` | Similarity/compliance score. |
| `fit_parsed` | `booleanValue` | No | Default `false` | `true` only **after** all `streams/*` chunks commit cleanly. |
| `fit_parse_error` | `stringValue` | Yes | Max 300 chars, sanitized | Last FIT parse failure summary (no raw bytes). |
| `stream_chunk_count` | `integerValue` | No | `>= 0` | Number of valid chunks under `streams/`. |
| `stream_sample_count` | `integerValue` | No | `>= 0` | Total telemetry samples across chunks. |
| `stream_sample_interval_sec` | `integerValue` | Yes | `>= 1` | Nominal sample spacing (e.g., `1` or `5`). |
| `stream_resolution` | `stringValue` | Yes | `"raw" \| "1hz" \| "5s"` | Current resolution tier. |
| `user_notes` | `stringValue` | Yes | Max 4,000 chars | Preserved across provider re-syncs. |
| `perceived_exertion` | `integerValue` | Yes | `1..=10` | User RPE override; preserved across re-syncs. |
| `schema_version` | `integerValue` | No | `"1"` | Schema version. |
| `created_at` | `timestampValue` | No | UTC | Insert timestamp. |
| `updated_at` | `timestampValue` | No | UTC | Update timestamp. |

---

### 2.5 `/users/{uid}/activities/{activityId}/streams/{chunkId}` — Chunked Telemetry Time Series

- **Document ID:** Zero-padded `chunk_{chunk_index:04}` (`chunk_0000` .. `chunk_9999`), guaranteeing lexicographical `__name__` order matches chronological order.
- **Why columnar + chunked?**
  - Firestore enforces a **1 MiB max document size** and **40,000 index entries per document**.
  - Columnar arrays (`series.hr_bpm: [142, 143, ...]`) are 4–8× smaller than arrays of `{t, hr, power, ...}` maps.
  - Capping `sample_count <= 600` (10 min at 1 Hz) keeps each document ~30–120 KiB (target `<= 120 KiB`, hard write guard `256 KiB`).
  - `fieldOverrides` disables indexing on `streams.series` so **0 index entries** are generated for telemetry arrays — preventing the 40K index-entry trap and cutting write cost!
  - **Firestore array rule:** Nested arrays inside arrays are forbidden; `nullValue` elements inside flat columnar arrays *are* valid to represent dropped sensor ticks.

| Field | Firestore Type | Null? | Constraints | Description |
| :--- | :--- | :--- | :--- | :--- |
| `id` | `stringValue` | No | `^chunk_\d{4}$` | Chunk doc ID. |
| `activity_id` | `stringValue` | No | Matches parent | Parent activity ID. |
| `chunk_index` | `integerValue` | No | `0..=9999` | Zero-based chunk ordinal. |
| `start_offset_sec` | `integerValue` | No | `>= 0` | Elapsed offset of first sample. |
| `end_offset_sec` | `integerValue` | No | `>= start_offset_sec` | Elapsed offset of last sample. |
| `sample_count` | `integerValue` | No | `1..=600` | Length of every present array in `series`. |
| `resolution` | `stringValue` | No | `"raw" \| "1hz" \| "5s"` | Sampling resolution. |
| `channels` | `arrayValue<string>` | No | Subset of `series` keys | Present channels in this chunk (for quick UI checks). |
| `series` | `mapValue` | No | **Exempt from indexing** | Parallel arrays of length `sample_count`: `t_s` (`int[]`), optional `hr_bpm` (`int\|null[]`), `power_w` (`int\|null[]`), `cadence` (`double\|null[]`), `speed_mps` (`double\|null[]`), `altitude_m` (`double\|null[]`), `distance_m` (`double\|null[]`), `lat_deg` (`double\|null[]`), `lng_deg` (`double\|null[]`), `temp_c` (`double\|null[]`), `grade_pct` (`double\|null[]`), `stroke_rate` (`double\|null[]`). |
| `schema_version` | `integerValue` | No | `"1"` | Schema version. |
| `created_at` | `timestampValue` | No | UTC | Insert timestamp. |
| `updated_at` | `timestampValue` | No | UTC | Update timestamp. |

---

### 2.6 `/users/{uid}/physio_zones/current` — Current Biometrics, Zones & Latest Benchmarks

- **Document ID:** Singleton `current`.

| Field | Firestore Type | Null? | Description |
| :--- | :--- | :--- | :--- |
| `id` | `stringValue` | No | `"current"`. |
| `biometrics` | `mapValue` | No | `{ height_cm: double\|null, weight_kg: double\|null, max_hr_bpm: int\|null, lthr_bpm: int\|null, rhr_bpm: int\|null, birth_year: int\|null, fitness_age_years: double\|null, vo2_max_running: double\|null, vo2_max_cycling: double\|null }`. |
| `hr_zones` | `arrayValue<map>` | No | Default HR zones: `[{ zone: 1..5, label: string, min_bpm: int, max_bpm: int }]`. |
| `hr_zones_by_sport` | `mapValue` | No | Optional sport overrides keyed by `"running" \| "cycling" \| "swimming"`. |
| `power_zones` | `mapValue` | Yes | `{ ftp_w: int\|null, w_per_kg: double\|null, zones: [{ zone: 1..7, label, min_w, max_w }] }`. |
| `pace_zones` | `mapValue` | Yes | `{ threshold_pace_sec_per_km: double\|null, zones: [{ zone, label, min_sec_per_km, max_sec_per_km }] }`. |
| `swim_zones` | `mapValue` | Yes | `{ css_sec_per_100m: double\|null, zones: [{ zone, label, min_sec_per_100m, max_sec_per_100m }] }`. |
| `latest_benchmarks` | `mapValue` | No | `{ vdot: double\|null, pred_5k_sec: int\|null, pred_10k_sec: int\|null, pred_hm_sec: int\|null, pred_marathon_sec: int\|null, ftp_w: int\|null, w_per_kg: double\|null, power_curve_w: { "5s": int\|null, "1m": int\|null, "5m": int\|null, "20m": int\|null, "60m": int\|null }, css_sec_per_100m: double\|null, vo2_max_run: double\|null, vo2_max_bike: double\|null, zone2_weekly_min: int\|null, hrv_stability_index: double\|null }`. |
| `source` | `stringValue` | No | `"provider" \| "engine" \| "manual"`. |
| `schema_version` | `integerValue` | No | `"1"`. |
| `created_at` | `timestampValue` | No | Insert timestamp. |
| `updated_at` | `timestampValue` | No | Update timestamp. |

---

### 2.7 `/users/{uid}/benchmarks/{benchmarkId}` — Historical Benchmark Snapshots

- **Document ID:** Deterministic daily upsert key: `{YYYY-MM-DD}__{metric_key}` (e.g., `2026-12-31__vdot`).

| Field | Firestore Type | Null? | Constraints / Values | Description |
| :--- | :--- | :--- | :--- | :--- |
| `id` | `stringValue` | No | `{date}__{metric_key}` | Idempotent per day & metric. |
| `recorded_date` | `stringValue` | No | `^\d{4}-\d{2}-\d{2}$` | Local snapshot date. |
| `sport_category` | `stringValue` | No | `"running" \| "cycling" \| "swimming" \| "general"` | Grouping bucket. |
| `metric_key` | `stringValue` | No | Allowlist enum | `vdot`, `pred_5k_sec`, `pred_10k_sec`, `pred_hm_sec`, `pred_marathon_sec`, `ftp_w`, `w_per_kg`, `power_5s_w`, `power_1m_w`, `power_5m_w`, `power_20m_w`, `power_60m_w`, `css_sec_per_100m`, `vo2_max_run`, `vo2_max_bike`, `zone2_weekly_min`, `hrv_stability_index`, `fitness_age_years`. |
| `value` | `doubleValue` | No | Finite float64 | Computed numeric value. |
| `unit` | `stringValue` | No | e.g. `"sec"`, `"W"`, `"W/kg"`, `"s/100m"`, `"ml/kg/min"`, `"score"` | Display unit. |
| `confidence` | `stringValue` | No | `"high" \| "medium" \| "low"` | Evidence confidence. |
| `source_activity_id` | `stringValue` | Yes | FK → `activities/{id}` | Triggering activity if applicable. |
| `plan_id` | `stringValue` | Yes | FK → `plans/{id}` | Optional associated plan. |
| `method` | `stringValue` | No | `"vdot" \| "riegel" \| "power_curve" \| "css" \| "garmin" \| "rolling_stats"` | Deterministic method provenance. |
| `schema_version` | `integerValue` | No | `"1"` | Schema version. |
| `created_at` | `timestampValue` | No | UTC | Insert timestamp. |
| `updated_at` | `timestampValue` | No | UTC | Update timestamp. |

---

### 2.8 `/users/{uid}/plans/{planId}` — Training Plans (Parallel, Unified Load)

- **Document ID:** Lowercase UUID v4.

| Field | Firestore Type | Null? | Constraints / Values | Description |
| :--- | :--- | :--- | :--- | :--- |
| `id` | `stringValue` | No | UUID v4 | Plan ID. |
| `title` | `stringValue` | No | Max 120 chars | e.g., `"Sub-1:45 Half Marathon"`. |
| `description` | `stringValue` | No | Max 1,000 chars | Plan summary. |
| `priority` | `stringValue` | No | `"primary" \| "supporting"` | Determines adaptation cut order (`supporting` trims first). |
| `priority_rank` | `integerValue` | No | `1` (`primary`) \| `2` (`supporting`) | Numeric sort key immune to enum renames. |
| `kind` | `stringValue` | No | `"date_bound" \| "ongoing"` | Goal race vs indefinite maintenance plan. |
| `status` | `stringValue` | No | `"active" \| "paused" \| "completed" \| "archived"` | Lifecycle state. |
| `sports` | `arrayValue<string>` | No | Non-empty sport categories | Covered disciplines. |
| `start_date` | `stringValue` | No | `YYYY-MM-DD` | Start date. |
| `target_date` | `stringValue` | Yes | `YYYY-MM-DD` | Required when `kind == "date_bound"`; `null` when `"ongoing"`. |
| `goal_metrics` | `mapValue` | No | Flexible typed fields | `{ event_type?, target_time_sec?, target_ftp_w?, target_css_sec_per_100m?, target_weekly_hours?, target_ctl?, notes? }`. |
| `current_phase` | `stringValue` | No | `"base" \| "build" \| "peak" \| "taper" \| "recovery" \| "maintenance"` | Periodization phase. |
| `weekly_structure_summary` | `mapValue` | No | Summary metadata | `{ sessions_per_week: int, planned_weekly_hours: double, planned_weekly_tss: double, key_days: string[], sport_split_pct: map<string, double> }`. |
| `progress_pct` | `doubleValue` | No | `0.0..=100.0` | Computed adherence/timeline progress. |
| `created_by` | `stringValue` | No | `"user" \| "ai_coach"` | Provenance. |
| `archived_at` | `timestampValue` | Yes | UTC | Set on soft-archive. |
| `schema_version` | `integerValue` | No | `"1"` | Schema version. |
| `created_at` | `timestampValue` | No | UTC | Insert timestamp. |
| `updated_at` | `timestampValue` | No | UTC | Update timestamp. |

---

### 2.9 `/users/{uid}/workouts/{workoutId}` — Unified Scheduled Workouts

- **Document ID:** Lowercase UUID v4.
- **Denormalization:** `plan_priority` mirrors `plans/{plan_id}.priority` (updated atomically if a plan's priority changes) to avoid N+1 joins on calendar queries.

| Field | Firestore Type | Null? | Constraints / Values | Description |
| :--- | :--- | :--- | :--- | :--- |
| `id` | `stringValue` | No | UUID v4 | Workout ID. |
| `plan_id` | `stringValue` | No | FK → `plans/{id}` | Owning plan. |
| `plan_priority` | `stringValue` | No | `"primary" \| "supporting"` | Mirrored priority from owning plan. |
| `date` | `stringValue` | No | `YYYY-MM-DD` | Scheduled local date. |
| `sort_order` | `integerValue` | No | `>= 0` | Order within the same day (e.g., brick bike=0, run=1). |
| `title` | `stringValue` | No | Max 160 chars | Session title. |
| `description` | `stringValue` | No | Max 2,000 chars | Prescription rationale & targets. |
| `sport_category` | `stringValue` | No | Sport enum | Discipline. |
| `workout_type` | `stringValue` | No | `"easy" \| "tempo" \| "threshold" \| "vo2max" \| "long" \| "intervals" \| "recovery" \| "strength" \| "race" \| "rest"` | Session archetype. |
| `intensity` | `stringValue` | No | `"low" \| "moderate" \| "high" \| "max"` | Strain classification. |
| `status` | `stringValue` | No | `"planned" \| "completed" \| "partial" \| "skipped" \| "modified" \| "rest"` | Execution status. |
| `planned_duration_sec` | `integerValue` | No | `>= 0` | Prescribed duration. |
| `planned_distance_m` | `doubleValue` | Yes | `>= 0.0` | Prescribed distance. |
| `planned_tss` | `doubleValue` | No | `>= 0.0` | Prescribed load budget. |
| `structure_steps` | `arrayValue<map>` | No | Max **40** steps | Structured intervals (`{ step_type, duration_sec, distance_m, target_zone, target_label, repeats }`). |
| `matched_activity_id` | `stringValue` | Yes | FK → `activities/{id}` | Matched completed activity. |
| `actual_duration_sec` | `integerValue` | Yes | `>= 0` | Copied from matched activity for fast schedule view. |
| `actual_tss` | `doubleValue` | Yes | `>= 0.0` | Copied from matched activity. |
| `adherence_score` | `doubleValue` | Yes | `0.0..=1.0` | Match score. |
| `modified_by_proposal_id` | `stringValue` | Yes | FK → `proposals/{id}` | Last accepted proposal that altered this session. |
| `original_snapshot` | `mapValue` | Yes | Pre-proposal snapshot | Enables undo/audit of accepted diff. |
| `notes` | `stringValue` | Yes | Max 2,000 chars | Athlete notes. |
| `schema_version` | `integerValue` | No | `"1"` | Schema version. |
| `created_at` | `timestampValue` | No | UTC | Insert timestamp. |
| `updated_at` | `timestampValue` | No | UTC | Update timestamp. |

---

### 2.10 `/users/{uid}/life_events/{eventId}` — Life Events & Context Overrides

- **Document ID:** Lowercase UUID v4.

| Field | Firestore Type | Null? | Constraints / Values | Description |
| :--- | :--- | :--- | :--- | :--- |
| `id` | `stringValue` | No | UUID v4 | Event ID. |
| `kind` | `stringValue` | No | `"travel" \| "illness" \| "late_night" \| "injury" \| "note"` | Event type. |
| `title` | `stringValue` | No | Max 120 chars | Short title. |
| `notes` | `stringValue` | No | Max 2,000 chars | Context supplied to Layer 2/3. |
| `start_date` | `stringValue` | No | `YYYY-MM-DD` | Start local date (inclusive). |
| `end_date` | `stringValue` | No | `YYYY-MM-DD`, `>= start_date` | End local date (inclusive). |
| `severity` | `stringValue` | No | `"low" \| "moderate" \| "high"` | Expected recovery impact. |
| `impact_tags` | `arrayValue<string>` | No | e.g. `["sleep_disruption","no_gym"]` | Structured tags for Jev triage. |
| `active` | `booleanValue` | No | Default `true` | `false` when deleted/cancelled. |
| `triggered_proposal_id` | `stringValue` | Yes | FK → `proposals/{id}` | Proposal generated in response, if any. |
| `schema_version` | `integerValue` | No | `"1"` | Schema version. |
| `created_at` | `timestampValue` | No | UTC | Insert timestamp. |
| `updated_at` | `timestampValue` | No | UTC | Update timestamp. |

---

### 2.11 `/users/{uid}/proposals/{proposalId}` — Adaptive Plan Proposals

- **Document ID:** Lowercase UUID v4.

| Field | Firestore Type | Null? | Constraints / Values | Description |
| :--- | :--- | :--- | :--- | :--- |
| `id` | `stringValue` | No | UUID v4 | Proposal ID. |
| `status` | `stringValue` | No | `"pending" \| "accepted" \| "dismissed" \| "escalated" \| "expired"` | Lifecycle state (`accepted` / `dismissed` are terminal!). |
| `trigger_type` | `stringValue` | No | `"sync" \| "life_event" \| "coach" \| "manual"` | What caused evaluation. |
| `sync_job_id` | `stringValue` | Yes | FK → `sync_jobs/{id}` | Originating sync job. |
| `life_event_id` | `stringValue` | Yes | FK → `life_events/{id}` | Originating life event. |
| `conversation_id` | `stringValue` | Yes | FK → `coach_conversations/{id}` | Originating chat session if created by coach. |
| `headline` | `stringValue` | No | Max 160 chars | Crisp proposal card headline. |
| `situational_brief` | `stringValue` | No | Max 4,000 chars | Concrete numbers explaining *what happened* and *why*. |
| `rationale_metrics` | `mapValue` | No | Snapshot map | `{ hrv_delta_pct, sleep_duration_sec, rhr_delta_bpm, acwr, tsb, readiness_score }` at creation time. |
| `jev_triage` | `mapValue` | No | Layer 2 audit record | `{ source: "jev"\|"llm_fallback"\|"deterministic", model: string, action_choice: "keep_plan"\|"downgrade_today"\|"swap_rest"\|"restructure_week", choice_confidence: double, probabilities: map<string,double>, risk_nouls: { overtraining_risk: double, missed_key_session: double, schedule_conflict: double }, readiness_fit_score: double, safety_verified: bool, latency_ms: int }`. |
| `diff_ops` | `arrayValue<map>` | No | **1..=50 operations** | Each item: `{ op: "update_workout"\|"create_workout"\|"skip_workout"\|"move_workout"\|"scale_plan_volume", target_collection: "workouts"\|"plans", target_id: string, before: map\|null, after: map\|null, summary: string }`. Strict allowlist — never accepts arbitrary doc paths! |
| `idempotency_token` | `stringValue` | No | UUID v4 / opaque token | Deduplicates creation & supports idempotent Accept replay. |
| `accepted_request_id` | `stringValue` | Yes | Opaque client key | Token from the winning Accept request. |
| `expires_at` | `timestampValue` | No | UTC (default `+48h` or end of day) | Stale pending proposals cannot be blindly accepted. |
| `resolved_at` | `timestampValue` | Yes | UTC | Timestamp of Accept / Dismiss / Escalate. |
| `resolved_by` | `stringValue` | Yes | `uid` | Actor who resolved. |
| `dismiss_reason` | `stringValue` | Yes | Max 500 chars | Optional athlete feedback. |
| `version` | `integerValue` | No | Starts at `"1"`, incremented on state transition | Optimistic revision counter. |
| `schema_version` | `integerValue` | No | `"1"` | Schema version. |
| `created_at` | `timestampValue` | No | UTC | Insert timestamp. |
| `updated_at` | `timestampValue` | No | UTC | Update timestamp. |

---

### 2.12 `/users/{uid}/sync_jobs/{jobId}` & `/users/{uid}/sync_locks/current`

#### `sync_jobs/{jobId}` — Sync Execution Audit Log
- **Document ID:** Lowercase UUID v4.
- **Access:** Server-written only.

| Field | Firestore Type | Null? | Constraints / Values | Description |
| :--- | :--- | :--- | :--- | :--- |
| `id` | `stringValue` | No | UUID v4 | Job ID. |
| `trigger` | `stringValue` | No | `"manual" \| "cron"` | Initiation source. |
| `cron_slot` | `stringValue` | Yes | `YYYY-MM-DDTHH` local TZ | Cron dedup slot when `trigger == "cron"`. |
| `provider` | `stringValue` | No | `"garmin_personal_api" \| "mock"` | Provider synced. |
| `status` | `stringValue` | No | `"running" \| "completed" \| "partial" \| "failed" \| "skipped"` | Job outcome. |
| `started_at` | `timestampValue` | No | UTC | Entry timestamp. |
| `finished_at` | `timestampValue` | Yes | UTC | Terminal timestamp. |
| `duration_ms` | `integerValue` | Yes | `>= 0` | Total duration in ms. |
| `range_start_date` | `stringValue` | No | `YYYY-MM-DD` | Sync window start. |
| `range_end_date` | `stringValue` | No | `YYYY-MM-DD` | Sync window end. |
| `cursor` | `stringValue` | Yes | Max 256 chars | Last processed activity/date cursor for resumable backfill. |
| `counts` | `mapValue` | No | Integer counters | `{ wellness_upserted, activities_upserted, fit_parsed, workouts_matched, proposals_created, provider_requests, errors }`. |
| `error_summary` | `stringValue` | Yes | Max 500 chars, sanitized | Human-safe failure context (zero tokens/secrets/stack traces). |
| `correlation_id` | `stringValue` | No | UUID / OTel trace ID | Links straight to Cloud Logging / Cloud Trace. |
| `schema_version` | `integerValue` | No | `"1"` | Schema version. |
| `created_at` | `timestampValue` | No | UTC | Insert timestamp. |
| `updated_at` | `timestampValue` | No | UTC | Update timestamp. |

#### `sync_locks/current` — Per-User Sync Concurrency Lease
- **Document ID:** Singleton `current`. **Server-only** (never exposed via API or client SDK).
- **Fields:** `id` (`"current"`), `job_id` (UUID v4 fencing token), `trigger` (`"manual" \| "cron"`), `acquired_at` (`timestampValue`), `lease_expires_at` (`timestampValue`, `acquired_at + 180s` — 3× Cloud Run 60s timeout margin), `updated_at` (`timestampValue`).

---

### 2.13 `/users/{uid}/coach_conversations/{conversationId}` & `/messages/{messageId}`

#### `coach_conversations/{conversationId}`
- **Document ID:** Lowercase UUID v4.

| Field | Firestore Type | Null? | Constraints / Values | Description |
| :--- | :--- | :--- | :--- | :--- |
| `id` | `stringValue` | No | UUID v4 | Conversation ID. |
| `title` | `stringValue` | No | Max 120 chars | Auto-generated or user-renamed title. |
| `archived` | `booleanValue` | No | Default `false` | Archive flag. |
| `message_count` | `integerValue` | No | `>= 0` | Atomic incremented message count. |
| `last_sequence` | `integerValue` | No | `>= 0` | Monotonic turn sequence counter. |
| `last_message_at` | `timestampValue` | No | UTC | Sort key for conversation list. |
| `last_intent` | `stringValue` | Yes | Max 64 chars | Latest Jev-classified intent. |
| `active_plan_ids` | `arrayValue<string>` | No | Plan IDs referenced | Context summary. |
| `total_input_tokens` | `integerValue` | No | `>= 0` | Atomic sum. |
| `total_output_tokens` | `integerValue` | No | `>= 0` | Atomic sum. |
| `total_cost_micro_usd` | `integerValue` | No | `>= 0` | Atomic sum in micro-USD (`1 USD = 1_000_000`). |
| `schema_version` | `integerValue` | No | `"1"` | Schema version. |
| `created_at` | `timestampValue` | No | UTC | Insert timestamp. |
| `updated_at` | `timestampValue` | No | UTC | Update timestamp. |

#### `coach_conversations/{conversationId}/messages/{messageId}`
- **Document ID:** Lowercase UUID v4.

| Field | Firestore Type | Null? | Constraints / Values | Description |
| :--- | :--- | :--- | :--- | :--- |
| `id` | `stringValue` | No | UUID v4 | Message ID. |
| `conversation_id` | `stringValue` | No | Matches parent | Conversation ID. |
| `sequence` | `integerValue` | No | Monotonic `1, 2, 3...` | Deterministic order tie-breaker within same timestamp. |
| `role` | `stringValue` | No | `"user" \| "assistant" \| "system" \| "tool"` | Message author role. |
| `content` | `stringValue` | No | Max **32,768** chars | Plain/Markdown text (rendered safely; never raw HTML `v-html`). |
| `intent` | `stringValue` | Yes | Max 64 chars | Jev-routed intent (e.g., `"plan_adjustment"`, `"form_cue"`). |
| `provider` | `stringValue` | Yes | `"gemini" \| "openrouter" \| "mock"` | LLM provider used for assistant reply. |
| `model` | `stringValue` | Yes | Max 80 chars | Exact model ID returned. |
| `tool_calls_summary` | `arrayValue<map>` | No | Max **16** entries | `{ tool_name: string, status: "ok"\|"error", latency_ms: int, args_summary: string, result_summary: string }` — bounded summaries only, zero raw secrets or giant blobs. |
| `embedded_cards` | `arrayValue<map>` | No | Max **10** cards | Discriminated by `kind`: `"proposal_card"` (`{ proposal_id, headline, status, diff_summary }`) or `"form_cue_card"` (`{ exercise_name, cues: string[], youtube_search_url }` — URL validated to prefix `https://www.youtube.com/results?search_query=`). |
| `usage` | `mapValue` | Yes | Token/cost breakdown | `{ input_tokens: int, output_tokens: int, jev_calls: int, estimated_cost_micro_usd: int }`. |
| `correlation_id` | `stringValue` | No | UUID / OTel trace ID | Links to Cloud Logging / Trace. |
| `schema_version` | `integerValue` | No | `"1"` | Schema version. |
| `created_at` | `timestampValue` | No | UTC | Insert timestamp. |
| `updated_at` | `timestampValue` | No | UTC | Update timestamp. |

---

### 2.14 `/users/{uid}/usage_monthly/{YYYY-MM}` — Server-Side Token, Cost & Sync Counters

- **Document ID:** UTC billing month `YYYY-MM` (aligns with GCP Billing Budget calendar period).
- **Access:** **Server-only writes** (read-only summary exposed via authenticated API endpoint for user transparency).
- **Precision rule:** Costs are stored as signed 64-bit integer **micro-USD** (`1 USD = 1_000_000 micro_usd`) to avoid IEEE-754 float drift and enable native Firestore atomic `increment` transforms.

| Field | Firestore Type | Null? | Description |
| :--- | :--- | :--- | :--- |
| `id` | `stringValue` | No | `^\d{4}-\d{2}$` (matches `month`). |
| `month` | `stringValue` | No | UTC `YYYY-MM`. |
| `llm_requests` | `integerValue` | No | Total Layer 3 calls. |
| `llm_input_tokens` | `integerValue` | No | Cumulative input tokens. |
| `llm_output_tokens` | `integerValue` | No | Cumulative output tokens. |
| `llm_cost_micro_usd` | `integerValue` | No | Estimated Layer 3 cost (micro-USD). |
| `jev_requests` | `integerValue` | No | Total Layer 2 Jev calls. |
| `jev_input_tokens` | `integerValue` | No | Cumulative Jev input tokens. |
| `jev_output_tokens` | `integerValue` | No | Cumulative Jev output tokens. |
| `jev_cost_micro_usd` | `integerValue` | No | Estimated Layer 2 cost (micro-USD). |
| `by_provider` | `mapValue` | No | Keys `"gemini"`, `"openrouter"`, `"typesafe_jev"` → `{ requests, input_tokens, output_tokens, cost_micro_usd }`. |
| `sync_manual_count` | `integerValue` | No | Manual sync triggers. |
| `sync_cron_count` | `integerValue` | No | Scheduled sync runs. |
| `sync_provider_requests` | `integerValue` | No | Outbound Garmin/provider HTTP calls. |
| `fit_files_parsed` | `integerValue` | No | FIT ZIPs decoded. |
| `proposals_generated` | `integerValue` | No | Proposals surfaced. |
| `schema_version` | `integerValue` | No | `"1"`. |
| `created_at` | `timestampValue` | No | First write of the month. |
| `updated_at` | `timestampValue` | No | Updated via `REQUEST_TIME` server transform. |

---

### 2.15 `/system/allowlist` & `/system/config` — System Control Docs

- **Access:** **Strictly server-only** (denied to all client SDKs).
- **Allowlist Strategy (Env-Driven Primary + Optional Firestore Override):**
  - **Primary (v1 default — zero DB reads/auth call):** `ALLOWED_EMAILS` environment variable on Cloud Run (comma-separated, lowercased, trimmed). Fails closed in non-local environments if empty.
  - **Optional dynamic override (`/system/allowlist`):** Only consulted when `ALLOWLIST_SOURCE=env_plus_firestore` or `firestore`. Cached in memory with **60s TTL**; if Firestore is unreachable and cache is cold/expired, **fail closed** (deny access).
  - `/system/allowlist` fields: `id` (`"allowlist"`), `mode` (`"merge" | "replace" | "disabled"`), `emails` (`arrayValue<string>` — lowercased), `updated_by` (`stringValue`), `schema_version`, `created_at`, `updated_at`.
  - `/system/config` (optional global tuning): `id` (`"config"`), `maintenance_mode` (`booleanValue`), `default_sync_times_local` (`["04:00","20:00"]`), `max_active_users` (`integerValue`), `schema_version`, `created_at`, `updated_at`.

---

## 3. Firestore v1 REST API JSON Mapping Conventions

### 3.1 Endpoints & Auth

| Environment | Document Base URL | Auth Header |
| :--- | :--- | :--- |
| **Production (Cloud Run)** | `https://firestore.googleapis.com/v1/projects/{project_id}/databases/(default)/documents` | `Authorization: Bearer <GCE metadata access token>` (scope `datastore` / `cloud-platform`) |
| **Local Emulator** | `http://{FIRESTORE_EMULATOR_HOST}/v1/projects/{project_id}/databases/(default)/documents` | `Authorization: Bearer owner` (server-side emulator bypass; omit auth only in rules unit tests) |

**RPC Endpoints (no trailing slash before `:`):**
- Single doc: `GET/PATCH/DELETE {base}/{relative_path}`
- Subcollection query: `POST {base}/users/{uid}:runQuery` (with `structuredQuery.from = [{ "collectionId": "activities" }]`)
- Root query: `POST {base}:runQuery`
- Multi-doc read: `POST {base}:batchGet`
- Transactions: `POST {base}:beginTransaction`, `POST {base}:commit`, `POST {base}:rollback`

### 3.2 Field & Value Tag Encoding Rules

| Concept | Field Naming | Firestore v1 JSON Tag | Critical Gotchas |
| :--- | :--- | :--- | :--- |
| **Field casing** | Always `snake_case` | Map keys | Matches Rust `#[serde(rename_all = "snake_case")]` and API JSON. |
| **Signed 64-bit integer** | `*_sec`, `*_bpm`, `*_count`, `*_micro_usd`, `*_ms` | `{"integerValue": "1740"}` | **Wire format is a JSON string**, NOT a JSON number! Parse with `str::parse::<i64>()`. |
| **IEEE-754 float64** | `*_kg`, `*_m`, `*_pct`, `*_tss`, `*_score`, `ctl/atl/tsb/acwr` | `{"doubleValue": 42.5}` | **Reject `NaN`, `Infinity`, `-Infinity`** before encoding. On decode into `f64`, accept both `doubleValue` and `integerValue` (Firestore may store `0.0` as `0`). |
| **Instant in time (UTC)** | `*_at` | `{"timestampValue": "2026-12-31T04:00:00.123456Z"}` | Always normalize to UTC with `Z` suffix (`SecondsFormat::Micros, true`; max precision is nanoseconds). |
| **Calendar date / month** | `date`, `local_date`, `start_date`, `end_date`, `target_date`, `recorded_date`, `month` | `{"stringValue": "2026-12-31"}` / `{"stringValue": "2026-12"}` | **Never** use `timestampValue` for calendar dates — prevents DST/timezone off-by-one shifts and allows lexicographical range queries. |
| **Base64 secret blobs** | `*_b64` | `{"stringValue": "..."}` | Stored as `stringValue` (RFC 4648 standard base64) to match field naming and avoid double base64 encoding via `bytesValue`. |
| **Boolean** | `fit_parsed`, `active`, `sync_enabled`, `archived` | `{"booleanValue": true}` | — |
| **Null / absent** | Optional nullable fields | `{"nullValue": null}` or omitted | Distinguish explicit `nullValue` (clearing a field) from omission (leaving field untouched via `updateMask`). |
| **Array** | `hr_zones_sec`, `diff_ops`, `series.*` | `{"arrayValue": {"values": [...]}}` | **Gotcha:** Firestore returns `{"arrayValue": {}}` (no `values` key) for empty arrays! Decoder must default missing `values` to `[]`. Nested arrays inside arrays are forbidden by Firestore. |
| **Map** | `sleep`, `hrv`, `readiness`, `series` | `{"mapValue": {"fields": {...}}}` | **Gotcha:** Empty maps return `{"mapValue": {}}` (no `fields` key). Decoder must default missing `fields` to `{}`. |

### 3.3 Mandatory Codec Safety Rules

1. **Always pass `updateMask.fieldPaths`** on `PATCH` and `:commit` `update` writes for partial updates. Omitting `updateMask` silently replaces the **entire** document and wipes unrelated fields (e.g., wiping `user_notes` or morning `sleep`!).
2. **Never trust `document.name` from external input.** Always construct resource paths server-side from validated `project_id`, `uid`, and allowlisted segment regex `^[A-Za-z0-9_-]{1,128}$`.
3. **Hard document size guard:** Enforce an app-level soft warning at **256 KiB** and reject/fail before hitting Firestore's **1,048,576 byte (1 MiB)** hard limit (serialized JSON payload estimate ≤ 512 KiB).
4. **Pagination (keyset cursors only — NO `offset`):**
   - Firestore `offset` still bills 1 document read for every skipped document.
   - Always paginate using `startAt` (`before: false`, equivalent to `startAfter`) with deterministic tie-breaker `__name__` matching the last `orderBy` direction when the sort field is not unique.
   - **API list cursors (`GET /api/v1/telemetry/activities`, `sync/history`, etc.):** Encode page cursors as opaque base64url JSON `{ "v": 1, "sort": <value>, "id": "<doc_id>" }`, validated server-side. Default page size `20`, hard max `100` (streams chunk read max `50` chunks/call).
   - **Upgraded multi-page REST `startAt` cursor pagination (`FirestoreTelemetryRepo`):**
     - **`wellness` range (`list_wellness`):** Queries `date >= start_date AND date <= end_date` with `orderBy: [{ field: { fieldPath: "date" }, direction: "ASCENDING" }]` and `limit: 400` (`WELLNESS_PAGE_SIZE = 400`). Subsequent pages pass `startAt: { before: false, values: [{ stringValue: "<last_date>" }] }` (no `__name__` tiebreaker or composite index needed because `doc.id == date`). Stops when `docs.len() < 400`, the cursor stops advancing, or the `MAX_RANGE_WELLNESS_DAYS = 3_660` cap is reached (logs `tracing::warn!` and truncates).
     - **`activities` list & search (`list_activities`):** Queries with `orderBy: [{ field: { fieldPath: "local_date" }, direction: "DESCENDING" }, { field: { fieldPath: "__name__" }, direction: "DESCENDING" }]`. Subsequent pages pass `startAt: { before: false, values: [{ stringValue: "<cursor.local_date>" }, { referenceValue: "projects/{project_id}/databases/(default)/documents/users/{uid}/activities/{cursor.id}" }] }` via `FirestoreClient::resource_name`. Without `q`, executes a single `limit + 1` query; with `q`, loops pages of `ACTIVITY_SEARCH_PAGE_SIZE = 100` up to `MAX_ACTIVITY_SEARCH_PAGES = 25` (`2_500` docs max scanned per request).
     - **`activities` multi-year range scan (`list_all_activities_in_range`):** Loops pages of `ACTIVITY_RANGE_PAGE_SIZE = 500` using the same `orderBy: [local_date DESC, __name__ DESC]` and `startAt` (`before: false`) `[local_date, referenceValue]` cursor until `docs.len() < 500`, the cursor stops advancing, or `MAX_RANGE_ACTIVITIES = 5_000` is reached (logs `tracing::warn!` and truncates; Cloud Run `512Mi` RAM guard).
5. **Emulator parity discipline:** Max **1 range-filtered field** per query (`<`, `<=`, `>`, `>=`) and max **10** values in `IN` / `ARRAY_CONTAINS_ANY` filters. Do not rely on Firestore OR filters or multi-field range queries that diverge between Emulator and production.

---

## 4. Query Access Patterns & `firestore.indexes.json` Specification

### 4.1 Query-to-Index Matrix

> **Firestore Equality-First Rule:** Whenever a query combines equality (`==`) filters with inequality/range (`>=`, `<=`) filters or `ORDER BY` on a *different* field, the composite index **must** place all equality fields **first**, followed by range/`ORDER BY` fields in exact sort direction. Firestore automatically appends `__name__` matching the direction of the final field.

| Collection | Query Pattern | Filter / Sort | Index Strategy |
| :--- | :--- | :--- | :--- |
| `users` | Cron scheduler eligible users | `allowlist_status == "allowed" AND sync_enabled == true ORDER BY last_cron_sync_at ASC` | **Composite** (`allowlist_status ASC, sync_enabled ASC, last_cron_sync_at ASC`) |
| `wellness` | Date window (`list_wellness`, paged `400`/page cap `3_660`) | `date >= start AND date <= end ORDER BY date ASC` (`startAt` `before: false`) | Single-field auto (`date`) |
| `activities` | Timeline / range scan (`list_activities` / `list_all_activities_in_range`, `500`/page cap `5_000`) | `[local_date >= A AND local_date <= B] ORDER BY local_date DESC, __name__ DESC` (`startAt` `before: false`) | Single-field auto (`local_date` + implicit `__name__ DESC`) |
| `activities` | Filtered by sport (`started_at`) | `sport_category == S ORDER BY started_at DESC` | **Composite** (`sport_category ASC, started_at DESC`) |
| `activities` | Filtered by sport + local date range (`list_activities`) | `sport_category == S [AND local_date >= A AND local_date <= B] ORDER BY local_date DESC, __name__ DESC` | **Composite** (`sport_category ASC, local_date DESC` + implicit `__name__ DESC`) |
| `activities` | Unparsed FIT retry sweep | `fit_parsed == false ORDER BY started_at DESC` | **Composite** (`fit_parsed ASC, started_at DESC`) |
| `activities` | Engine load window | `started_at >= T1 AND started_at <= T2 ORDER BY started_at ASC` | Single-field auto (`started_at`) |
| `streams` | Ordered chunks | `ORDER BY chunk_index ASC` | Single-field auto (`chunk_index`); `series` **exempt** |
| `benchmarks` | Metric trend chart | `metric_key == M ORDER BY recorded_date ASC` | **Composite** (`metric_key ASC, recorded_date ASC`) |
| `benchmarks` | Latest metric snapshot | `metric_key == M ORDER BY recorded_date DESC LIMIT 1` | **Composite** (`metric_key ASC, recorded_date DESC`) |
| `benchmarks` | Sport benchmarks list | `sport_category == S ORDER BY recorded_date DESC` | **Composite** (`sport_category ASC, recorded_date DESC`) |
| `plans` | Active plans ordered by priority | `status == S ORDER BY priority_rank ASC, created_at DESC` | **Composite** (`status ASC, priority_rank ASC, created_at DESC`) |
| `plans` | Date-bound active plans by target | `status == S AND kind == K ORDER BY target_date ASC` | **Composite** (`status ASC, kind ASC, target_date ASC`) |
| `workouts` | Unified calendar range (all statuses) | `date >= A AND date <= B ORDER BY date ASC, sort_order ASC` | **Composite** (`date ASC, sort_order ASC`) |
| `workouts` | Workouts by `status` + `date` range | `status == S AND date >= A AND date <= B ORDER BY date ASC` | **Composite** (`status ASC, date ASC`) |
| `workouts` | Plan schedule slice | `plan_id == P AND date >= A AND date <= B ORDER BY date ASC` | **Composite** (`plan_id ASC, date ASC`) |
| `workouts` | Plan + status view | `plan_id == P AND status == S ORDER BY date ASC` | **Composite** (`plan_id ASC, status ASC, date ASC`) |
| `workouts` | Activity match lookup | `matched_activity_id == A` | Single-field auto |
| `life_events` | Overlapping window (`start <= q_end && end >= q_start`) | `active == true AND end_date >= q_start ORDER BY end_date ASC` (filter `start_date <= q_end` in Rust) | **Composite** (`active ASC, end_date ASC`) |
| `proposals` | Proposal queue by status | `status == S ORDER BY created_at DESC` | **Composite** (`status ASC, created_at DESC`) |
| `proposals` | All proposals history | `ORDER BY created_at DESC` | Single-field auto (`created_at`) |
| `proposals` | Pending non-expired proposals | `status == "pending" AND expires_at >= now ORDER BY expires_at ASC` | **Composite** (`status ASC, expires_at ASC`) |
| `proposals` | Proposals created by sync job | `sync_job_id == J ORDER BY created_at DESC` | **Composite** (`sync_job_id ASC, created_at DESC`) |
| `proposals` | Idempotency lookup | `idempotency_token == T` | Single-field auto |
| `sync_jobs` | Recent sync jobs | `ORDER BY started_at DESC` | Single-field auto (`started_at`) |
| `sync_jobs` | Sync jobs by status | `status == S ORDER BY started_at DESC` | **Composite** (`status ASC, started_at DESC`) |
| `sync_jobs` | Sync jobs by trigger | `trigger == T ORDER BY started_at DESC` | **Composite** (`trigger ASC, started_at DESC`) |
| `sync_jobs` | Sync jobs by trigger + status | `trigger == T AND status == S ORDER BY started_at DESC` | **Composite** (`trigger ASC, status ASC, started_at DESC`) |
| `coach_conversations` | Conversation drawer list | `archived == false ORDER BY last_message_at DESC` | **Composite** (`archived ASC, last_message_at DESC`) |
| `messages` | Thread transcript | `ORDER BY created_at ASC, sequence ASC` | **Composite** (`created_at ASC, sequence ASC`) |

### 4.2 Verbatim `firestore.indexes.json` (Materialized by `SC-GOV`)

> **Drift Avoidance:** Choose a **single owner** for deploying Firestore indexes in CI — either `firebase deploy --only firestore:indexes` reading `firestore.indexes.json`, or Terraform `google_firestore_index` mirroring these exact definitions. Do not mutate the same indexes from both tools independently.

```json
{
  "indexes": [
    {
      "collectionGroup": "users",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "allowlist_status", "order": "ASCENDING" },
        { "fieldPath": "sync_enabled", "order": "ASCENDING" },
        { "fieldPath": "last_cron_sync_at", "order": "ASCENDING" }
      ]
    },
    {
      "collectionGroup": "activities",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "sport_category", "order": "ASCENDING" },
        { "fieldPath": "started_at", "order": "DESCENDING" }
      ]
    },
    {
      "collectionGroup": "activities",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "sport_category", "order": "ASCENDING" },
        { "fieldPath": "local_date", "order": "DESCENDING" }
      ]
    },
    {
      "collectionGroup": "activities",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "fit_parsed", "order": "ASCENDING" },
        { "fieldPath": "started_at", "order": "DESCENDING" }
      ]
    },
    {
      "collectionGroup": "benchmarks",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "metric_key", "order": "ASCENDING" },
        { "fieldPath": "recorded_date", "order": "ASCENDING" }
      ]
    },
    {
      "collectionGroup": "benchmarks",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "metric_key", "order": "ASCENDING" },
        { "fieldPath": "recorded_date", "order": "DESCENDING" }
      ]
    },
    {
      "collectionGroup": "benchmarks",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "sport_category", "order": "ASCENDING" },
        { "fieldPath": "recorded_date", "order": "DESCENDING" }
      ]
    },
    {
      "collectionGroup": "plans",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "status", "order": "ASCENDING" },
        { "fieldPath": "priority_rank", "order": "ASCENDING" },
        { "fieldPath": "created_at", "order": "DESCENDING" }
      ]
    },
    {
      "collectionGroup": "plans",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "status", "order": "ASCENDING" },
        { "fieldPath": "kind", "order": "ASCENDING" },
        { "fieldPath": "target_date", "order": "ASCENDING" }
      ]
    },
    {
      "collectionGroup": "workouts",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "date", "order": "ASCENDING" },
        { "fieldPath": "sort_order", "order": "ASCENDING" }
      ]
    },
    {
      "collectionGroup": "workouts",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "status", "order": "ASCENDING" },
        { "fieldPath": "date", "order": "ASCENDING" }
      ]
    },
    {
      "collectionGroup": "workouts",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "plan_id", "order": "ASCENDING" },
        { "fieldPath": "date", "order": "ASCENDING" }
      ]
    },
    {
      "collectionGroup": "workouts",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "plan_id", "order": "ASCENDING" },
        { "fieldPath": "status", "order": "ASCENDING" },
        { "fieldPath": "date", "order": "ASCENDING" }
      ]
    },
    {
      "collectionGroup": "life_events",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "active", "order": "ASCENDING" },
        { "fieldPath": "end_date", "order": "ASCENDING" }
      ]
    },
    {
      "collectionGroup": "proposals",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "status", "order": "ASCENDING" },
        { "fieldPath": "created_at", "order": "DESCENDING" }
      ]
    },
    {
      "collectionGroup": "proposals",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "status", "order": "ASCENDING" },
        { "fieldPath": "expires_at", "order": "ASCENDING" }
      ]
    },
    {
      "collectionGroup": "proposals",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "sync_job_id", "order": "ASCENDING" },
        { "fieldPath": "created_at", "order": "DESCENDING" }
      ]
    },
    {
      "collectionGroup": "sync_jobs",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "status", "order": "ASCENDING" },
        { "fieldPath": "started_at", "order": "DESCENDING" }
      ]
    },
    {
      "collectionGroup": "sync_jobs",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "trigger", "order": "ASCENDING" },
        { "fieldPath": "started_at", "order": "DESCENDING" }
      ]
    },
    {
      "collectionGroup": "sync_jobs",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "trigger", "order": "ASCENDING" },
        { "fieldPath": "status", "order": "ASCENDING" },
        { "fieldPath": "started_at", "order": "DESCENDING" }
      ]
    },
    {
      "collectionGroup": "coach_conversations",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "archived", "order": "ASCENDING" },
        { "fieldPath": "last_message_at", "order": "DESCENDING" }
      ]
    },
    {
      "collectionGroup": "messages",
      "queryScope": "COLLECTION",
      "fields": [
        { "fieldPath": "created_at", "order": "ASCENDING" },
        { "fieldPath": "sequence", "order": "ASCENDING" }
      ]
    }
  ],
  "fieldOverrides": [
    {
      "collectionGroup": "streams",
      "fieldPath": "series",
      "indexes": []
    },
    {
      "collectionGroup": "secrets",
      "fieldPath": "wrapped_dek_b64",
      "indexes": []
    },
    {
      "collectionGroup": "secrets",
      "fieldPath": "dek_nonce_b64",
      "indexes": []
    },
    {
      "collectionGroup": "secrets",
      "fieldPath": "ciphertext_b64",
      "indexes": []
    },
    {
      "collectionGroup": "secrets",
      "fieldPath": "data_nonce_b64",
      "indexes": []
    }
  ]
}
```

---

## 5. Security Rules (`firestore.rules`) Specification

### 5.1 Primary Production Contract (Strict API-Only — Zero Client Bypass)

Because **100% of Switchback v1 data access routes through the Cloud Run Rust API** (using Firebase Auth ID token verification + email allowlist + per-user rate limiter + AES-256-GCM envelope decryption + OTel logging + server-side IAM `roles/datastore.user`), the canonical `firestore.rules` file materialized by `SC-GOV` **denies all direct Firebase Client SDK reads and writes globally**.

> **Why NOT grant `request.auth.uid == uid` in v1?**  
> Standard Firebase Google Sign-In issues a valid `request.auth.uid` to *any* Google account unless Identity Platform blocking functions are enabled. Granting client SDK reads/writes on `request.auth.uid == uid` alone would bypass Switchback's email allowlist, rate limiting, and audit logging.

**Verbatim `firestore.rules` (materialized by `SC-GOV`):**

```text
rules_version = '2';

// Switchback v1 — Strict API-Only Security Rules
// All data access flows through the Cloud Run Axum API (IAM roles/datastore.user),
// which enforces Firebase ID token verification, email allowlist, rate limits,
// validation, envelope decryption, and structured audit logging.
// Direct Firebase Client SDK access is DENIED by default across every path.
service cloud.firestore {
  match /databases/{database}/documents {

    // Server-only secrets (AES-256-GCM envelope encrypted BYOK keys).
    match /users/{uid}/secrets/{secretId=**} {
      allow read, write: if false;
    }

    // Server-only observability counters & sync concurrency leases.
    match /users/{uid}/usage_monthly/{monthId=**} {
      allow read, write: if false;
    }
    match /users/{uid}/sync_locks/{lockId=**} {
      allow read, write: if false;
    }
    match /users/{uid}/sync_jobs/{jobId=**} {
      allow read, write: if false;
    }

    // User root & all training/health subcollections (API-only in v1).
    match /users/{uid} {
      allow read, write: if false;
    }
    match /users/{uid}/{subcollection=**} {
      allow read, write: if false;
    }

    // Global system configuration & allowlist docs.
    match /system/{docId=**} {
      allow read, write: if false;
    }

    // Default deny-all catch-all.
    match /{document=**} {
      allow read, write: if false;
    }
  }
}
```

### 5.2 Reference Variant — If Direct Client Read Listeners Are Added in Future v2

> **DO NOT deploy this unless Switchback intentionally enables client SDK `onSnapshot` listeners AND mirrors the allowlist in `/system/allowlist` (or Firebase Auth custom claims `allowed: true`).**  
> **Critical Firestore Rule Gotcha:** Overlapping `match` blocks are combined with logical **OR**. Never add a permissive wildcard `match /users/{uid}/{sub=**}` that would accidentally override explicit denies on `/secrets/**`, `/usage_monthly/**`, `/sync_locks/**`, or `/sync_jobs/**`!

```text
rules_version = '2';
service cloud.firestore {
  match /databases/{database}/documents {
    function isSignedInOwner(uid) {
      return request.auth != null
        && request.auth.uid == uid
        && request.auth.token.email_verified == true
        && request.auth.token.switchback_allowed == true;
    }

    function isValidDateString(v) {
      return v is string && v.matches('^\\d{4}-\\d{2}-\\d{2}$');
    }

    // Explicit denials (server-only paths — NEVER grant client access)
    match /system/{docId=**} { allow read, write: if false; }
    match /users/{uid}/secrets/{provider=**} { allow read, write: if false; }
    match /users/{uid}/usage_monthly/{monthId=**} { allow read, write: if false; }
    match /users/{uid}/sync_locks/{lockId=**} { allow read, write: if false; }

    // Read-only telemetry & server-managed job logs for owner
    match /users/{uid}/sync_jobs/{jobId} {
      allow read: if isSignedInOwner(uid);
      allow write: if false;
    }
    match /users/{uid}/wellness/{dateId} {
      allow read: if isSignedInOwner(uid);
      allow write: if false;
    }
    match /users/{uid}/activities/{activityId} {
      allow read: if isSignedInOwner(uid);
      allow write: if false;
      match /streams/{chunkId} {
        allow read: if isSignedInOwner(uid);
        allow write: if false;
      }
    }
    match /users/{uid}/physio_zones/{docId} {
      allow read: if isSignedInOwner(uid);
      allow write: if false;
    }
    match /users/{uid}/benchmarks/{benchmarkId} {
      allow read: if isSignedInOwner(uid);
      allow write: if false;
    }
    match /users/{uid}/plans/{planId} {
      allow read: if isSignedInOwner(uid);
      allow write: if false;
    }
    match /users/{uid}/workouts/{workoutId} {
      allow read: if isSignedInOwner(uid);
      allow write: if false;
    }
    match /users/{uid}/proposals/{proposalId} {
      allow read: if isSignedInOwner(uid);
      allow write: if false;
    }
    match /users/{uid}/coach_conversations/{conversationId} {
      allow read: if isSignedInOwner(uid);
      allow write: if false;
      match /messages/{messageId} {
        allow read: if isSignedInOwner(uid);
        allow write: if false;
      }
    }

    // Example strict schema validation if direct client life_event create were ever allowed
    match /users/{uid}/life_events/{eventId} {
      allow read: if isSignedInOwner(uid);
      allow create: if isSignedInOwner(uid)
        && request.resource.data.keys().hasOnly([
             'id', 'kind', 'title', 'notes', 'start_date', 'end_date',
             'severity', 'impact_tags', 'active', 'schema_version', 'created_at', 'updated_at'
           ])
        && request.resource.data.id == eventId
        && request.resource.data.kind in ['travel', 'illness', 'late_night', 'injury', 'note']
        && request.resource.data.severity in ['low', 'moderate', 'high']
        && request.resource.data.title is string && request.resource.data.title.size() <= 120
        && request.resource.data.notes is string && request.resource.data.notes.size() <= 2000
        && isValidDateString(request.resource.data.start_date)
        && isValidDateString(request.resource.data.end_date)
        && request.resource.data.active == true
        && request.resource.data.schema_version == 1;
      allow update, delete: if false;
    }

    // Default deny
    match /{document=**} {
      allow read, write: if false;
    }
  }
}
```

---

## 6. Transactions, Atomicity, Concurrency & Idempotency Rules

### 6.1 Proposal 1-Click Accept (Double-Click & Race Safe)

- **Endpoint action:** `POST /api/v1/proposals/{proposalId}/accept` (accepts optional `idempotency_token` / `Idempotency-Key` header).
- **Exact Firestore v1 REST protocol (`readWrite` transaction):**
  1. `POST :beginTransaction` with `{ "options": { "readWrite": {} } }`.
  2. `POST :batchGet` passing `transaction` ID to read `proposals/{proposalId}` plus every referenced `target_collection/{target_id}` in `diff_ops`. (Confirm every target path strictly starts with `users/{uid}/workouts/` or `users/{uid}/plans/`!)
  3. **Pure decision check:**
     - If `proposal` missing → rollback, return `404`.
     - If `proposal.status == "accepted"` **and** `request.idempotency_token != null` **and** `proposal.accepted_request_id == request.idempotency_token` → rollback, return **`200 OK` (idempotent replay, zero duplicate writes)**.
     - If `proposal.status != "pending"` → rollback, return `409 Conflict` (`proposal_already_resolved`).
     - If `proposal.expires_at <= now` → rollback, optionally transition status to `"expired"`, return `409 Conflict` (`proposal_expired`).
     - Verify `proposal.diff_ops.len() <= 50` (always well below Firestore's 500-write/commit limit).
  4. `POST :commit` with `transaction` ID containing:
     - All `diff_ops` mutations (saving `original_snapshot` on modified workouts, setting `modified_by_proposal_id = proposalId`, updating `updated_at`).
     - Update on `proposals/{proposalId}` with **`currentDocument: { "updateTime": proposal.update_time }`** precondition setting `status = "accepted"`, `accepted_request_id = token`, `resolved_at = now`, `resolved_by = uid`, `version = version + 1`, `updated_at = now` (via explicit `updateMask.fieldPaths`).
  5. On HTTP `409` / `ABORTED` contention error: retry whole steps 1–4 with jittered backoff (max **3 retries**; e.g., 50ms, 150ms, 350ms). On retry, step 3 detects already-accepted state and guarantees the schedule is **never** mutated twice.
- **Dismiss / Escalate:** Single-doc `:commit` with `currentDocument.updateTime` precondition checking `status == "pending"`.

### 6.2 Activity Sync Upsert (Zero Duplicate Activities)

- **Deterministic doc ID:** `{provider}__{provider_activity_id}` (e.g., `garmin_personal_api__18492017482`).
- Re-syncing the same date window executes an `update` with `updateMask.fieldPaths` covering provider-ingested & recomputed metrics only — preserving `user_notes`, `perceived_exertion`, `matched_workout_id`, `matched_plan_id`, `adherence_status`, and `adherence_score` unless the matching engine explicitly updates them.
- `dedup_fingerprint` indexes future cross-provider overlap detection without mutating primary doc IDs.

### 6.3 Activity Streams Commit Order (No Partial Reads)

1. Parse FIT/ZIP in memory into chunks of `<= 600` samples (`chunk_0000`, `chunk_0001`, ...).
2. Read existing `stream_chunk_count` (`old_chunk_count`) on `/users/{uid}/activities/{activityId}`, then commit all new chunks in batches of `STREAM_BATCH_SIZE = 100` writes per `:commit` (respecting 500-write and 10 MiB request limits).
3. **Only after all chunks succeed:** patch parent `activities/{activityId}` setting `fit_parsed = true`, `stream_chunk_count = N`, `stream_sample_count`, `stream_resolution`, `fit_parse_error = null`.
   - For lazy on-demand parsing (`apply_parsed_fit_enrichment`), the parent `updateMask` is `["fit_parsed", "fit_parse_error", "stream_chunk_count", "stream_sample_count", "stream_resolution", "laps", "hr_zones_sec", "updated_at"]`, plus `power_zones_sec`, `normalized_power_w`, and `max_power_w` when present (`Some`).
   - For `replace_activity_streams` (direct upload / eager sync), the parent `updateMask` updates `fit_parsed`, `fit_parse_error`, `stream_chunk_count`, `stream_sample_count`, `stream_resolution`, and `updated_at`.
4. If re-parsing shrank chunk count from `old_N > N`, delete trailing stale chunks `chunk_N .. chunk_{old_N - 1}` in cleanup batches of `100`.
5. On failure at step 2 or 3, leave `fit_parsed = false` and write sanitized `fit_parse_error` (max `300` chars).

### 6.4 Daily Wellness Partial-Sync Preservation

- Build `updateMask.fieldPaths` dynamically from *only* the non-null sections returned by the sync window (e.g., `["date", "steps", "body_battery", "stress", "updated_at"]`).
- Never overwrite morning `sleep` or `hrv` with `null` during an evening sync that omits sleep data.
- Recompute `readiness` map in pure `switchback-engine` over trailing 30d wellness + activity load, writing `readiness.*` fields explicitly.

### 6.5 Sync Concurrency Lease (`sync_locks/current`)

- Acquire inside a `readWrite` transaction:
  - Read `users/{uid}/sync_locks/current`.
  - If exists **and** `lease_expires_at > now` → rollback; manual returns `409 Conflict` (`sync_in_progress`), cron logs `skipped`.
  - Otherwise write lock `{ job_id, trigger, acquired_at: now, lease_expires_at: now + 180s, updated_at: now }` **and** create `sync_jobs/{jobId}` (`status: "running"`) atomically in the same `:commit`.
- Release inside a `readWrite` transaction on completion/failure:
  - Read lock; delete/expire lock **only if** `lock.job_id == jobId` (fencing token prevents a stalled worker from releasing a newer run's lock).
  - Finalize `sync_jobs/{jobId}` (`completed | partial | failed`, `finished_at`, `duration_ms`, `counts`, sanitized `error_summary`).
- Also enforce `cron_slot` check (`users/{uid}.last_cron_slot != current_local_slot`) so Cloud Scheduler retries never run twice in the same local hour.

### 6.6 Monthly Usage Atomic Increments (`usage_monthly/{YYYY-MM}`)

- Never do read-modify-write for counters! Use Firestore v1 REST `writes[].updateTransforms` alongside `update` on the same `Write` object (preferred over the older split `transform.fieldTransforms` operation):
  - `increment: { "integerValue": "<delta>" }` on `llm_requests`, `llm_input_tokens`, `llm_output_tokens`, `llm_cost_micro_usd`, `jev_requests`, `jev_input_tokens`, `jev_output_tokens`, `jev_cost_micro_usd`, `by_provider.<p>.requests`, `by_provider.<p>.input_tokens`, `by_provider.<p>.output_tokens`, `by_provider.<p>.cost_micro_usd`, `sync_*`, `fit_files_parsed`, `proposals_generated`.
  - `setToServerValue: "REQUEST_TIME"` on `updated_at`.
- Set `updateMask: { "fieldPaths": ["id", "month", "schema_version"] }` on the paired `update` write so metadata initializes cleanly on first write of the month without resetting counters or overwriting `created_at` (set `created_at` once via a preceding `currentDocument: { "exists": false }` init write when missing, or treat `updated_at` / `month` as canonical and initialize `created_at` on `404` create).

### 6.7 BYOK Secret Write & Delete Atomicity

- **Create/Rotate:** Generate a fresh 32-byte DEK and two fresh 12-byte CSPRNG nonces per write. In **one `:commit`**, full-replace `/users/{uid}/secrets/{provider}` (no partial merges!) AND update `/users/{uid}.providers.{provider}` (`configured: true`, `masked_suffix`, `status: "active"`, `updated_at`). Zeroize plaintext DEK and key buffers in memory after encryption.
- **Delete:** In **one `:commit`**, `delete` `/users/{uid}/secrets/{provider}` AND update `/users/{uid}.providers.{provider}` (`configured: false`, `masked_suffix: null`, `status: "unconfigured"`, `updated_at`).

### 6.8 Benchmarks & Plans

- **Benchmarks:** Deterministic doc ID `{YYYY-MM-DD}__{metric_key}` ensures multiple syncs in one day upsert cleanly instead of duplicating chart points.
- **Plans:** Create plan + initial workouts in atomic chunks `<= 400` writes. Deleting a plan defaults to **soft-archive** (`status: "archived"`, `archived_at = now`) to preserve training history and matched activities. Changing `plan.priority` updates `plan_priority` on future `"planned"` workouts in the same batch/chunked commit.
- **Coach messages:** Read `coach_conversations/{id}` in a transaction to assign `sequence = last_sequence + 1`, insert `messages/{msgId}`, and update `last_sequence`, `message_count`, `last_message_at`, and token/cost counters atomically.

---

## 7. Schema Evolution & Migration Rules

Firestore is schemaless at storage level, so schema discipline is enforced in code + `schema_version`:
1. **Additive-only first:** New fields must be `Option<T>` with `#[serde(default)]` in Rust decoders so old `schema_version = 1` documents decode seamlessly with zero downtime.
2. **Never rename or drop in one step:** Add new field → dual-read old/new → backfill lazily on write or via bounded background job → remove old field in a future major release.
3. **Deployment ordering:** Always deploy `firestore.indexes.json` (wait for `READY` state) **before** deploying backend code that executes queries requiring new composite indexes. Deploy `firestore.rules` changes before enabling any new access path.
4. **Reversible contract:** No destructive migrations exist in v1; if `schema_version` increments to `2`, keep a pure `v1_to_v2` transform helper covered by unit tests using checked-in v1 JSON fixtures.

---

## 8. Data Retention, Capacity & Cost Estimate

### 8.1 Cloud Firestore Permanent Free Tier Baseline

> **Region Eligibility Caveat:** GCP's Firestore permanent free tier applies to **one `(default)` database** per project in eligible regions (e.g., `nam5`, `us-central1`, `us-west1`, `us-east1`, `us-east4`). Verify region eligibility before provisioning `infra/modules/firestore`.

| Quota | Free Tier Limit |
| :--- | :--- |
| Stored data (incl. indexes & metadata) | **1 GiB** (1,024 MiB) |
| Document reads | **50,000 / day** |
| Document writes | **20,000 / day** |
| Document deletes | **20,000 / day** |
| Network egress | **10 GiB / month** |

### 8.2 Storage Estimate (1 Active Triathlete/Runner per Year)

| Collection | Est. Docs / User / Yr | Avg Doc Size (incl. overhead) | Raw Storage / User / Yr |
| :--- | ---: | ---: | ---: |
| `users`, `physio_zones`, `secrets`, `sync_locks`, `usage_monthly` | ~18 | ~2 KiB | < 0.05 MiB |
| `wellness` | 365 | ~1.5 KiB | ~0.55 MiB |
| `activities` (summary + bounded laps) | 350 | ~2.5 KiB | ~0.88 MiB |
| `benchmarks` (~10 metrics weekly/daily updates) | ~1,500 | ~0.5 KiB | ~0.75 MiB |
| `plans` + `workouts` | ~400 | ~1.2 KiB | ~0.48 MiB |
| `life_events` + `proposals` | ~200 | ~3.0 KiB | ~0.60 MiB |
| `sync_jobs` (90-day retention) | ~180 retained | ~1.0 KiB | ~0.18 MiB |
| `coach_conversations` + `messages` | ~1,000 | ~2.0 KiB | ~2.00 MiB |
| **Subtotal (excluding `streams`)** | ~4,013 | — | **~5.5 MiB / user / yr** |
| `activities/*/streams` (**raw 1 Hz, heavy 8h/wk triathlete**) | ~2,520 chunks (420h ÷ 10m) | ~60 KiB (`series` unindexed) | **~151 MiB / user / yr** |
| `activities/*/streams` (**5s downsampled after 90d**) | ~504 old + ~630 recent | ~60 KiB | **~68 MiB (yr 1), ~30 MiB/yr ongoing** |

> **Capacity Recommendation:** Retain full **1 Hz** streams for the trailing **90 days**, then optionally compact older `streams` chunks to **5-second (0.2 Hz) bucketed averages** (preserving HR/power curve summaries on `activities` & `benchmarks`). This yields **~5×** storage headroom:
> - **1 personal user (raw 1 Hz):** ~157 MiB/yr → **> 6 years** inside 1 GiB free tier.
> - **10 invite-only heavy users (raw 1 Hz):** ~1.57 GiB/yr → exceeds 1 GiB in ~8 months (overage is still negligible — approx. `~$0.10–$0.20/mo` at `~$0.18/GiB/mo` US region reference pricing; verify with GCP Pricing Calculator).
> - **10 invite-only users (90d 1 Hz → 5s compaction):** ~350 MiB/yr steady state → **~3 years** inside 1 GiB free tier!

### 8.3 Daily Read / Write Budget Estimate

| Workload | 1 User (reads / writes per day) | 10 Invite-Only Users (reads / writes per day) | % of Free Tier (10 Users) |
| :--- | ---: | ---: | ---: |
| Cron sync (2×/day; ~150 reads, ~25 writes/sync) | 300 R / 50 W | 3,000 R / 500 W | 6.0% R / 2.5% W |
| Hourly cron eligibility check (`users` query) | 24 R / 0 W | 240 R / 0 W | 0.5% R / 0% W |
| Interactive app (~20 views/day/user; bounded queries) | ~600 R / ~15 W | ~6,000 R / ~150 W | 12.0% R / 0.8% W |
| AI Coach chats (~5 turns/day/user incl. context tools) | ~200 R / ~20 W | ~2,000 R / ~200 W | 4.0% R / 1.0% W |
| **Steady-State Total** | **~1,124 R / ~85 W** | **~11,240 R / ~850 W** | **22.5% R / 4.3% W** |
| **Initial 1-yr Backfill (burst per new user)** | ~500 R / ~3,300 W | Throttle `<= 3` concurrent backfills/day | Safe (< 20K W/day) |

> **Cost Alert:** Remember Firestore bills **1 read minimum per query** even on 0 results, and **1 write per indexed document mutation**. Keeping `streams.series` and `secrets.*_b64` unindexed and avoiding polling loops keeps Switchback firmly at **`$0.00/mo` Firestore cost** for personal/invite-only use (and well inside the `$50/mo` project-wide alert budget if scaled beyond 1 GiB).

### 8.4 Retention Policy Matrix

| Collection | Retention | Action on Expiry / Compaction |
| :--- | :--- | :--- |
| `users`, `physio_zones`, `secrets` | Until user account deletion | Hard delete cascade on account removal |
| `wellness`, `activities`, `benchmarks` | Indefinite (~2.2 MiB/user/yr) | Keep for multi-year CTL/HRV/VO2 trends |
| `activities/*/streams` | **90d full 1 Hz**, then **5s downsample** (optional 2y archive) | Background compaction task (preserving `activities` summary & laps) |
| `plans`, `workouts`, `life_events` | Indefinite (soft-archive plans) | Tiny footprint (< 1 MiB/user/yr) |
| `proposals` | Active indefinite; resolved > 180d eligible for export/prune | Keep resolved proposals for audit unless pruning enabled |
| `sync_jobs` | **90 days** | Prune older job logs via periodic cleanup (keep `usage_monthly` totals) |
| `sync_locks` | Live singleton (`180s` lease TTL) | Overwritten in place |
| `coach_conversations` + `messages` | Indefinite (user-deletable) | Soft-archive or cascade delete on user request |
| `usage_monthly` | **24+ months** | Retain for cost & observability history |
| `system/*` | Indefinite | Manual/admin-managed |

---

## 9. Handoff Checklist for Downstream Scope Cards

- **`SC-GOV`:** Materialize verbatim JSON from [§4.2](#42-verbatim-firestoreindexesjson-materialized-by-sc-gov) into `firestore.indexes.json` and verbatim rules from [§5.1](#51-primary-production-contract-strict-api-only--zero-client-bypass) into `firestore.rules`.
- **`SC-INFRA`:** Provision `google_firestore_database` (`type = "FIRESTORE_NATIVE"`, `name = "(default)"`) in a free-tier-eligible region (`nam5` or `us-central1`) with IAM role `roles/datastore.user` (NOT `owner`/`editor`) granted to the Cloud Run runtime service account. Pick one owner for indexes (Firebase CLI vs Terraform) to avoid drift.
- **`SC-0-BE`:** Implement the typed Firestore v1 REST codec in `firestore.rs` covering: stringified `integerValue`, finite `doubleValue` guard (accepting `integerValue` on `f64` decode), UTC RFC 3339 `timestampValue`, `YYYY-MM-DD`/`YYYY-MM` `stringValue`, `*_b64` `stringValue`, empty `arrayValue`/`mapValue` defaults, strict path-segment regex allowlist, mandatory `updateMask.fieldPaths`, `beginTransaction`/`batchGet`/`commit`/`rollback` with `currentDocument.updateTime`, `updateTransforms` (`increment` + `REQUEST_TIME`), `FIRESTORE_EMULATOR_HOST` support, and 256 KiB soft / 512 KiB hard write size guard.
- **`SC-BE-SYNC-TEL`:** Enforce deterministic IDs (`{provider}__{provider_activity_id}`, `{YYYY-MM-DD}`, `{YYYY-MM-DD}__{metric_key}`, `chunk_{idx:04}`), `sync_locks/current` lease fencing, partial-sync `updateMask` preservation, streams-before-`fit_parsed=true` ordering, AAD-bound AES-256-GCM envelope writes atomic with `users/{uid}.providers.{p}`, and no JWT persistence.
- **`SC-BE-PLAN-PROP`:** Enforce `diff_ops <= 50` + collection allowlist, transactional Proposal 1-click Accept with `idempotency_token` replay (`200`) vs `409 Conflict`, retry on `ABORTED`, soft-archive plans, and `plan_priority` sync.
- **`SC-BE-COACH`:** Enforce monotonic `sequence` assignment in transaction, bounded `content` (32 KiB) & `tool_calls_summary` (16 items), strict YouTube search URL prefix validation on `form_cue_card`, and atomic `usage_monthly` micro-USD increments.
- **`SC-DOCS`:** Reference this frozen contract in `docs/decisions/0003-gcp-serverless-firestore-and-spend-caps.md`.
