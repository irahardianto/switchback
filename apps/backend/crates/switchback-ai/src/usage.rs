//! Token usage accounting and micro-USD cost estimation helpers.
//!
//! All persisted monetary values use integer micro-USD (`1 USD = 1_000_000 micro-USD`)
//! matching `switchback_domain::UsageMonthly` to avoid floating-point drift.

use serde::{Deserialize, Serialize};

use crate::error::AiError;

/// One million tokens (pricing unit denominator).
const TOKENS_PER_MILLION: i128 = 1_000_000;

/// Number of micro-USD in one US dollar.
pub const MICRO_USD_PER_USD: i64 = 1_000_000;

/// Per-million-token pricing expressed in integer micro-USD.
///
/// Built-in rates reflect published vendor tariffs as of Jan 1, 2027; callers may supply
/// custom pricing when vendor tariffs change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelPricing {
    /// Cost per 1,000,000 input tokens in micro-USD.
    pub input_per_million_micro_usd: i64,
    /// Cost per 1,000,000 output tokens in micro-USD.
    pub output_per_million_micro_usd: i64,
}

impl ModelPricing {
    /// Zero-cost pricing (e.g., deterministic mocks).
    pub const ZERO: Self = Self {
        input_per_million_micro_usd: 0,
        output_per_million_micro_usd: 0,
    };

    /// Constructs a new [`ModelPricing`] table entry.
    #[must_use]
    pub const fn new(input_per_million_micro_usd: i64, output_per_million_micro_usd: i64) -> Self {
        Self {
            input_per_million_micro_usd,
            output_per_million_micro_usd,
        }
    }
}

/// Token consumption and estimated micro-USD cost for a single AI call or turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenUsage {
    /// Provider identifier (`"jev"`, `"gemini"`, `"openrouter"`, `"mock"`).
    pub provider: String,
    /// Vendor model name used for the request.
    pub model: String,
    /// Number of input/prompt tokens billed.
    pub input_tokens: u64,
    /// Number of output/completion tokens billed.
    pub output_tokens: u64,
    /// Estimated cost in integer micro-USD.
    pub estimated_cost_micro_usd: i64,
}

impl TokenUsage {
    /// Builds a [`TokenUsage`] record computing `estimated_cost_micro_usd` from built-in rates.
    #[must_use]
    pub fn new(
        provider: impl Into<String>,
        model: impl Into<String>,
        input_tokens: u64,
        output_tokens: u64,
    ) -> Self {
        let provider = provider.into();
        let model = model.into();
        let pricing = pricing_for_model(&provider, &model);
        let estimated_cost_micro_usd =
            estimate_cost_micro_usd(input_tokens, output_tokens, pricing);
        Self {
            provider,
            model,
            input_tokens,
            output_tokens,
            estimated_cost_micro_usd,
        }
    }

    /// Constructs a zero-token usage record for mock or empty responses.
    #[must_use]
    pub fn zero(provider: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            provider: provider.into(),
            model: model.into(),
            input_tokens: 0,
            output_tokens: 0,
            estimated_cost_micro_usd: 0,
        }
    }

    /// Adds token counts and micro-USD cost from `other` into `self` with saturating math.
    pub fn accumulate(&mut self, other: &Self) {
        self.input_tokens = self.input_tokens.saturating_add(other.input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(other.output_tokens);
        self.estimated_cost_micro_usd = self
            .estimated_cost_micro_usd
            .saturating_add(other.estimated_cost_micro_usd);
    }

    /// Converts `estimated_cost_micro_usd` to USD for display/API responses.
    #[must_use]
    pub fn estimated_cost_usd(&self) -> f64 {
        micro_usd_to_usd(self.estimated_cost_micro_usd)
    }
}

