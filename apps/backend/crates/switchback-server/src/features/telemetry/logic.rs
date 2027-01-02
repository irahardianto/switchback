//! Pure validation, cursor coding, downsampling, biometrics, and benchmark logic (ZERO I/O).

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use switchback_domain::{
    Activity, ActivityId, ActivitySource, DailyWellness, PhysioZones, RecoverySensitivity,
    SportCategory, StreamChunk, validate_date_str,
};
use switchback_engine::{
    DailyLoadPoint, EngineError, FitImportContext, MAX_LAPS, READINESS_ENGINE_VERSION,
    ReadinessInput, compute_load_series, default_hr_zones, derive_cycling_benchmarks,
    derive_general_health_benchmarks, derive_running_benchmarks, derive_swimming_benchmarks,
    evaluate_readiness, is_fit_magic, is_zip_magic,
};

use crate::features::telemetry::error::TelemetryError;
use crate::features::telemetry::models::{
    ActivitiesQuery, ActivityStreamsResponse, BenchmarksResponse, BiometricsResponse,
    ComparisonsQuery, CyclingBenchmarksDto, DailyWellnessItem, GeneralHealthBenchmarksDto,
    HrZoneDto, RunningBenchmarksDto, SwimmingBenchmarksDto, WellnessAverages,
};
use crate::features::telemetry::repo::{ActivityCursor, ActivityQueryFilter, ParsedFitEnrichment};

/// Default wellness query span in calendar days (inclusive).
pub const DEFAULT_WELLNESS_SPAN_DAYS: i64 = 30;
/// Maximum allowed wellness query span in calendar days (inclusive).
pub const MAX_WELLNESS_SPAN_DAYS: i64 = 365;
/// Default activity pagination limit.
pub const DEFAULT_ACTIVITY_LIMIT: usize = 20;
/// Maximum activity pagination limit.
pub const MAX_ACTIVITY_LIMIT: usize = 100;
/// Default stream downsampling ceiling.
pub const DEFAULT_STREAM_MAX_POINTS: usize = 500;
/// Minimum allowed stream downsampling ceiling.
pub const MIN_STREAM_MAX_POINTS: usize = 50;
/// Maximum allowed stream downsampling ceiling.
pub const MAX_STREAM_MAX_POINTS: usize = 5000;
/// Default multi-year comparison horizon.
pub const DEFAULT_COMPARISON_YEARS: u32 = 5;
/// Minimum multi-year comparison horizon.
pub const MIN_COMPARISON_YEARS: u32 = 1;
/// Maximum multi-year comparison horizon.
pub const MAX_COMPARISON_YEARS: u32 = 5;
/// Warmup days fetched before the earliest comparison Jan 1 for continuous Banister `CTL`.
pub const COMPARISON_CTL_WARMUP_DAYS: i64 = 42;
/// Default maximum heart rate used when no athlete HR zones exist yet.
const FALLBACK_MAX_HR_BPM: i64 = 190;

/// Parses a `YYYY-MM-DD` date parameter, returning `400 Bad Request` on invalid format.
///
/// # Errors
/// Returns [`TelemetryError::BadRequest`] if `raw` is not a valid ISO calendar date.
pub fn parse_date_param(raw: &str, field: &str) -> Result<NaiveDate, TelemetryError> {
    validate_date_str(raw.trim()).map_err(|_| {
        TelemetryError::BadRequest(format!("Invalid {field} date; expected YYYY-MM-DD."))
    })
}

/// Resolves wellness date range defaults (`today - 29d ..= today`) and enforces `<= 365` day span.
///
/// # Errors
/// Returns [`TelemetryError::BadRequest`] on malformed dates, reversed range, or excessive span.
pub fn resolve_wellness_range(
    start_raw: Option<&str>,
    end_raw: Option<&str>,
    today: NaiveDate,
) -> Result<(NaiveDate, NaiveDate), TelemetryError> {
    let end_date = match end_raw {
        Some(raw) => parse_date_param(raw, "end_date")?,
        None => today,
    };
    let start_date = match start_raw {
        Some(raw) => parse_date_param(raw, "start_date")?,
        None => end_date - Duration::days(DEFAULT_WELLNESS_SPAN_DAYS - 1),
    };
    if start_date > end_date {
        return Err(TelemetryError::BadRequest(
            "start_date must not be after end_date.".to_owned(),
        ));
    }
    let inclusive_days = (end_date - start_date).num_days() + 1;
    if inclusive_days > MAX_WELLNESS_SPAN_DAYS {
        return Err(TelemetryError::BadRequest(format!(
            "Date range cannot exceed {MAX_WELLNESS_SPAN_DAYS} days."
        )));
    }
    Ok((start_date, end_date))
}

