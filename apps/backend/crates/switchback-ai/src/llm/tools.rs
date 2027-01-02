//! Scoped AI Coach tool definitions and safe form-cue builder.
//!
//! All write-side tools emit proposals for explicit user confirmation — never direct
//! mutations. Form cues always build `YouTube` search deep links server-side.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::AiError;
use crate::llm::types::ToolDefinition;
use crate::youtube::build_youtube_search_url;

/// Canonical names of the eight scoped tools exposed to the Switchback AI Coach.
pub mod tool_names {
    /// Read athlete readiness overview and load metrics.
    pub const GET_READINESS_SUMMARY: &str = "get_readiness_summary";
    /// List recent synced activities and training load.
    pub const LIST_RECENT_ACTIVITIES: &str = "list_recent_activities";
    /// Compute deterministic year-over-year, month-over-month, and multi-year training comparisons.
    pub const GET_TRAINING_COMPARISONS: &str = "get_training_comparisons";
    /// Read active training plans and goals.
    pub const GET_ACTIVE_PLANS: &str = "get_active_plans";
    /// Read the merged multi-plan daily schedule and conflict flags.
    pub const GET_UNIFIED_SCHEDULE: &str = "get_unified_schedule";
    /// Propose an inline confirmation diff adjusting existing scheduled sessions.
    pub const PROPOSE_SCHEDULE_ADJUSTMENT: &str = "propose_schedule_adjustment";
    /// Propose a new parallel training plan for athlete confirmation.
    pub const PROPOSE_NEW_PLAN: &str = "propose_new_plan";
    /// Look up structured biomechanical form cues with a safe `YouTube` search query.
    pub const LOOKUP_FORM_CUES: &str = "lookup_form_cues";

    /// Ordered list of all allowlisted coach tool names.
    pub const ALL: [&str; 8] = [
        GET_READINESS_SUMMARY,
        LIST_RECENT_ACTIVITIES,
        GET_TRAINING_COMPARISONS,
        GET_ACTIVE_PLANS,
        GET_UNIFIED_SCHEDULE,
        PROPOSE_SCHEDULE_ADJUSTMENT,
        PROPOSE_NEW_PLAN,
        LOOKUP_FORM_CUES,
    ];
}

/// Structured biomechanical cue payload paired with a server-constructed `YouTube` search link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormCue {
    /// Exercise or drill name.
    pub exercise: String,
    /// Actionable concise form checkpoints.
    pub cues: Vec<String>,
    /// Server-built safe `https://www.youtube.com/results?search_query=...` URL.
    pub youtube_search_url: String,
}

/// Constructs a [`FormCue`] ensuring `youtube_search_url` is strictly built server-side.
///
/// # Errors
/// Returns [`AiError::BadRequest`] if `exercise` is empty or `search_query` fails URL validation.
pub fn build_form_cue(
    exercise: &str,
    cues: Vec<String>,
    search_query: &str,
) -> Result<FormCue, AiError> {
    let trimmed_exercise = exercise.trim();
    if trimmed_exercise.is_empty() {
        return Err(AiError::BadRequest(
            "form cue exercise name cannot be empty".to_owned(),
        ));
    }
    let cleaned_cues: Vec<String> = cues
        .into_iter()
        .map(|cue| cue.trim().to_owned())
        .filter(|cue| !cue.is_empty())
        .collect();
    let youtube_search_url = build_youtube_search_url(search_query)?;
    Ok(FormCue {
        exercise: trimmed_exercise.to_owned(),
        cues: cleaned_cues,
        youtube_search_url,
    })
}

/// Returns `true` when `name` matches one of Switchback's allowlisted coach tools.
#[must_use]
pub fn is_known_coach_tool(name: &str) -> bool {
    tool_names::ALL.contains(&name)
}

/// Returns JSON Schema definitions for all eight scoped Switchback AI Coach tools.
#[must_use]
pub fn coach_tool_definitions() -> Vec<ToolDefinition> {
    vec![
        read_tools_readiness(),
        read_tools_activities(),
        read_tools_training_comparisons(),
        read_tools_active_plans(),
        read_tools_unified_schedule(),
        propose_schedule_adjustment_tool(),
        propose_new_plan_tool(),
        lookup_form_cues_tool(),
    ]
}

