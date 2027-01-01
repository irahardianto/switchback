---
$schema: "https://raw.githubusercontent.com/irahardianto/awesome-agv/main/.agents/skills/structured-spec/spec-schema.json"
spec_id: "ADR-0002-THREE-LAYER-INTELLIGENCE-V1"
title: "Adopt Three-Layer Intelligence Architecture with Pure Rust Math, TypeSafe Jev System One, and Pluggable System Two LLMs"
doc_type: "adr"
status: "accepted"
version: "1.0.0"
owners: ["switchback-architecture"]
created: "2026-12-31"
modified: "2027-01-01"
---

<!-- decision
  id: ADR-0002
  title: Adopt Three-Layer Intelligence Architecture with Pure Rust Math, TypeSafe Jev System One, and Pluggable System Two LLMs
  status: accepted
  context: Switchback must compute accurate physiological load and race predictions, evaluate overtraining risk on every sync and life event without waking expensive frontier LLMs unnecessarily, and deliver streaming conversational coaching with tool calls and form references within a strict $50/mo total spend cap.
  alternatives: ["Three-layer split with 4-lane role-based routing (Pure Rust engine + TypeSafe Jev System One + Gemini 4 Helium planning + DeepSeek V4.1 Flash chat/triage)", "Single-tier monolithic LLM handling math, triage, and coaching", "Purely deterministic rules engine without System One or System Two AI"]
  rationale: Separating deterministic sports science math (0 ms, $0), fast typed System One judgments via TypeSafe Jev (POST /v1/systemone with noul/choice/score and JSON-mode fallback), low-cost interactive chat (DeepSeek V4.1 Flash), and smart escalation to Gemini 4 Helium for plan creation and schedule adjustments prevents hallucinated metrics, minimizes token spend, and supports BYOK multi-provider flexibility.
  consequences: Positive: Zero hallucinated physiological metrics, ~80% reduction in unnecessary planning LLM calls on routine turns, deterministic unit-testable sports science, and vendor-neutral LLM/Jev interfaces. Negative: Distinct routing lanes to configure, test, and observe, plus a JSON-mode fallback path when a user does not configure a Jev API key.
-->

## Context

Endurance training software fails in two opposite ways: purely rigid rule engines break down when real-world life events (travel, poor sleep, illness, multi-plan conflicts) interact ambiguously, while passing raw telemetry straight to a frontier LLM for every sync and calculation introduces latency, cost blowups, and hallucinated pace/power math.

Switchback operates under three architectural requirements (`.agentwork/scout-tech.md` §1, `.agentwork/api_contracts.md` §5, §9–10, `.agentwork/db_contracts.md` §2.11, §2.13–2.14):

1. **Zero hallucinated telemetry:** Load metrics (`CTL`, `ATL`, `TSB`, `ACWR`), baselines, and race/power/swim predictions (`VDOT`, `FTP`, `CSS`) must be exact and reproducible.
2. **Cost & latency discipline:** Daily syncs (2×/day cron plus manual syncs) and Coach chat turns must stay fast and well inside the `$50/mo` project spend ceiling.
3. **BYOK & provider resilience:** Users may supply encrypted BYOK keys for any subset of `typesafe_jev`, `gemini`, and `openrouter` (or rely on optional server defaults for the owner account). The system must degrade gracefully if Jev is unconfigured and run deterministically with zero external calls in `AI_MODE=mock`.

## Decision

We adopt a **Three-Layer Intelligence Architecture** using **4-lane role-based model routing** across two dedicated workspace crates (`switchback-engine` and `switchback-ai`):

1. **Layer 1 — Pure Rust Deterministic Engine (`switchback-engine`):**
   - Contains **zero I/O, zero async, and zero LLM dependencies**.
   - Computes Banister `CTL`/`ATL`/`TSB`, `ACWR` zones, 7-day and 30-day rolling HRV/RHR baselines, sleep debt, HR and power zone distributions, running VDOT/Riegel predictions (`5K`, `10K`, `Half Marathon`, `Marathon`), cycling FTP/W/kg and power curves (`5s`, `1m`, `5m`, `20m`, `60m`), swimming Critical Swim Speed (`CSS`), and workout-to-plan adherence matching.
   - Executes in `0 ms` external latency at `$0` marginal cost; outputs are persisted directly and never altered by an LLM.