/// Parses and validates query parameters for `GET /api/v1/telemetry/activities`.
///
/// # Errors
/// Returns [`TelemetryError::BadRequest`] on malformed dates, sport filter, or cursor token.
pub fn resolve_activity_filter(
    query: &ActivitiesQuery,
) -> Result<ActivityQueryFilter, TelemetryError> {
    let start_date = query
        .start_date
        .as_deref()
        .map(|s| parse_date_param(s, "start_date"))
        .transpose()?;
    let end_date = query
        .end_date
        .as_deref()
        .map(|s| parse_date_param(s, "end_date"))
        .transpose()?;
    if let (Some(start), Some(end)) = (start_date, end_date)
        && start > end
    {
        return Err(TelemetryError::BadRequest(
            "start_date must not be after end_date.".to_owned(),
        ));
    }
    let sport = query
        .sport
        .as_deref()
        .map(parse_sport_category)
        .transpose()?;
    let search = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(120).collect::<String>().to_ascii_lowercase());
    let limit = usize::try_from(query.limit.unwrap_or(20))
        .unwrap_or(DEFAULT_ACTIVITY_LIMIT)
        .clamp(1, MAX_ACTIVITY_LIMIT);
    let cursor = query.cursor.as_deref().map(decode_cursor).transpose()?;
    Ok(ActivityQueryFilter {
        start_date,
        end_date,
        sport,
        search,
        limit,
        cursor,
    })
}

/// Parses a canonical sport query filter string.
///
/// # Errors
/// Returns [`TelemetryError::BadRequest`] for unrecognized sports.
pub fn parse_sport_category(raw: &str) -> Result<SportCategory, TelemetryError> {
    match raw.trim() {
        "running" => Ok(SportCategory::Running),
        "cycling" => Ok(SportCategory::Cycling),
        "swimming" => Ok(SportCategory::Swimming),
        "triathlon" => Ok(SportCategory::Triathlon),
        "strength" => Ok(SportCategory::Strength),
        "other" => Ok(SportCategory::Other),
        _ => Err(TelemetryError::BadRequest(
            "sport must be one of: running, cycling, swimming, triathlon, strength, other."
                .to_owned(),
        )),
    }
}

/// Encodes an [`ActivityCursor`] into an opaque base64url pagination token.
#[must_use]
pub fn encode_cursor(cursor: &ActivityCursor) -> String {
    let payload = serde_json::to_vec(cursor).unwrap_or_default();
    URL_SAFE_NO_PAD.encode(payload)
}

/// Decodes an opaque base64url pagination cursor token.
///
/// # Errors
/// Returns [`TelemetryError::BadRequest`] if the token is malformed or too long.
pub fn decode_cursor(raw: &str) -> Result<ActivityCursor, TelemetryError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 512 {
        return Err(TelemetryError::BadRequest(
            "Invalid pagination cursor.".to_owned(),
        ));
    }
    let bytes = URL_SAFE_NO_PAD
        .decode(trimmed.as_bytes())
        .map_err(|_| TelemetryError::BadRequest("Invalid pagination cursor.".to_owned()))?;
    let cursor: ActivityCursor = serde_json::from_slice(&bytes)
        .map_err(|_| TelemetryError::BadRequest("Invalid pagination cursor.".to_owned()))?;
    ActivityId::new(&cursor.id)
        .map_err(|_| TelemetryError::BadRequest("Invalid pagination cursor.".to_owned()))?;
    Ok(cursor)
}

/// Computes range averages across present numeric fields in a slice of wellness items.
#[must_use]
pub fn compute_wellness_averages(items: &[DailyWellnessItem]) -> WellnessAverages {
    let sleep_vals: Vec<f64> = items
        .iter()
        .filter_map(|i| i.sleep_duration_min)
        .map(i64_to_f64)
        .collect();
    let hrv_vals: Vec<f64> = items.iter().filter_map(|i| i.hrv_overnight_ms).collect();
    let rhr_vals: Vec<f64> = items
        .iter()
        .filter_map(|i| i.resting_hr_bpm)
        .map(i64_to_f64)
        .collect();
    let stress_vals: Vec<f64> = items
        .iter()
        .filter_map(|i| i.stress_avg)
        .map(i64_to_f64)
        .collect();
    WellnessAverages {
        sleep_duration_min: mean_opt(&sleep_vals),
        hrv_overnight_ms: mean_opt(&hrv_vals),
        resting_hr_bpm: mean_opt(&rhr_vals),
        stress_avg: mean_opt(&stress_vals),
    }
}