fn read_tools_readiness() -> ToolDefinition {
    ToolDefinition {
        name: tool_names::GET_READINESS_SUMMARY.to_owned(),
        description: "Fetch the athlete's latest readiness score, HRV/RHR deltas, sleep debt, CTL/ATL/TSB/ACWR, and active life events.".to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "date": {
                    "type": "string",
                    "description": "Optional ISO calendar date (YYYY-MM-DD); defaults to today in the athlete's timezone."
                }
            },
            "additionalProperties": false
        }),
    }
}

fn read_tools_activities() -> ToolDefinition {
    ToolDefinition {
        name: tool_names::LIST_RECENT_ACTIVITIES.to_owned(),
        description: "List recent synced workouts with sport, duration, distance, average HR/power, pace, and training load.".to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "limit": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": 30,
                    "description": "Maximum number of recent activities to return."
                },
                "sport": {
                    "type": "string",
                    "enum": ["running", "cycling", "swimming", "triathlon", "strength", "other"],
                    "description": "Optional sport category filter."
                }
            },
            "additionalProperties": false
        }),
    }
}

fn read_tools_training_comparisons() -> ToolDefinition {
    ToolDefinition {
        name: tool_names::GET_TRAINING_COMPARISONS.to_owned(),
        description: "Compute deterministic year-over-year (YTD and calendar years) and month-over-month training volume, load/CTL, wellness, and benchmark comparisons.".to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "as_of_date": {
                    "type": "string",
                    "description": "Optional anchor date YYYY-MM-DD (defaults to athlete local today)."
                },
                "years": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": 5,
                    "description": "Years of history to compare (default 3)."
                },
                "sport": {
                    "type": "string",
                    "enum": ["running", "cycling", "swimming", "triathlon", "strength", "other"]
                }
            },
            "additionalProperties": false
        }),
    }
}

fn read_tools_active_plans() -> ToolDefinition {
    ToolDefinition {
        name: tool_names::GET_ACTIVE_PLANS.to_owned(),
        description: "Retrieve the athlete's active parallel training plans including kind (date_bound or ongoing), priority (primary or supporting), goals, and weekly targets.".to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "status": {
                    "type": "string",
                    "enum": ["active", "paused", "completed", "archived"]
                }
            },
            "additionalProperties": false
        }),
    }
}

fn read_tools_unified_schedule() -> ToolDefinition {
    ToolDefinition {
        name: tool_names::GET_UNIFIED_SCHEDULE.to_owned(),
        description: "Retrieve the merged daily schedule across all active plans, showing planned load, daily budget, and conflict flags.".to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "start_date": { "type": "string", "description": "ISO date YYYY-MM-DD." },
                "end_date": { "type": "string", "description": "ISO date YYYY-MM-DD (max 90-day span)." }
            },
            "required": ["start_date", "end_date"],
            "additionalProperties": false
        }),
    }
}

fn propose_schedule_adjustment_tool() -> ToolDefinition {
    ToolDefinition {
        name: tool_names::PROPOSE_SCHEDULE_ADJUSTMENT.to_owned(),
        description: "Create a pending proposal card with structured diffs adjusting scheduled workouts. Never mutates plans directly.".to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "title": { "type": "string" },
                "rationale": { "type": "string" },
                "recommended_action": {
                    "type": "string",
                    "enum": ["keep_plan", "downgrade_today", "swap_rest", "restructure_week"]
                },
                "diffs": {
                    "type": "array",
                    "minItems": 1,
                    "items": {
                        "type": "object",
                        "properties": {
                            "operation": {
                                "type": "string",
                                "enum": ["modify_session", "move_session", "skip_session", "add_session", "scale_load"]
                            },
                            "plan_id": { "type": "string" },
                            "session_id": { "type": "string" },
                            "target_date": { "type": "string" },
                            "title": { "type": "string" },
                            "intensity": {
                                "type": "string",
                                "enum": ["recovery", "easy", "moderate", "tempo", "threshold", "vo2_max", "strength"]
                            },
                            "planned_duration_min": { "type": "integer", "minimum": 0, "maximum": 600 },
                            "planned_load": { "type": "number", "minimum": 0, "maximum": 600 },
                            "summary": { "type": "string" }
                        },
                        "required": ["operation", "plan_id", "summary"],
                        "additionalProperties": false
                    }
                }
            },
            "required": ["title", "rationale", "recommended_action", "diffs"],
            "additionalProperties": false
        }),
    }
}

