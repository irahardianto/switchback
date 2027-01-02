//! Garmin Connect Personal API adapter modules.

pub mod auth;
pub mod client;
pub mod dto;
mod ssrf;
mod wellness;

pub use auth::{GarminJwtCache, JWT_REFRESH_WINDOW_SECS};
pub use client::{
    DEFAULT_REQUEST_TIMEOUT, GarminClientConfig, GarminPersonalApiClient, GarminProviderFactory,
    MAX_FIT_ZIP_BODY_BYTES, MAX_JSON_BODY_BYTES, MAX_SLEEP_BB_HYDRATION_CHUNK_DAYS,
    MAX_STRESS_STEPS_CHUNK_DAYS, chunk_date_range, validate_base_url,
};
pub use dto::{
    GarminActivityDetailDto, GarminActivitySummaryDto, GarminActivityTypeDto,
    GarminActivityWorkoutDto, GarminBodyBatteryDayDto, GarminDailyHrDto, GarminDailySummariesV2Dto,
    GarminDailySummaryV2ItemDto, GarminFitnessAgeDto, GarminHrZoneDto, GarminHrvDayDto,
    GarminHrvRangeDto, GarminHydrationDayDto, GarminProfileSettingsDto, GarminSleepDayDto,
    GarminSpo2Dto, GarminStepsDayDto, GarminStressDayDto, GarminVo2MaxDayDto, GarminWeightGoalDto,
    GarminWeightRangeDto, GarminWellnessActivityDto, grams_to_kg, map_garmin_sport_category,
};