/// Assembles a deterministic biometrics response combining `physio_zones/current` with rolling
/// wellness baselines computed by `switchback-engine`.
#[must_use]
pub fn assemble_biometrics_response(
    today: NaiveDate,
    zones: Option<&PhysioZones>,
    wellness: &[DailyWellness],
    activities: &[Activity],
    power_streams: &[(&[Option<i64>], i64)],
) -> BiometricsResponse {
    let eval = evaluate_readiness(&ReadinessInput {
        as_of_date: today,
        wellness_history: wellness,
        load_metrics: None,
        target_sleep_sec: switchback_engine::DEFAULT_TARGET_SLEEP_SEC,
        sensitivity: RecoverySensitivity::Balanced,
        strength_load_7d: None,
    });
    let latest_wellness = wellness.iter().max_by_key(|w| w.date);
    let weight_kg = zones
        .and_then(|z| z.weight_kg)
        .or_else(|| latest_wellness.and_then(|w| w.weight_kg));
    let cycling = derive_cycling_benchmarks(power_streams, weight_kg);
    let swimming = derive_swimming_benchmarks(
        zones.and_then(|z| z.critical_swim_speed_sec_per_100m),
        activities,
    );
    let hr_zones_src = zones.filter(|z| !z.hr_zones.is_empty()).map_or_else(
        || default_hr_zones(FALLBACK_MAX_HR_BPM),
        |z| z.hr_zones.clone(),
    );
    // ALLOW: fitness age in years is a small positive integer (< 130).
    #[allow(clippy::cast_possible_truncation)]
    let fitness_age = zones
        .and_then(|z| z.fitness_age)
        .map(|v| v.round() as i64)
        .or_else(|| latest_wellness.and_then(|w| w.fitness_age));
    let ftp_w = zones
        .and_then(|z| z.estimated_ftp_watts)
        .or(cycling.estimated_ftp_watts);
    let ftp_w_per_kg = zones
        .and_then(|z| z.estimated_ftp_w_per_kg)
        .or(cycling.w_per_kg)
        .or_else(|| match (ftp_w, weight_kg) {
            (Some(w), Some(kg)) if kg > 0.0 => Some(i64_to_f64(w) / kg),
            _ => None,
        });

    BiometricsResponse {
        as_of_date: zones.map_or_else(
            || latest_wellness.map_or(today, |w| w.date),
            |z| z.as_of_date,
        ),
        weight_kg,
        vo2_max_running: zones
            .and_then(|z| z.vo2_max_running)
            .or_else(|| latest_wellness.and_then(|w| w.vo2_max.and_then(|v| v.running))),
        vo2_max_cycling: zones
            .and_then(|z| z.vo2_max_cycling)
            .or_else(|| latest_wellness.and_then(|w| w.vo2_max.and_then(|v| v.cycling))),
        fitness_age,
        resting_hr_bpm: zones
            .and_then(|z| z.resting_hr_bpm)
            .or_else(|| latest_wellness.and_then(|w| w.rhr_bpm)),
        resting_hr_baseline_30d: eval.rhr_baseline_30d_bpm,
        hrv_baseline_7d_ms: eval.hrv_baseline_7d_ms,
        hrv_baseline_30d_ms: eval.hrv_baseline_30d_ms,
        estimated_ftp_watts: ftp_w,
        estimated_ftp_w_per_kg: ftp_w_per_kg,
        critical_swim_speed_sec_per_100m: swimming.critical_swim_speed_sec_per_100m,
        hr_zones: hr_zones_src.iter().map(HrZoneDto::from).collect(),
    }
}

/// Concatenates ordered stream chunks and uniformly downsamples every columnar channel together
/// to at most `max_points` (clamped into `50..=5000`).
#[must_use]
pub fn merge_streams_and_downsample(
    activity_id: &str,
    chunks: &[StreamChunk],
    requested_max_points: usize,
) -> ActivityStreamsResponse {
    let max_points = requested_max_points.clamp(MIN_STREAM_MAX_POINTS, MAX_STREAM_MAX_POINTS);
    let mut ordered: Vec<&StreamChunk> = chunks.iter().collect();
    ordered.sort_by_key(|c| c.chunk_index);

    let mut ts = Vec::new();
    let mut hr = Vec::new();
    let mut pwr = Vec::new();
    let mut cad = Vec::new();
    let mut spd = Vec::new();
    let mut alt = Vec::new();
    let mut lat = Vec::new();
    let mut lon = Vec::new();
    let mut temp = Vec::new();

    for chunk in ordered {
        let len = chunk.series.t_s.len();
        ts.extend_from_slice(&chunk.series.t_s);
        append_padded(&mut hr, &chunk.series.hr_bpm, len);
        append_padded(&mut pwr, &chunk.series.power_w, len);
        append_padded(&mut cad, &chunk.series.cadence, len);
        append_padded(&mut spd, &chunk.series.speed_mps, len);
        append_padded(&mut alt, &chunk.series.altitude_m, len);
        append_padded(&mut lat, &chunk.series.lat_deg, len);
        append_padded(&mut lon, &chunk.series.lng_deg, len);
        append_padded(&mut temp, &chunk.series.temp_c, len);
    }

    let original_sample_count = ts.len();
    let indices = downsample_indices(original_sample_count, max_points);
    let sample_count = indices.len();

    ActivityStreamsResponse {
        activity_id: activity_id.to_owned(),
        sample_count,
        original_sample_count,
        timestamps_sec: pick_indices(&ts, &indices),
        heart_rate_bpm: pick_indices(&hr, &indices),
        power_watts: pick_indices(&pwr, &indices),
        cadence: pick_indices(&cad, &indices),
        speed_mps: pick_indices(&spd, &indices),
        altitude_m: pick_indices(&alt, &indices),
        lat: pick_indices(&lat, &indices),
        lon: pick_indices(&lon, &indices),
        temperature_c: pick_indices(&temp, &indices),
    }
}