/// Returns conservative per-1M-token pricing in micro-USD for a provider and model.
#[must_use]
pub fn pricing_for_model(provider: &str, model: &str) -> ModelPricing {
    let prov = provider.trim().to_ascii_lowercase();
    let model_id = model.trim().to_ascii_lowercase();

    match prov.as_str() {
        "mock" => ModelPricing::ZERO,
        "jev" | "typesafe_jev" => ModelPricing::new(100_000, 300_000),
        "gemini" => gemini_pricing(&model_id),
        "openrouter" => openrouter_pricing(&model_id),
        _ => ModelPricing::new(500_000, 1_500_000),
    }
}

fn gemini_pricing(model_id: &str) -> ModelPricing {
    if model_id.contains("carbon") || model_id.contains("argon") {
        // gemini-4-carbon / gemini-4-argon: $4.00 / 1M input, $20.00 / 1M output.
        ModelPricing::new(4_000_000, 20_000_000)
    } else if model_id.contains("neon") {
        // gemini-4-neon: $3.00 / 1M input, $15.00 / 1M output.
        ModelPricing::new(3_000_000, 15_000_000)
    } else if model_id.contains("pro") {
        // $1.25 / 1M input, $10.00 / 1M output estimate.
        ModelPricing::new(1_250_000, 10_000_000)
    } else if model_id.contains("helium")
        || model_id.contains("hydrogen")
        || model_id.contains("3.8-flash")
        || model_id.contains("3.6-flash")
    {
        // gemini-helium / gemini-4-hydrogen (and 3.6/3.8-flash standard Jan 1, 2027 rate):
        // $1.50 / 1M input, $7.50 / 1M output.
        ModelPricing::new(1_500_000, 7_500_000)
    } else if model_id.contains("3.1-flash-lite") {
        // gemini-3.1-flash-lite: $0.25 / 1M input, $1.50 / 1M output (text/image/video).
        ModelPricing::new(250_000, 1_500_000)
    } else if model_id.contains("2.5-flash-lite") {
        // gemini-2.5-flash-lite: $0.10 / 1M input, $0.40 / 1M output.
        ModelPricing::new(100_000, 400_000)
    } else {
        // gemini-3.5-flash-lite default: $0.30 / 1M input, $2.50 / 1M output.
        ModelPricing::new(300_000, 2_500_000)
    }
}

fn openrouter_pricing(model_id: &str) -> ModelPricing {
    if model_id.contains("deepseek-v4.1-flash") || model_id.contains("minimax-m3.1-flash") {
        // deepseek-v4.1-flash / minimax-m3.1-flash: $0.15 / 1M input, $0.60 / 1M output.
        ModelPricing::new(150_000, 600_000)
    } else if model_id.contains("deepseek-v4-pro") {
        // deepseek-v4-pro: $1.32 / 1M input, $3.96 / 1M output.
        ModelPricing::new(1_320_000, 3_960_000)
    } else if model_id.contains("minimax-m4") {
        // minimax-m4: $0.80 / 1M input, $3.10 / 1M output.
        ModelPricing::new(800_000, 3_100_000)
    } else if model_id.contains("claude-haiku-5") {
        // claude-haiku-5: $0.10 / 1M input, $0.50 / 1M output.
        ModelPricing::new(100_000, 500_000)
    } else if model_id.contains("claude-sonnet") {
        ModelPricing::new(3_000_000, 15_000_000)
    } else if model_id.contains("gpt-5.6-luna") {
        // gpt-5.6-luna: $0.20 / 1M input, $1.20 / 1M output.
        ModelPricing::new(200_000, 1_200_000)
    } else if model_id.contains("gpt-4o-mini") {
        ModelPricing::new(150_000, 600_000)
    } else if model_id.contains("qwen4-35b") {
        // qwen4-35b: $0.02 / 1M input, $0.15 / 1M output.
        ModelPricing::new(20_000, 150_000)
    } else if model_id.contains("gemini") {
        gemini_pricing(model_id)
    } else {
        // Conservative default for unknown OpenRouter model routing.
        ModelPricing::new(1_000_000, 4_000_000)
    }
}