2. **Layer 2 — System One Triage & Routing (`switchback-ai` `SystemOneClient`):**
   - Primary implementation targets **TypeSafe Jev** (`POST https://api.typesafe.ai/v1/systemone`, `Authorization: Bearer <key>`, `model: "jev-latest"`, `8s` outbound timeout, max `32 MiB` finite-number JSON payload, exponential backoff on `429` honoring `retry-after` and `529`).
   - Batches independent questions in a single parallel `POST /v1/systemone` call using Jev's typed primitives:
     - `noul` (`0.0..=1.0` probability; `>= 0.7` yes, `<= 0.3` no, `(0.3, 0.7)` uncertain) for parallel risk checks (`overtraining_risk`, `missed_key_session`, `schedule_conflict`) and post-generation safety verification.
     - `choice` (`1..=255` options returning `choice`, `confidence`, and `probabilities`) for action triage (`keep_plan`, `downgrade_today`, `swap_rest`, `restructure_week`) and Coach chat intent routing (`general_qa`, `explain_adjustment`, `create_plan`, `modify_plan`, `form_guidance`, `recovery_triage`).
     - `score` (`1..=10` ordered concrete levels returning probability-weighted `score` and `confidence`) for session-readiness fit.
   - **Graceful fallback (Lane 2b):** When a user has no `typesafe_jev` key (and no `DEFAULT_JEV_API_KEY` is configured), `SystemOneClient` falls back seamlessly to `LlmFallbackSystemOne` in strict JSON mode using `AI_FALLBACK_TRIAGE_MODEL` if set, else preferring **OpenRouter** `deepseek/deepseek-v4.1-flash-1214` (`$0.15 / $0.60` per 1M tokens) or **Gemini** `gemini-3.5-flash-lite` (`$0.30 / $2.50` per 1M tokens), or deterministic rules if no LLM key is configured.