/// Borrowed inputs for [`compute_benchmarks_response`].
pub struct BenchmarksInput<'a> {
    /// Local calendar date for rolling benchmark windows.
    pub today: NaiveDate,
    /// UTC timestamp stamped on the response.
    pub computed_at: DateTime<Utc>,
    /// Optional physiological zones snapshot.
    pub zones: Option<&'a PhysioZones>,
    /// Daily wellness history.
    pub wellness: &'a [DailyWellness],
    /// Recent activity summaries.
    pub activities: &'a [Activity],
    /// Sampled cycling power streams `(power_w, interval_sec)`.
    pub power_streams: &'a [(&'a [Option<i64>], i64)],
}

/// Computes deterministic multi-sport benchmarks using `switchback-engine` only.
#[must_use]
pub fn compute_benchmarks_response(input: &BenchmarksInput<'_>) -> BenchmarksResponse {
    let BenchmarksInput {
        today,
        computed_at,
        zones,
        wellness,
        activities,
        power_streams,
    } = *input;
    let mut daily_load = Vec::new();
    for act in activities {
        if let Some(tss) = act.training_load {
            daily_load.push(DailyLoadPoint {
                date: act.local_date,
                tss,
            });
        }
    }
    let load_series = compute_load_series(&daily_load);
    let ctl_delta_28d = load_series.last().and_then(|m| m.ctl_delta_28d);

    let running =
        derive_running_benchmarks(activities, ctl_delta_28d).map(RunningBenchmarksDto::from);
    let weight_kg = zones.and_then(|z| z.weight_kg).or_else(|| {
        wellness
            .iter()
            .max_by_key(|w| w.date)
            .and_then(|w| w.weight_kg)
    });
    let mut cycling = derive_cycling_benchmarks(power_streams, weight_kg);
    if cycling.estimated_ftp_watts.is_none()
        && let Some(ftp) = zones.and_then(|z| z.estimated_ftp_watts)
    {
        cycling.estimated_ftp_watts = Some(ftp);
        cycling.w_per_kg = weight_kg.filter(|w| *w > 0.0).map(|w| i64_to_f64(ftp) / w);
    }
    let swimming = derive_swimming_benchmarks(
        zones.and_then(|z| z.critical_swim_speed_sec_per_100m),
        activities,
    );
    let vo2_points: Vec<(NaiveDate, f64)> = wellness
        .iter()
        .filter_map(|w| {
            w.vo2_max
                .and_then(|v| v.running.or(v.cycling))
                .map(|val| (w.date, val))
        })
        .collect();
    let hrv_values: Vec<f64> = wellness
        .iter()
        .filter_map(|w| w.hrv.as_ref().and_then(|h| h.last_night_avg_ms))
        .collect();
    let health = derive_general_health_benchmarks(&vo2_points, &hrv_values, activities, today);

    let _ = READINESS_ENGINE_VERSION;
    BenchmarksResponse {
        computed_at,
        running,
        cycling: CyclingBenchmarksDto::from(cycling),
        swimming: SwimmingBenchmarksDto::from(swimming),
        general_health: GeneralHealthBenchmarksDto::from(health),
    }
}

/// Validates uploaded payload magic bytes (`PK\x03\x04` ZIP or `.FIT` at bytes `[8..12]`).
///
/// # Errors
/// Returns [`TelemetryError::UnsupportedMediaType`] if bytes do not match ZIP or FIT signatures.
pub fn validate_fit_upload_magic(bytes: &[u8]) -> Result<(), TelemetryError> {
    if bytes.is_empty() || (!is_zip_magic(bytes) && !is_fit_magic(bytes)) {
        return Err(TelemetryError::UnsupportedMediaType(
            "Uploaded file must be a binary .fit or .zip archive containing a .fit file."
                .to_owned(),
        ));
    }
    Ok(())
}