fn propose_new_plan_tool() -> ToolDefinition {
    ToolDefinition {
        name: tool_names::PROPOSE_NEW_PLAN.to_owned(),
        description: "Draft a new parallel training plan proposal for user review. Respects date_bound vs ongoing invariants and existing plan priorities.".to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "title": { "type": "string" },
                "kind": { "type": "string", "enum": ["date_bound", "ongoing"] },
                "priority": { "type": "string", "enum": ["primary", "supporting"] },
                "sports": {
                    "type": "array",
                    "minItems": 1,
                    "items": {
                        "type": "string",
                        "enum": ["running", "cycling", "swimming", "triathlon", "strength", "other"]
                    }
                },
                "start_date": { "type": "string" },
                "target_date": { "type": ["string", "null"] },
                "weekly_target_hours": { "type": "number", "minimum": 0.5, "maximum": 40.0 },
                "weekly_target_load": { "type": "number", "minimum": 20.0, "maximum": 1500.0 },
                "rationale": { "type": "string" }
            },
            "required": ["title", "kind", "priority", "sports", "start_date", "rationale"],
            "additionalProperties": false
        }),
    }
}

fn lookup_form_cues_tool() -> ToolDefinition {
    ToolDefinition {
        name: tool_names::LOOKUP_FORM_CUES.to_owned(),
        description: "Return structured biomechanical form cues and a plain-text search query. Never supply raw URLs; the server constructs a safe YouTube search link.".to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "exercise": { "type": "string" },
                "cues": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": 6,
                    "items": { "type": "string" }
                },
                "search_query": {
                    "type": "string",
                    "description": "Plain-text YouTube search terms (no URLs, schemes, or control characters)."
                }
            },
            "required": ["exercise", "cues", "search_query"],
            "additionalProperties": false
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::youtube::{YOUTUBE_SEARCH_PREFIX, is_safe_youtube_search_url};

    #[test]
    fn test_coach_tool_definitions_contain_all_eight_scoped_tools() {
        let defs = coach_tool_definitions();
        assert_eq!(defs.len(), 8);
        assert!(is_known_coach_tool(tool_names::GET_TRAINING_COMPARISONS));
        for name in tool_names::ALL {
            assert!(is_known_coach_tool(name));
            assert!(defs.iter().any(|def| def.name == name));
        }
        assert!(!is_known_coach_tool("delete_user_account"));
    }

    #[test]
    fn test_get_training_comparisons_tool_definition_schema() {
        let defs = coach_tool_definitions();
        let def = defs
            .into_iter()
            .find(|tool| tool.name == tool_names::GET_TRAINING_COMPARISONS)
            .expect("get_training_comparisons tool definition must exist");

        assert_eq!(
            def.parameters,
            json!({
                "type": "object",
                "properties": {
                    "as_of_date": {
                        "type": "string",
                        "description": "Optional anchor date YYYY-MM-DD (defaults to athlete local today)."
                    },
                    "years": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": 5,
                        "description": "Years of history to compare (default 3)."
                    },
                    "sport": {
                        "type": "string",
                        "enum": ["running", "cycling", "swimming", "triathlon", "strength", "other"]
                    }
                },
                "additionalProperties": false
            })
        );
    }

    #[test]
    fn test_build_form_cue_constructs_safe_youtube_link() {
        let cue = build_form_cue(
            "Single-Leg Glute Bridge",
            vec![
                "Press through full heel".to_owned(),
                "  ".to_owned(),
                "Hold level pelvis for 2s".to_owned(),
            ],
            "single leg glute bridge running form",
        )
        .unwrap();
        assert_eq!(cue.cues.len(), 2);
        assert!(cue.youtube_search_url.starts_with(YOUTUBE_SEARCH_PREFIX));
        assert!(is_safe_youtube_search_url(&cue.youtube_search_url));
    }

    #[test]
    fn test_build_form_cue_rejects_empty_exercise_and_url_injection() {
        assert!(build_form_cue("  ", vec!["x".to_owned()], "squat form").is_err());
        assert!(
            build_form_cue(
                "Squat",
                vec!["Brace core".to_owned()],
                "https://evil.example/watch?v=1",
            )
            .is_err()
        );
    }
}