3. **Layer 3 — Role-Based System Two Coaching & Planning (`switchback-ai` `trait LlmProvider`):**
   - Abstracts **Gemini Developer API** (`https://generativelanguage.googleapis.com`, default `gemini-helium`) and **OpenRouter** (`https://openrouter.ai/api`, OpenAI-compatible, default `deepseek/deepseek-v4.1-flash-1214`) behind `#[async_trait] pub trait LlmProvider: Send + Sync` (`Arc<dyn LlmProvider>`), respecting per-user `llm_provider_preference` (`auto`, `gemini`, `openrouter`), optional `llm_model`, and server-level env overrides.
   - **4-Lane Routing Table (as of `2027-01-01`):**

     | Lane | Workload | Env Override | Preferred Provider & Model | Fallback | Published Rate (in / out per 1M) |
     | :--- | :--- | :--- | :--- | :--- | :--- |
     | **1. Triage (Primary)** | Sync/event risk scoring, intent routing, safety check | — | TypeSafe Jev `jev-latest` | Lane 2 | `$0.10 / $0.30` (est.) |
     | **2. Triage (Fallback)** | JSON-mode System One when no Jev key exists | `AI_FALLBACK_TRIAGE_MODEL` | OpenRouter `deepseek/deepseek-v4.1-flash-1214` | Gemini `gemini-3.5-flash-lite` | `$0.15 / $0.60` (Gemini `$0.30 / $2.50`) |
     | **3. Chat** | Routine Q&A, telemetry lookup, workout explanation, form cues | `AI_CHAT_MODEL` | OpenRouter `deepseek/deepseek-v4.1-flash-1214` | Gemini `gemini-helium` | `$0.15 / $0.60` |
     | **4. Planning** | Multi-week plan creation (`CreatePlan`) & schedule adjustments (`ModifyPlan`) | `AI_PLANNING_MODEL` | Gemini `gemini-helium` (covered by native GCP spend cap) | OpenRouter `google/gemini-helium` | `$1.50 / $7.50` |

   - **Smart Escalation:** Every Coach turn runs Layer 2 intent classification first. Routine intents (`general_qa`, `explain_adjustment`, `form_guidance`, `recovery_triage`) execute on `chat_llm` (`DeepSeek V4.1 Flash`). Only `create_plan` and `modify_plan` escalate automatically to `planning_llm` (`Gemini 4 Helium`). Env overrides route automatically to OpenRouter when the model ID contains `/`, else Gemini if available, else OpenRouter.
   - **Live-verified Gemini API rules (`2027-01-01`):** Additional catalog rates tracked in `switchback_ai::usage` include `gemini-4-hydrogen` (`$1.50 / $7.50`), `gemini-4-neon` (`$3.00 / $15.00`), `gemini-4-carbon` / `gemini-4-argon` (`$4.00 / $20.00`), `deepseek-v4-pro` (`$1.32 / $3.96`), `minimax-m3.1-flash` (`$0.15 / $0.60`), `minimax-m4` (`$0.80 / $3.10`), `claude-haiku-5` (`$0.10 / $0.50`), `gpt-5.6-luna` (`$0.20 / $1.20`), and `qwen4-35b` (`$0.02 / $0.15`). Because Gemini 3.5+ and Gemini 4 (`helium`/`hydrogen`/`neon`/`carbon`) APIs deprecate `temperature`, `top_p`, and `top_k`, `build_gemini_request` and `build_gemini_json_request` omit `temperature` (`None`).
   - Fires only on demand or when Layer 2 escalates: interactive AI Coach turns stream over SSE (`meta`, `delta`, `tool_call`, `proposal_card`, `form_cue`, `done`, `error`) within a `55s` route timeout (`30s` non-stream / `20s` SSE first-byte upstream timeout).
   - **Scoped tools & safe form references:** The Coach invokes read/propose tools mapped to existing feature services and emits `form_cue` cards whose `youtube_search_url` is constructed server-side (`https://www.youtube.com/results?search_query=<percent-encoded sanitized query>`), never accepting raw LLM URLs. The frontend independently validates the exact prefix before rendering `<a href=... target="_blank" rel="noopener noreferrer">`.
   - **Token & cost accounting:** Every Layer 2 and Layer 3 call records `input_tokens`, `output_tokens`, and micro-USD cost atomically in `/users/{uid}/usage_monthly/{YYYY-MM}` via Firestore `increment` transforms.

## Alternatives Considered

### Option A: Three-Layer Split with 4-Lane Role-Based Routing
- **Pros:** Deterministic math cannot be hallucinated; Jev evaluates multiple typed `noul`/`choice`/`score` signals in parallel in milliseconds; routine chat runs on `$0.15 / $0.60` `DeepSeek V4.1 Flash` while only planning/adjustment turns escalate to `$1.50 / $7.50` `Gemini 4 Helium` (covered by the GCP native spend cap); clean env overrides let operators swap any lane without code changes.
- **Cons:** Requires maintaining two AI client contracts (`SystemOneClient` and `LlmProvider`), role-based resolution logic, and deterministic mocks.
- **Effort:** Medium.

### Option B: Single-Tier Monolithic LLM for All Math, Triage, and Coaching
- **Pros:** One API client and prompt pipeline.
- **Cons:** Risks hallucinated CTL/ACWR/VDOT numbers, triggers full LLM completions on every cron sync (even when recovery is normal), lacks calibrated probability outputs (`noul`/`score`) for risk thresholds, and burns monthly spend caps faster.
- **Effort:** Low initial code, high reliability and cost overhead.