/// Estimates cost in micro-USD using ceiling integer arithmetic so tiny calls never round to zero.
#[must_use]
pub fn estimate_cost_micro_usd(
    input_tokens: u64,
    output_tokens: u64,
    pricing: ModelPricing,
) -> i64 {
    let input_rate = i128::from(pricing.input_per_million_micro_usd.max(0));
    let output_rate = i128::from(pricing.output_per_million_micro_usd.max(0));
    let raw = i128::from(input_tokens)
        .saturating_mul(input_rate)
        .saturating_add(i128::from(output_tokens).saturating_mul(output_rate));
    if raw <= 0 {
        return 0;
    }
    let rounded_up = raw
        .saturating_add(TOKENS_PER_MILLION - 1)
        .checked_div(TOKENS_PER_MILLION)
        .unwrap_or(0);
    i64::try_from(rounded_up).unwrap_or(i64::MAX)
}

/// Converts integer micro-USD into USD floating-point for display formatting only.
#[must_use]
#[allow(clippy::cast_precision_loss)] // Display-only conversion; persisted math stays integer i64.
pub fn micro_usd_to_usd(micro_usd: i64) -> f64 {
    (micro_usd as f64) / (MICRO_USD_PER_USD as f64)
}

/// Checks whether adding `additional_micro_usd` to `spent_micro_usd` exceeds `limit_micro_usd`.
///
/// # Errors
/// Returns [`AiError::BudgetExceeded`] when the projected spend strictly exceeds the limit.
pub fn check_budget(
    spent_micro_usd: i64,
    additional_micro_usd: i64,
    limit_micro_usd: i64,
) -> Result<(), AiError> {
    let projected = spent_micro_usd.saturating_add(additional_micro_usd.max(0));
    if projected > limit_micro_usd {
        return Err(AiError::BudgetExceeded {
            requested_micro_usd: projected,
            limit_micro_usd,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_estimate_cost_micro_usd_rounds_up_nonzero_calls() {
        let pricing = ModelPricing::new(300_000, 2_500_000);
        // 1_000 input -> 300 micro-USD; 200 output -> 500 micro-USD.
        assert_eq!(estimate_cost_micro_usd(1_000, 200, pricing), 800);
        // 1 input token rounds up to 1 micro-USD instead of truncating to 0.
        assert_eq!(estimate_cost_micro_usd(1, 0, pricing), 1);
        assert_eq!(estimate_cost_micro_usd(0, 0, pricing), 0);
    }

    #[test]
    fn test_estimate_cost_micro_usd_saturates_on_huge_counts() {
        let pricing = ModelPricing::new(i64::MAX, i64::MAX);
        assert_eq!(
            estimate_cost_micro_usd(u64::MAX, u64::MAX, pricing),
            i64::MAX
        );
    }

    #[test]
    fn test_token_usage_accumulate_and_pricing_lookup() {
        let mut usage = TokenUsage::new("gemini", "gemini-3.5-flash-lite", 2_000, 1_000);
        assert_eq!(usage.estimated_cost_micro_usd, 600 + 2_500);
        let jev = TokenUsage::new("jev", "jev-latest", 1_000, 100);
        assert_eq!(jev.estimated_cost_micro_usd, 100 + 30);
        usage.accumulate(&jev);
        assert_eq!(usage.input_tokens, 3_000);
        assert_eq!(usage.output_tokens, 1_100);
        assert_eq!(usage.estimated_cost_micro_usd, 3_230);

        let mock = TokenUsage::new("mock", "mock-coach-v1", 500, 500);
        assert_eq!(mock.estimated_cost_micro_usd, 0);
        assert!((mock.estimated_cost_usd() - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_check_budget_allows_at_limit_and_rejects_above() {
        assert!(check_budget(900, 100, 1_000).is_ok());
        assert_eq!(
            check_budget(900, 101, 1_000),
            Err(AiError::BudgetExceeded {
                requested_micro_usd: 1_001,
                limit_micro_usd: 1_000,
            })
        );
    }

    #[test]
    fn test_pricing_for_openrouter_and_gemini_variants() {
        assert_eq!(
            pricing_for_model("gemini", "gemini-3.8-flash"),
            ModelPricing::new(1_500_000, 7_500_000)
        );
        assert_eq!(
            pricing_for_model("gemini", "gemini-3.6-flash"),
            ModelPricing::new(1_500_000, 7_500_000)
        );
        assert_eq!(
            pricing_for_model("gemini", "gemini-helium"),
            ModelPricing::new(1_500_000, 7_500_000)
        );
        assert_eq!(
            pricing_for_model("gemini", "gemini-4-hydrogen"),
            ModelPricing::new(1_500_000, 7_500_000)
        );
        assert_eq!(
            pricing_for_model("gemini", "gemini-4-neon"),
            ModelPricing::new(3_000_000, 15_000_000)
        );
        assert_eq!(
            pricing_for_model("gemini", "gemini-4-carbon"),
            ModelPricing::new(4_000_000, 20_000_000)
        );
        assert_eq!(
            pricing_for_model("gemini", "gemini-4-argon"),
            ModelPricing::new(4_000_000, 20_000_000)
        );
        assert_eq!(
            pricing_for_model("gemini", "gemini-3.1-flash-lite"),
            ModelPricing::new(250_000, 1_500_000)
        );
        assert_eq!(
            pricing_for_model("gemini", "gemini-2.5-flash-lite"),
            ModelPricing::new(100_000, 400_000)
        );
        assert_eq!(
            pricing_for_model("gemini", "gemini-3.5-flash-lite"),
            ModelPricing::new(300_000, 2_500_000)
        );
        assert_eq!(
            pricing_for_model("openrouter", "deepseek/deepseek-v4.1-flash-1214"),
            ModelPricing::new(150_000, 600_000)
        );
        assert_eq!(
            pricing_for_model("openrouter", "deepseek/deepseek-v4-pro"),
            ModelPricing::new(1_320_000, 3_960_000)
        );
        assert_eq!(
            pricing_for_model("openrouter", "minimax/minimax-m3.1-flash"),
            ModelPricing::new(150_000, 600_000)
        );
        assert_eq!(
            pricing_for_model("openrouter", "minimax/minimax-m4"),
            ModelPricing::new(800_000, 3_100_000)
        );
        assert_eq!(
            pricing_for_model("openrouter", "anthropic/claude-haiku-5"),
            ModelPricing::new(100_000, 500_000)
        );
        assert_eq!(
            pricing_for_model("openrouter", "anthropic/claude-sonnet-4"),
            ModelPricing::new(3_000_000, 15_000_000)
        );
        assert_eq!(
            pricing_for_model("openrouter", "openai/gpt-5.6-luna"),
            ModelPricing::new(200_000, 1_200_000)
        );
        assert_eq!(
            pricing_for_model("openrouter", "openai/gpt-4o-mini"),
            ModelPricing::new(150_000, 600_000)
        );
        assert_eq!(
            pricing_for_model("openrouter", "qwen/qwen4-35b"),
            ModelPricing::new(20_000, 150_000)
        );
        assert_eq!(
            pricing_for_model("openrouter", "google/gemini-3.5-flash-lite"),
            ModelPricing::new(300_000, 2_500_000)
        );
        assert_eq!(
            pricing_for_model("openrouter", "google/gemini-helium"),
            ModelPricing::new(1_500_000, 7_500_000)
        );
        assert_eq!(
            pricing_for_model("openrouter", "google/gemini-4-hydrogen"),
            ModelPricing::new(1_500_000, 7_500_000)
        );
        assert_eq!(
            pricing_for_model("openrouter", "google/gemini-4-neon"),
            ModelPricing::new(3_000_000, 15_000_000)
        );
        assert_eq!(
            pricing_for_model("openrouter", "google/gemini-4-carbon"),
            ModelPricing::new(4_000_000, 20_000_000)
        );
        assert_eq!(
            pricing_for_model("openrouter", "google/gemini-4-argon"),
            ModelPricing::new(4_000_000, 20_000_000)
        );
    }
}