/// Sanitizes an optional user-supplied activity display name from multipart upload fields.
#[must_use]
pub fn sanitize_fit_upload_name(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() || trimmed.bytes().any(|b| b.is_ascii_control()) {
        return None;
    }
    Some(trimmed.chars().take(200).collect())
}

/// Maps `switchback_engine::EngineError` into the appropriate RFC 7807 [`TelemetryError`].
#[must_use]
pub fn map_engine_error(err: &EngineError) -> TelemetryError {
    match err {
        EngineError::CompressedSizeExceeded { .. } => TelemetryError::PayloadTooLarge(
            "Uploaded archive exceeds maximum allowed size.".to_owned(),
        ),
        other => TelemetryError::BadRequest(format!("Invalid FIT/ZIP archive: {other}")),
    }
}

/// Validated query parameters and CTL warmup fetch bound for multi-year comparisons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedComparisonsQuery {
    /// Anchor local calendar date.
    pub as_of_date: NaiveDate,
    /// Output horizon in years (`1..=5`).
    pub years: u32,
    /// Optional canonical sport filter.
    pub sport: Option<SportCategory>,
    /// Earliest date fetched (`Jan 1` of `as_of.year() - (years.max(2) - 1)` minus 42-day warmup).
    pub fetch_start: NaiveDate,
}

/// Validates query parameters for `GET /api/v1/telemetry/comparisons`.
///
/// # Errors
/// Returns [`TelemetryError::BadRequest`] on invalid `as_of_date`, out-of-range `years`, or
/// unrecognized `sport`.
pub fn resolve_comparisons_query(
    query: &ComparisonsQuery,
    today: NaiveDate,
) -> Result<ResolvedComparisonsQuery, TelemetryError> {
    let as_of_date = match query.as_of_date.as_deref() {
        Some(raw) => parse_date_param(raw, "as_of_date")?,
        None => today,
    };
    let years = query.years.unwrap_or(DEFAULT_COMPARISON_YEARS);
    if !(MIN_COMPARISON_YEARS..=MAX_COMPARISON_YEARS).contains(&years) {
        return Err(TelemetryError::BadRequest(format!(
            "years must be between {MIN_COMPARISON_YEARS} and {MAX_COMPARISON_YEARS}."
        )));
    }
    let sport = query
        .sport
        .as_deref()
        .map(parse_sport_category)
        .transpose()?;
    let span_years = years.max(2);
    let offset = i32::try_from(span_years.saturating_sub(1)).unwrap_or(1);
    let start_year = as_of_date.year().saturating_sub(offset);
    let jan_one = NaiveDate::from_ymd_opt(start_year, 1, 1)
        .ok_or_else(|| TelemetryError::BadRequest("Invalid comparison year range.".to_owned()))?;
    let fetch_start = jan_one - Duration::days(COMPARISON_CTL_WARMUP_DAYS);
    Ok(ResolvedComparisonsQuery {
        as_of_date,
        years,
        sport,
        fetch_start,
    })
}

/// Metadata seed used to build [`FitImportContext`] for upload or lazy re-parse.
pub struct FitContextSeed<'a> {
    /// Canonical activity ID.
    pub activity_id: ActivityId,
    /// Source ecosystem.
    pub source: ActivitySource,
    /// Upstream provider activity ID.
    pub provider_activity_id: String,
    /// Optional display name override.
    pub name_override: Option<String>,
    /// Optional local calendar date override.
    pub local_date_override: Option<NaiveDate>,
    /// Import timestamp (UTC).
    pub imported_at: DateTime<Utc>,
    /// Optional athlete physiological zones snapshot.
    pub zones: Option<&'a PhysioZones>,
}

/// Builds a [`FitImportContext`] populating athlete HR/power thresholds when available.
#[must_use]
pub fn build_fit_import_context(seed: FitContextSeed<'_>) -> FitImportContext {
    let zones = seed.zones;
    FitImportContext {
        activity_id: seed.activity_id,
        source: seed.source,
        provider_activity_id: seed.provider_activity_id,
        name_override: seed.name_override,
        imported_at: seed.imported_at,
        local_date_override: seed.local_date_override,
        user_hr_zones: zones.map_or_else(Vec::new, |z| z.hr_zones.clone()),
        // ALLOW: FTP is well under 2^52.
        #[allow(clippy::cast_precision_loss)]
        ftp_watts: zones.and_then(|z| z.estimated_ftp_watts.map(|w| w as f64)),
        // ALLOW: resting HR is a small positive integer.
        #[allow(clippy::cast_precision_loss)]
        resting_hr_bpm: zones.and_then(|z| z.resting_hr_bpm.map(|r| r as f64)),
        // ALLOW: max HR is a small positive integer.
        #[allow(clippy::cast_precision_loss)]
        max_hr_bpm: zones.and_then(|z| z.hr_zones.last().map(|hz| hz.max_bpm as f64)),
        threshold_pace_sec_per_km: None,
    }
}