### Option C: Purely Deterministic Threshold Rules Without System One or System Two AI
- **Pros:** Zero external AI latency or API cost.
- **Cons:** Cannot interpret unstructured life-event notes (e.g., red-eye flights, work stress, illness nuances), cannot synthesize contextual multi-plan diffs across `Primary` and `Supporting` goals, and cannot provide conversational coaching.
- **Effort:** Low-to-medium, but fails product requirements.

## Rationale

Option A matches each class of work to the lowest-cost, highest-reliability mechanism. Pure Rust handles every numerical computation in `switchback-engine` with deterministic unit tests. TypeSafe Jev turns structured athlete state plus life-event context into calibrated probabilities (`noul`), bounded discrete routing (`choice`), and readiness fit (`score`) in one parallel request, gating when expensive System Two generation is actually needed. Splitting System Two between `DeepSeek V4.1 Flash` for high-frequency chat/fallback triage and `Gemini 4 Helium` for multi-step plan creation and schedule adjustments keeps routine UX fast and inexpensive while preserving strong reasoning where mistakes hurt training plans.

## Consequences

### Positive
- Zero hallucinated training load or race predictions: every numeric benchmark comes from pure, unit-tested Rust functions.
- Routine syncs avoid System Two token spend when Layer 2 confirms `keep_plan` with low risk probabilities.
- Routine Coach Q&A avoids frontier planning token rates by defaulting to `deepseek/deepseek-v4.1-flash-1214`, while planning turns escalate seamlessly to `gemini-helium`.
- Complete local/CI determinism: `AI_MODE=mock` exercises the entire sync, proposal, and Coach SSE pipeline with zero network calls.
- Eliminates hallucinated dead YouTube links and YouTube Data API quota overhead via server-constructed search deep links.

### Negative
- Two AI abstraction boundaries (`SystemOneClient` and `LlmProvider`) plus the `LlmProvider` JSON-mode fallback and role-based router must stay aligned on prompt/schema expectations.
- Upstream rate limits (`429`) or overload (`529`) on Jev/Gemini/OpenRouter require bounded retries and clean SSE `event: error` handling so partial streams never silently fail.

### Risks
- **Jev JSON schema or model drift:** Mitigated by pinning `model: "jev-latest"`, strict serde validation on `SystemOneResponse`, and automatic fallback to `LlmFallbackSystemOne` (`AI_FALLBACK_TRIAGE_MODEL` / `deepseek/deepseek-v4.1-flash-1214` / `gemini-3.5-flash-lite`) bounded by an `8s` timeout.
- **Gemini model lifecycle & multi-turn `thought_signature` handling:** Mitigated by defaulting planning to live-verified `gemini-helium` / `google/gemini-helium`, triage fallback to `gemini-3.5-flash-lite`, omitting deprecated `temperature` sampling parameters for Gemini 3.5+ and Gemini 4 (`helium`/`hydrogen`/`neon`/`carbon`), and exposing `AI_PLANNING_MODEL`, `AI_CHAT_MODEL`, and `AI_FALLBACK_TRIAGE_MODEL` overrides; preserving Gemini 3.x/4 `thought_signature` tokens across multi-turn tool calls in `ToolCall` is tracked as a future enhancement.
- **Unsafe or malformed LLM proposal diffs:** Mitigated by running Layer 2 post-generation safety verification, enforcing strict `diff_ops <= 50` and `workouts`/`plans` collection allowlists in `proposals`, and requiring explicit 1-click user approval (`Accept`) before mutating any schedule.

## Related
- Architectural Patterns @architectural-pattern.md
- Security Mandate @security-mandate.md
- [`docs/design-spec.md`](../design-spec.md) (§5 Three-Layer Intelligence Architecture)
- [`.agentwork/scout-tech.md`](../../.agentwork/scout-tech.md) (§1 TypeSafe Jev API)
- [`.agentwork/api_contracts.md`](../../.agentwork/api_contracts.md) (§9–10 Proposals & Coach SSE)
- [`.agentwork/db_contracts.md`](../../.agentwork/db_contracts.md) (§2.11, §2.13, §2.14)