/// Applies persisted lazy FIT enrichment fields onto an in-memory [`Activity`] snapshot.
pub fn merge_enrichment_into_activity(
    activity: &mut Activity,
    enrichment: &ParsedFitEnrichment<'_>,
) {
    activity.fit_parsed = true;
    activity.stream_chunk_count = i64::try_from(enrichment.chunks.len()).unwrap_or(0);
    activity.stream_sample_count = enrichment.chunks.iter().map(|c| c.sample_count).sum();
    activity.laps = enrichment.laps.iter().take(MAX_LAPS).copied().collect();
    activity.hr_zones_sec = enrichment.hr_zones_sec.to_vec();
    if let Some(pz) = enrichment.power_zones_sec {
        activity.power_zones_sec = Some(pz.to_vec());
    }
    if let Some(np) = enrichment.normalized_power_w {
        activity.normalized_power_w = Some(np);
    }
    if let Some(mp) = enrichment.max_power_w {
        activity.max_power_w = Some(mp);
    }
    activity.updated_at = enrichment.updated_at;
}

fn append_padded<T: Copy>(dest: &mut Vec<Option<T>>, src: &[Option<T>], target_len: usize) {
    let take = src.len().min(target_len);
    dest.extend_from_slice(&src[..take]);
    if take < target_len {
        dest.resize(dest.len() + (target_len - take), None);
    }
}

fn downsample_indices(total: usize, max_points: usize) -> Vec<usize> {
    if total <= max_points || max_points < 2 {
        return (0..total).collect();
    }
    let last = total - 1;
    let denom = max_points - 1;
    let mut out = Vec::with_capacity(max_points);
    for i in 0..max_points {
        let idx = (i.saturating_mul(last)) / denom;
        out.push(idx.min(last));
    }
    out
}

fn pick_indices<T: Copy>(src: &[T], indices: &[usize]) -> Vec<T> {
    indices.iter().map(|&idx| src[idx]).collect()
}

fn mean_opt(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let sum: f64 = values.iter().copied().sum();
    // ALLOW: wellness slice length is <= 365 days.
    #[allow(clippy::cast_precision_loss)]
    let denom = values.len() as f64;
    let avg = sum / denom;
    avg.is_finite().then_some(avg)
}

#[allow(clippy::cast_precision_loss)] // ALLOW: telemetry metrics are small integers exact in f64.
const fn i64_to_f64(value: i64) -> f64 {
    value as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use switchback_domain::{ActivityId, StreamSeries};

    #[test]
    fn test_resolve_wellness_range_defaults_and_rejects_bad_spans() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let (s, e) = resolve_wellness_range(None, None, today).unwrap();
        assert_eq!(e, today);
        assert_eq!(s, NaiveDate::from_ymd_opt(2026, 12, 2).unwrap());

        assert!(matches!(
            resolve_wellness_range(Some("2026-13-01"), None, today),
            Err(TelemetryError::BadRequest(_))
        ));
        assert!(matches!(
            resolve_wellness_range(Some("2026-12-31"), Some("2026-12-01"), today),
            Err(TelemetryError::BadRequest(_))
        ));
        assert!(matches!(
            resolve_wellness_range(Some("2025-01-01"), Some("2026-12-31"), today),
            Err(TelemetryError::BadRequest(_))
        ));
    }

    #[test]
    fn test_cursor_roundtrip_and_invalid_cursor_rejected() {
        let cursor = ActivityCursor {
            local_date: NaiveDate::from_ymd_opt(2026, 12, 29).unwrap(),
            id: "garmin_personal_api__123".to_owned(),
        };
        let encoded = encode_cursor(&cursor);
        assert_eq!(decode_cursor(&encoded).unwrap(), cursor);
        assert!(decode_cursor("not-valid-base64!!!").is_err());
    }

    #[test]
    fn test_merge_streams_and_downsample_preserves_equal_column_lengths() {
        let aid = ActivityId::new("act-1").unwrap();
        let mk_chunk = |idx: i64, start: i64, count: usize| StreamChunk {
            id: format!("chunk_{idx:04}"),
            activity_id: aid.clone(),
            chunk_index: idx,
            start_offset_sec: start,
            end_offset_sec: start + i64::try_from(count).unwrap(),
            sample_count: i64::try_from(count).unwrap(),
            resolution: "1hz".to_owned(),
            series: StreamSeries {
                t_s: (0..count)
                    .map(|i| start + i64::try_from(i).unwrap())
                    .collect(),
                hr_bpm: (0..count)
                    .map(|i| Some(120 + i64::try_from(i % 40).unwrap()))
                    .collect(),
                power_w: (0..count)
                    .map(|i| Some(200 + i64::try_from(i % 80).unwrap()))
                    .collect(),
                cadence: vec![Some(170.0); count],
                speed_mps: vec![Some(3.0); count],
                altitude_m: vec![Some(1600.0); count],
                lat_deg: vec![None; count],
                lng_deg: vec![None; count],
                temp_c: vec![Some(12.0); count],
            },
        };
        let chunks = vec![mk_chunk(1, 600, 400), mk_chunk(0, 0, 600)];
        let res = merge_streams_and_downsample("act-1", &chunks, 10);
        // Clamped to minimum 50 points.
        assert_eq!(res.original_sample_count, 1000);
        assert_eq!(res.sample_count, 50);
        assert_eq!(res.timestamps_sec.len(), 50);
        assert_eq!(res.heart_rate_bpm.len(), 50);
        assert_eq!(res.power_watts.len(), 50);
        assert_eq!(res.cadence.len(), 50);
        assert_eq!(res.speed_mps.len(), 50);
        assert_eq!(res.altitude_m.len(), 50);
        assert_eq!(res.lat.len(), 50);
        assert_eq!(res.lon.len(), 50);
        assert_eq!(res.temperature_c.len(), 50);
        assert_eq!(res.timestamps_sec[0], 0);
        assert_eq!(res.timestamps_sec[49], 999);
    }

    #[test]
    fn test_validate_fit_upload_magic_accepts_zip_and_fit_only() {
        assert!(validate_fit_upload_magic(b"PK\x03\x04rest").is_ok());
        assert!(validate_fit_upload_magic(b"\x0e\x10\x00\x00\x00\x00\x00\x00.FIT\x00\x00").is_ok());
        assert!(matches!(
            validate_fit_upload_magic(b"%PDF-1.7"),
            Err(TelemetryError::UnsupportedMediaType(_))
        ));
        assert!(matches!(
            validate_fit_upload_magic(b""),
            Err(TelemetryError::UnsupportedMediaType(_))
        ));
    }

    #[test]
    fn test_benchmarks_response_computes_deterministically() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
        let res = compute_benchmarks_response(&BenchmarksInput {
            today,
            computed_at: now,
            zones: None,
            wellness: &[],
            activities: &[],
            power_streams: &[],
        });
        assert_eq!(res.computed_at, now);
        assert!(res.running.is_none());
        assert_eq!(res.general_health.zone2_weekly_minutes, 0);
    }

    #[test]
    fn test_decode_cursor_rejects_invalid_doc_id_segment() {
        let bad = ActivityCursor {
            local_date: NaiveDate::from_ymd_opt(2026, 12, 29).unwrap(),
            id: "../secret".to_owned(),
        };
        let encoded = encode_cursor(&bad);
        assert!(matches!(
            decode_cursor(&encoded),
            Err(TelemetryError::BadRequest(_))
        ));
    }

    #[test]
    fn test_resolve_comparisons_query_defaults_warmup_and_validation() {
        let today = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let default_res = resolve_comparisons_query(&ComparisonsQuery::default(), today).unwrap();
        assert_eq!(default_res.as_of_date, today);
        assert_eq!(default_res.years, 5);
        assert_eq!(default_res.sport, None);
        // 5 years: 2023-01-01 minus 42 days = 2022-11-20.
        assert_eq!(
            default_res.fetch_start,
            NaiveDate::from_ymd_opt(2022, 11, 20).unwrap()
        );

        let one_yr = resolve_comparisons_query(
            &ComparisonsQuery {
                as_of_date: Some("2026-06-15".to_owned()),
                years: Some(1),
                sport: Some("running".to_owned()),
            },
            today,
        )
        .unwrap();
        assert_eq!(one_yr.years, 1);
        assert_eq!(one_yr.sport, Some(SportCategory::Running));
        // Even years=1 fetches span_years=2 (2025-01-01 minus 42d = 2024-11-20) for YoY delta.
        assert_eq!(
            one_yr.fetch_start,
            NaiveDate::from_ymd_opt(2024, 11, 20).unwrap()
        );
    }

    #[test]
    fn test_resolve_comparisons_query_rejects_invalid_inputs() {
        let today = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let invalid = [
            ComparisonsQuery {
                years: Some(0),
                ..ComparisonsQuery::default()
            },
            ComparisonsQuery {
                years: Some(6),
                ..ComparisonsQuery::default()
            },
            ComparisonsQuery {
                sport: Some("cricket".to_owned()),
                ..ComparisonsQuery::default()
            },
            ComparisonsQuery {
                as_of_date: Some("not-a-date".to_owned()),
                ..ComparisonsQuery::default()
            },
        ];
        for query in invalid {
            assert!(matches!(
                resolve_comparisons_query(&query, today),
                Err(TelemetryError::BadRequest(_))
            ));
        }
    }

    fn sample_unparsed_activity(aid: ActivityId, d: NaiveDate, now: DateTime<Utc>) -> Activity {
        use switchback_domain::{AdherenceStatus, TssSource};
        Activity {
            id: aid,
            source: ActivitySource::Mock,
            provider_activity_id: "abc".to_owned(),
            dedup_fingerprint: "fp".to_owned(),
            name: "Kept Name".to_owned(),
            sport_category: SportCategory::Cycling,
            provider_activity_type: "cycling".to_owned(),
            start_time: now,
            end_time: None,
            local_date: d,
            duration_sec: 1800,
            moving_time_sec: None,
            distance_m: Some(12_000.0),
            elevation_gain_m: None,
            avg_hr_bpm: Some(140),
            max_hr_bpm: None,
            avg_power_w: Some(220),
            normalized_power_w: None,
            max_power_w: None,
            avg_pace_sec_per_km: None,
            avg_swim_pace_sec_per_100m: None,
            avg_cadence: None,
            calories: None,
            training_load: Some(40.0),
            intensity_factor: None,
            tss_source: TssSource::Hr,
            strength_volume_kg: None,
            strength_sets: None,
            hr_zones_sec: Vec::new(),
            power_zones_sec: None,
            laps: Vec::new(),
            matched_plan_id: None,
            matched_workout_id: None,
            adherence_status: AdherenceStatus::Unlinked,
            adherence_score: None,
            fit_parsed: false,
            stream_chunk_count: 0,
            stream_sample_count: 0,
            user_notes: None,
            perceived_exertion: None,
            created_at: now,
            updated_at: now,
        }
    }

    #[test]
    fn test_build_fit_import_context_maps_zones() {
        use switchback_domain::HrZone;
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 9, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let zones = PhysioZones {
            as_of_date: d,
            weight_kg: Some(70.0),
            vo2_max_running: Some(54.0),
            vo2_max_cycling: None,
            fitness_age: Some(29.0),
            resting_hr_bpm: Some(48),
            resting_hr_baseline_30d: None,
            hrv_baseline_7d_ms: None,
            hrv_baseline_30d_ms: None,
            estimated_ftp_watts: Some(285),
            estimated_ftp_w_per_kg: None,
            critical_swim_speed_sec_per_100m: None,
            hr_zones: vec![HrZone {
                zone: 5,
                label: "VO2".to_owned(),
                min_bpm: 170,
                max_bpm: 192,
            }],
            power_zones: Vec::new(),
            updated_at: now,
        };
        let aid = ActivityId::new("mock__abc").unwrap();
        let ctx = build_fit_import_context(FitContextSeed {
            activity_id: aid,
            source: ActivitySource::Mock,
            provider_activity_id: "abc".to_owned(),
            name_override: Some("Kept Name".to_owned()),
            local_date_override: Some(d),
            imported_at: now,
            zones: Some(&zones),
        });
        assert_eq!(ctx.ftp_watts, Some(285.0));
        assert_eq!(ctx.resting_hr_bpm, Some(48.0));
        assert_eq!(ctx.max_hr_bpm, Some(192.0));
        assert_eq!(ctx.local_date_override, Some(d));
    }

    #[test]
    fn test_merge_enrichment_into_activity_updates_metrics() {
        use switchback_domain::LapSummary;
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 9, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let aid = ActivityId::new("mock__abc").unwrap();
        let mut act = sample_unparsed_activity(aid.clone(), d, now);
        let laps = vec![LapSummary {
            lap_number: 1,
            start_offset_sec: 0,
            duration_sec: 1800,
            distance_m: Some(12_000.0),
            avg_hr_bpm: Some(140),
            avg_power_w: Some(220),
            avg_pace_sec_per_km: None,
            avg_cadence: None,
        }];
        let pz = vec![100, 200];
        merge_enrichment_into_activity(
            &mut act,
            &ParsedFitEnrichment {
                activity_id: &aid,
                chunks: &[],
                laps: &laps,
                hr_zones_sec: &[10, 20],
                power_zones_sec: Some(&pz),
                normalized_power_w: Some(240),
                max_power_w: Some(390),
                updated_at: now,
            },
        );
        assert!(act.fit_parsed);
        assert_eq!(act.laps, laps);
        assert_eq!(act.hr_zones_sec, vec![10, 20]);
        assert_eq!(act.power_zones_sec.as_deref(), Some(&pz[..]));
        assert_eq!(act.normalized_power_w, Some(240));
        assert_eq!(act.max_power_w, Some(390));
    }
}
