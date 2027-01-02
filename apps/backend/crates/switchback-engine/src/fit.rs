//! Safe deflate-only ZIP extraction and native binary FIT parsing into canonical domain types.
//!
//! Security invariants:
//! - Rejects ZIP archives larger than [`MAX_COMPRESSED_BYTES`] (`10 MiB`).
//! - Caps total uncompressed bytes read at [`MAX_UNCOMPRESSED_BYTES`] (`25 MiB`) using bounded
//!   `Read::take` reads (never trusting header metadata alone).
//! - Rejects archives with more than [`MAX_ZIP_ENTRIES`] entries or excessive compression ratios.
//! - Rejects symlinks, non-deflate/non-stored compression methods, and any path traversal syntax.
//! - Chunks columnar telemetry streams to `<= 600` samples and `<= 256 KiB` (well below Firestore's
//!   `1 MiB` document limit).

use std::io::{Cursor, Read};

use chrono::{DateTime, NaiveDate, Utc};
use fitparser::profile::MesgNum;
use fitparser::{FitDataRecord, Value};
use switchback_domain::{
    Activity, ActivityId, ActivitySource, AdherenceStatus, HrZone, LapSummary, SportCategory,
    StreamChunk, StreamSeries,
};
use zip::{CompressionMethod, ZipArchive};

use crate::error::EngineError;
use crate::load::{SessionLoadInput, compute_normalized_power, estimate_session_tss};
use crate::zones::{compute_hr_zone_distribution, compute_power_zone_distribution};

/// Maximum permitted compressed upload size (`10 MiB`).
pub const MAX_COMPRESSED_BYTES: usize = 10 * 1024 * 1024;

/// Maximum permitted uncompressed `.fit` size (`25 MiB`).
pub const MAX_UNCOMPRESSED_BYTES: u64 = 25 * 1024 * 1024;

/// Maximum number of entries allowed in a single uploaded ZIP archive.
pub const MAX_ZIP_ENTRIES: usize = 64;

/// Maximum allowed uncompressed-to-compressed ratio when archive exceeds 64 KiB extracted.
pub const MAX_COMPRESSION_RATIO: u64 = 100;

/// Maximum telemetry samples stored in a single Firestore stream chunk.
pub const MAX_STREAM_CHUNK_SAMPLES: usize = 600;

/// Hard safety budget for estimated serialized JSON size of a stream chunk (`256 KiB`).
pub const MAX_STREAM_CHUNK_BYTES: usize = 256 * 1024;

/// Maximum lap summaries stored on an [`Activity`] document.
pub const MAX_LAPS: usize = 200;

/// Maximum telemetry `record` messages accepted from a single FIT file.
pub const MAX_FIT_RECORDS: usize = 100_000;

/// Conversion factor from FIT semicircles to WGS84 degrees (`180 / 2^31`).
const SEMICIRCLES_TO_DEGREES: f64 = 180.0 / 2_147_483_648.0;

/// Caller-supplied metadata required to construct a canonical [`Activity`] from FIT bytes.
#[derive(Debug, Clone)]
pub struct FitImportContext {
    /// Canonical Switchback activity identifier.
    pub activity_id: ActivityId,
    /// Ingestion source ecosystem.
    pub source: ActivitySource,
    /// Upstream provider activity ID string.
    pub provider_activity_id: String,
    /// Optional display name override.
    pub name_override: Option<String>,
    /// Deterministic import timestamp (UTC).
    pub imported_at: DateTime<Utc>,
    /// Optional explicit local date override (otherwise derived from activity UTC start time).
    pub local_date_override: Option<NaiveDate>,
    /// Athlete HR zones used to compute `hr_zones_sec`.
    pub user_hr_zones: Vec<HrZone>,
    /// Optional athlete FTP (watts) for power TSS and power zone distribution.
    pub ftp_watts: Option<f64>,
    /// Optional resting HR (bpm) for HR-based TRIMP fallback.
    pub resting_hr_bpm: Option<f64>,
    /// Optional max HR (bpm) for HR-based TRIMP fallback.
    pub max_hr_bpm: Option<f64>,
    /// Optional threshold pace (sec/km) for pace-based TSS fallback.
    pub threshold_pace_sec_per_km: Option<f64>,
}

/// Output produced by parsing a binary `.fit` file or `.zip` archive.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedFitActivity {
    /// Canonical activity summary with laps, zones, load, and chunk counters populated.
    pub activity: Activity,
    /// Chunked columnar telemetry stream documents (`<= 600` samples and `<= 256 KiB` each).
    pub chunks: Vec<StreamChunk>,
    /// Optional exact VO2 max reading extracted directly from FIT records, when present.
    pub vo2_max_estimate: Option<f64>,
}

/// Auto-detects whether `payload` is a ZIP archive or raw `.fit` binary and parses it.
///
/// # Errors
/// Returns [`EngineError`] if the payload is empty, violates ZIP safety rules, exceeds size
/// limits, or cannot be decoded as a valid FIT activity.
pub fn parse_fit_or_zip(
    payload: &[u8],
    ctx: &FitImportContext,
) -> Result<ParsedFitActivity, EngineError> {
    if payload.is_empty() {
        return Err(EngineError::EmptyPayload);
    }
    if is_zip_magic(payload) {
        let fit_bytes = extract_single_fit_from_zip(payload)?;
        return parse_fit_bytes(&fit_bytes, ctx);
    }
    if is_fit_magic(payload) {
        return parse_fit_bytes(payload, ctx);
    }
    Err(EngineError::InvalidArchive(
        "expected ZIP (PK\\x03\\x04) or FIT (.FIT header) magic bytes".to_owned(),
    ))
}

/// Computes the standard ANT FIT SDK CRC-16 checksum over `bytes`.
#[must_use]
pub fn fit_crc16(bytes: &[u8]) -> u16 {
    const TABLE: [u16; 16] = [
        0x0000, 0xCC01, 0xD801, 0x1400, 0xF001, 0x3C00, 0x2800, 0xE401, 0xA001, 0x6C00, 0x7800,
        0xB401, 0x5000, 0x9C01, 0x8801, 0x4400,
    ];
    let mut crc: u16 = 0;
    for &byte in bytes {
        let tmp = TABLE[usize::from(crc & 0x0F)];
        crc = (crc >> 4) & 0x0FFF;
        crc ^= tmp ^ TABLE[usize::from(byte & 0x0F)];
        let tmp = TABLE[usize::from(crc & 0x0F)];
        crc = (crc >> 4) & 0x0FFF;
        crc ^= tmp ^ TABLE[usize::from((byte >> 4) & 0x0F)];
    }
    crc
}

/// Safely extracts the single `.fit` file from a deflate-only ZIP archive in memory.
///
/// # Errors
/// Returns [`EngineError`] on zip-bomb limits, path traversal, symlinks, unsupported compression,
/// missing `.fit` entry, or multiple `.fit` entries.
pub fn extract_single_fit_from_zip(zip_bytes: &[u8]) -> Result<Vec<u8>, EngineError> {
    validate_zip_envelope(zip_bytes)?;
    let mut archive = ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|err| EngineError::InvalidArchive(err.to_string()))?;
    let fit_index = select_single_fit_index(&mut archive)?;
    read_validated_fit_entry(&mut archive, fit_index, zip_bytes.len())
}

fn validate_zip_envelope(zip_bytes: &[u8]) -> Result<(), EngineError> {
    if zip_bytes.is_empty() {
        return Err(EngineError::EmptyPayload);
    }
    if zip_bytes.len() > MAX_COMPRESSED_BYTES {
        return Err(EngineError::CompressedSizeExceeded {
            max_bytes: MAX_COMPRESSED_BYTES,
        });
    }
    if !is_zip_magic(zip_bytes) {
        return Err(EngineError::InvalidArchive(
            "missing ZIP local file header magic".to_owned(),
        ));
    }
    Ok(())
}

fn select_single_fit_index(archive: &mut ZipArchive<Cursor<&[u8]>>) -> Result<usize, EngineError> {
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(EngineError::TooManyZipEntries {
            max_entries: MAX_ZIP_ENTRIES,
        });
    }
    let fit_indices = scan_and_validate_zip_entries(archive)?;
    if fit_indices.is_empty() {
        return Err(EngineError::MissingFitEntry);
    }
    if fit_indices.len() > 1 {
        return Err(EngineError::MultipleFitEntries {
            count: fit_indices.len(),
        });
    }
    Ok(fit_indices[0])
}

fn read_validated_fit_entry(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    fit_index: usize,
    compressed_len_bytes: usize,
) -> Result<Vec<u8>, EngineError> {
    let mut entry = archive
        .by_index(fit_index)
        .map_err(|err| EngineError::InvalidArchive(err.to_string()))?;
    if entry.size() > MAX_UNCOMPRESSED_BYTES {
        return Err(EngineError::ZipBombExceeded {
            max_bytes: MAX_UNCOMPRESSED_BYTES,
        });
    }
    let mut fit_bytes = Vec::new();
    let max_read = MAX_UNCOMPRESSED_BYTES.saturating_add(1);
    entry
        .by_ref()
        .take(max_read)
        .read_to_end(&mut fit_bytes)
        .map_err(|err| EngineError::InvalidArchive(err.to_string()))?;

    let actual_size = fit_bytes.len() as u64;
    if actual_size > MAX_UNCOMPRESSED_BYTES {
        return Err(EngineError::ZipBombExceeded {
            max_bytes: MAX_UNCOMPRESSED_BYTES,
        });
    }
    let compressed_len = (compressed_len_bytes as u64).max(1);
    if actual_size > 64 * 1024 && actual_size > compressed_len.saturating_mul(MAX_COMPRESSION_RATIO)
    {
        return Err(EngineError::ZipSafetyViolation(
            "compression ratio exceeds safety threshold".to_owned(),
        ));
    }
    if !is_fit_magic(&fit_bytes) {
        return Err(EngineError::FitParseFailed(
            "extracted entry does not have a valid .FIT header".to_owned(),
        ));
    }
    Ok(fit_bytes)
}

/// Parses raw binary `.fit` bytes into a canonical [`Activity`] and chunked [`StreamChunk`] list.
///
/// # Errors
/// Returns [`EngineError`] if the FIT header is invalid, decoding fails, or no session/record
/// timestamps exist to anchor the activity.
pub fn parse_fit_bytes(
    fit_bytes: &[u8],
    ctx: &FitImportContext,
) -> Result<ParsedFitActivity, EngineError> {
    if fit_bytes.is_empty() {
        return Err(EngineError::EmptyPayload);
    }
    validate_fit_header(fit_bytes)?;

    let records = fitparser::from_bytes(fit_bytes)
        .map_err(|err| EngineError::FitParseFailed(err.to_string()))?;

    let (session, laps, raw_records) = partition_fit_records(&records)?;
    let start_time = session
        .start_time
        .or_else(|| {
            raw_records
                .first()
                .and_then(|r| field_timestamp(r, "timestamp"))
        })
        .ok_or_else(|| {
            EngineError::FitParseFailed("missing session or record start timestamp".to_owned())
        })?;

    let series = build_stream_series(&raw_records, start_time, session.sport);
    let duration_sec = session
        .elapsed_sec
        .or(session.timer_sec)
        .or_else(|| series.t_s.last().copied())
        .unwrap_or(0)
        .max(0);
    let lap_summaries = build_lap_summaries(&laps, start_time, session.sport);
    let sample_interval_sec = infer_sample_interval_sec(&series.t_s);
    let chunks = chunk_stream_series(&ctx.activity_id, &series, sample_interval_sec)?;

    let vo2_max_estimate = session.vo2_max;
    let activity = build_activity_summary(ActivityBuildInput {
        ctx,
        session,
        start_time,
        duration_sec,
        sample_interval_sec,
        series: &series,
        laps: lap_summaries,
        chunks: &chunks,
    });

    Ok(ParsedFitActivity {
        activity,
        chunks,
        vo2_max_estimate,
    })
}

fn enforce_fit_record_limit(record_count: usize) -> Result<(), EngineError> {
    if record_count > MAX_FIT_RECORDS {
        return Err(EngineError::FitParseFailed(format!(
            "FIT file exceeds maximum of {MAX_FIT_RECORDS} record messages"
        )));
    }
    Ok(())
}

fn partition_fit_records(
    records: &[FitDataRecord],
) -> Result<(SessionAccumulator, Vec<&FitDataRecord>, Vec<&FitDataRecord>), EngineError> {
    let mut session = SessionAccumulator::default();
    let mut laps = Vec::new();
    let mut raw_records = Vec::new();

    for record in records {
        match record.kind() {
            MesgNum::Session => session.ingest(record),
            MesgNum::Lap if laps.len() < MAX_LAPS => laps.push(record),
            MesgNum::Record => {
                enforce_fit_record_limit(raw_records.len() + 1)?;
                raw_records.push(record);
            }
            _ => {}
        }
    }

    Ok((session, laps, raw_records))
}

struct ActivityBuildInput<'a> {
    ctx: &'a FitImportContext,
    session: SessionAccumulator,
    start_time: DateTime<Utc>,
    duration_sec: i64,
    sample_interval_sec: i64,
    series: &'a StreamSeries,
    laps: Vec<LapSummary>,
    chunks: &'a [StreamChunk],
}

struct ComputedLoadAndZones {
    normalized_power_w: Option<i64>,
    load_tss: f64,
    intensity_factor: Option<f64>,
    tss_source: switchback_domain::TssSource,
    hr_zones_sec: Vec<i64>,
    power_zones_sec: Option<Vec<i64>>,
}

fn compute_load_and_zones(input: &ActivityBuildInput<'_>) -> ComputedLoadAndZones {
    let normalized_power_w = input.session.normalized_power_w.or_else(|| {
        #[allow(clippy::cast_possible_truncation)] // ALLOW: rounded wattage fits safely in i64.
        compute_normalized_power(&input.series.power_w).map(|v| v.round() as i64)
    });

    let load_estimate = estimate_session_tss(&SessionLoadInput {
        sport: input.session.sport,
        duration_sec: input.duration_sec,
        #[allow(clippy::cast_precision_loss)] // ALLOW: wattage fits cleanly in f64.
        normalized_power_w: normalized_power_w.map(|v| v as f64),
        #[allow(clippy::cast_precision_loss)] // ALLOW: wattage fits cleanly in f64.
        avg_power_w: input.session.avg_power_w.map(|v| v as f64),
        ftp_w: input.ctx.ftp_watts,
        avg_pace_sec_per_km: input.session.avg_pace_sec_per_km,
        threshold_pace_sec_per_km: input.ctx.threshold_pace_sec_per_km,
        #[allow(clippy::cast_precision_loss)] // ALLOW: bpm fits cleanly in f64.
        avg_hr_bpm: input.session.avg_hr_bpm.map(|v| v as f64),
        resting_hr_bpm: input.ctx.resting_hr_bpm,
        max_hr_bpm: input.ctx.max_hr_bpm,
        lthr_bpm: None,
        is_female: None,
        perceived_exertion: None,
        strength_volume_kg: None,
    });

    let hr_zones_sec: Vec<i64> = compute_hr_zone_distribution(
        &input.series.hr_bpm,
        input.sample_interval_sec,
        &input.ctx.user_hr_zones,
    )
    .into_iter()
    .map(|z| z.seconds)
    .collect();
    let power_zones_sec = input.ctx.ftp_watts.filter(|v| *v > 0.0).map(|ftp| {
        #[allow(clippy::cast_possible_truncation)] // ALLOW: rounded FTP fits safely in i64.
        let ftp_i64 = ftp.round() as i64;
        compute_power_zone_distribution(&input.series.power_w, input.sample_interval_sec, ftp_i64)
            .into_iter()
            .map(|z| z.seconds)
            .collect()
    });

    ComputedLoadAndZones {
        normalized_power_w,
        load_tss: input.session.provider_tss.unwrap_or(load_estimate.tss),
        intensity_factor: input.session.provider_if.or(load_estimate.intensity_factor),
        tss_source: if input.session.provider_tss.is_some() {
            switchback_domain::TssSource::Provider
        } else {
            load_estimate.source
        },
        hr_zones_sec,
        power_zones_sec,
    }
}

fn build_activity_summary(input: ActivityBuildInput<'_>) -> Activity {
    let derived = compute_load_and_zones(&input);
    let ActivityBuildInput {
        ctx,
        session,
        start_time,
        duration_sec,
        series,
        laps,
        chunks,
        ..
    } = input;

    let local_date = ctx
        .local_date_override
        .unwrap_or_else(|| start_time.date_naive());
    let name = ctx
        .name_override
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("Imported {} Activity", session.sport.as_str()));

    Activity {
        id: ctx.activity_id.clone(),
        source: ctx.source,
        provider_activity_id: ctx.provider_activity_id.clone(),
        dedup_fingerprint: compute_dedup_fingerprint(session.sport, start_time, duration_sec),
        name,
        sport_category: session.sport,
        provider_activity_type: session.provider_activity_type,
        start_time,
        end_time: Some(start_time + chrono::Duration::seconds(duration_sec)),
        local_date,
        duration_sec,
        moving_time_sec: session.timer_sec,
        distance_m: session.distance_m,
        elevation_gain_m: session.elevation_gain_m,
        avg_hr_bpm: session.avg_hr_bpm,
        max_hr_bpm: session.max_hr_bpm,
        avg_power_w: session.avg_power_w,
        normalized_power_w: derived.normalized_power_w,
        max_power_w: session.max_power_w,
        avg_pace_sec_per_km: session.avg_pace_sec_per_km,
        avg_swim_pace_sec_per_100m: (session.sport == SportCategory::Swimming)
            .then_some(session.avg_pace_sec_per_km)
            .flatten()
            .map(|p| p / 10.0),
        avg_cadence: session.avg_cadence,
        calories: session.calories,
        training_load: Some(derived.load_tss),
        intensity_factor: derived.intensity_factor,
        tss_source: derived.tss_source,
        strength_volume_kg: None,
        strength_sets: None,
        hr_zones_sec: derived.hr_zones_sec,
        power_zones_sec: derived.power_zones_sec,
        laps,
        matched_plan_id: None,
        matched_workout_id: None,
        adherence_status: AdherenceStatus::Unlinked,
        adherence_score: None,
        fit_parsed: true,
        stream_chunk_count: i64::try_from(chunks.len()).unwrap_or(0),
        stream_sample_count: i64::try_from(series.t_s.len()).unwrap_or(0),
        user_notes: None,
        perceived_exertion: None,
        created_at: ctx.imported_at,
        updated_at: ctx.imported_at,
    }
}

/// Splits a columnar [`StreamSeries`] into Firestore-safe [`StreamChunk`] documents.
///
/// Each chunk contains at most [`MAX_STREAM_CHUNK_SAMPLES`] samples and is checked against
/// [`MAX_STREAM_CHUNK_BYTES`] so serialized chunks stay well under Firestore's 1 MiB ceiling.
///
/// # Errors
/// Returns [`EngineError::ChunkBudgetExceeded`] if even a single-sample chunk exceeds the budget.
pub fn chunk_stream_series(
    activity_id: &ActivityId,
    series: &StreamSeries,
    sample_interval_sec: i64,
) -> Result<Vec<StreamChunk>, EngineError> {
    let total = series.t_s.len();
    if total == 0 {
        return Ok(Vec::new());
    }

    let resolution = if sample_interval_sec <= 1 {
        "1hz".to_owned()
    } else if sample_interval_sec == 5 {
        "5s".to_owned()
    } else {
        "raw".to_owned()
    };

    let mut chunks = Vec::new();
    let mut start = 0_usize;
    let mut chunk_idx = 0_i64;

    while start < total {
        let mut len = (total - start).min(MAX_STREAM_CHUNK_SAMPLES);
        loop {
            let slice = slice_series(series, start, start + len);
            let est_bytes = estimate_series_json_bytes(&slice);
            if est_bytes <= MAX_STREAM_CHUNK_BYTES {
                let start_offset_sec = slice.t_s.first().copied().unwrap_or(0);
                let end_offset_sec = slice.t_s.last().copied().unwrap_or(start_offset_sec);
                chunks.push(StreamChunk {
                    id: format!("chunk_{chunk_idx:04}"),
                    activity_id: activity_id.clone(),
                    chunk_index: chunk_idx,
                    start_offset_sec,
                    end_offset_sec,
                    sample_count: i64::try_from(len).unwrap_or(0),
                    resolution: resolution.clone(),
                    series: slice,
                });
                start += len;
                chunk_idx += 1;
                break;
            }
            if len == 1 {
                return Err(EngineError::ChunkBudgetExceeded {
                    actual_bytes: est_bytes,
                    max_bytes: MAX_STREAM_CHUNK_BYTES,
                });
            }
            len = (len / 2).max(1);
        }
    }

    Ok(chunks)
}

/// Checks whether `bytes` begins with the ZIP local file header signature (`PK\x03\x04`).
#[must_use]
pub fn is_zip_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && bytes[..4] == *b"PK\x03\x04"
}

/// Checks whether `bytes` contains the `.FIT` signature at header offsets `[8..12]`.
#[must_use]
pub fn is_fit_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 14 && bytes[8..12] == *b".FIT"
}

/// Validates FIT header size, `.FIT` signature, and declared payload length.
///
/// Guards against an integer underflow panic in `fitparser 0.12.0` when `header_size < input.len()`
/// or when a file is truncated relative to its declared `data_size`.
fn validate_fit_header(bytes: &[u8]) -> Result<(), EngineError> {
    if !is_fit_magic(bytes) {
        return Err(EngineError::FitParseFailed(
            "missing .FIT signature in header bytes [8..12]".to_owned(),
        ));
    }
    let header_size = usize::from(bytes[0]);
    if header_size != 12 && header_size != 14 {
        return Err(EngineError::FitParseFailed(format!(
            "unsupported FIT header size {header_size} (expected 12 or 14)"
        )));
    }
    if bytes.len() < header_size {
        return Err(EngineError::FitParseFailed(
            "FIT file shorter than declared header size".to_owned(),
        ));
    }
    let data_size = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let min_expected = header_size.saturating_add(data_size).saturating_add(2);
    if bytes.len() < min_expected {
        return Err(EngineError::FitParseFailed(format!(
            "truncated FIT file: got {} bytes, expected at least {min_expected}",
            bytes.len()
        )));
    }
    Ok(())
}

/// Computes a deterministic 16-hex FNV-1a deduplication fingerprint from sport, start minute,
/// and 10-second duration bucket (non-cryptographic dedup key).
#[must_use]
pub fn compute_dedup_fingerprint(
    sport: SportCategory,
    start_time: DateTime<Utc>,
    duration_sec: i64,
) -> String {
    let key = format!(
        "{}|{}|{}",
        sport.as_str(),
        start_time.timestamp().div_euclid(60),
        duration_sec.max(0) / 10
    );
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in key.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn scan_and_validate_zip_entries(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
) -> Result<Vec<usize>, EngineError> {
    let mut fit_indices = Vec::new();
    let mut declared_total = 0_u64;

    for idx in 0..archive.len() {
        let entry = archive
            .by_index(idx)
            .map_err(|err| EngineError::InvalidArchive(err.to_string()))?;

        let name = entry
            .name()
            .map_err(|err| EngineError::UnsafeZipPath {
                path: err.to_string(),
            })?
            .into_owned();
        validate_zip_entry_path(&name)?;

        if entry.is_symlink() {
            return Err(EngineError::ZipSafetyViolation(format!(
                "symlink entry disallowed: {name}"
            )));
        }

        let compression = entry.compression();
        if !matches!(
            compression,
            CompressionMethod::Stored | CompressionMethod::Deflated
        ) {
            return Err(EngineError::UnsupportedCompression {
                method: format!("{compression:?}"),
            });
        }

        declared_total = declared_total.saturating_add(entry.size());
        if declared_total > MAX_UNCOMPRESSED_BYTES {
            return Err(EngineError::ZipBombExceeded {
                max_bytes: MAX_UNCOMPRESSED_BYTES,
            });
        }

        if !entry.is_dir() && is_fit_filename(&name) {
            fit_indices.push(idx);
        }
    }

    Ok(fit_indices)
}

fn validate_zip_entry_path(raw: &str) -> Result<(), EngineError> {
    if raw.is_empty() || raw.contains('\0') || raw.contains('\\') || raw.starts_with('/') {
        return Err(EngineError::UnsafeZipPath {
            path: raw.to_owned(),
        });
    }
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(EngineError::UnsafeZipPath {
            path: raw.to_owned(),
        });
    }
    for segment in raw.split('/') {
        if segment == ".." || segment == "." {
            return Err(EngineError::UnsafeZipPath {
                path: raw.to_owned(),
            });
        }
    }
    Ok(())
}

fn is_fit_filename(name: &str) -> bool {
    let trimmed = name.trim();
    trimmed.len() > 4
        && trimmed[trimmed.len() - 4..].eq_ignore_ascii_case(".fit")
        && !trimmed.ends_with('/')
}

struct SessionAccumulator {
    sport: SportCategory,
    provider_activity_type: String,
    start_time: Option<DateTime<Utc>>,
    elapsed_sec: Option<i64>,
    timer_sec: Option<i64>,
    distance_m: Option<f64>,
    elevation_gain_m: Option<f64>,
    avg_hr_bpm: Option<i64>,
    max_hr_bpm: Option<i64>,
    avg_power_w: Option<i64>,
    normalized_power_w: Option<i64>,
    max_power_w: Option<i64>,
    avg_pace_sec_per_km: Option<f64>,
    avg_cadence: Option<f64>,
    calories: Option<i64>,
    provider_tss: Option<f64>,
    provider_if: Option<f64>,
    vo2_max: Option<f64>,
}

impl Default for SessionAccumulator {
    fn default() -> Self {
        Self {
            sport: SportCategory::Other,
            provider_activity_type: "other".to_owned(),
            start_time: None,
            elapsed_sec: None,
            timer_sec: None,
            distance_m: None,
            elevation_gain_m: None,
            avg_hr_bpm: None,
            max_hr_bpm: None,
            avg_power_w: None,
            normalized_power_w: None,
            max_power_w: None,
            avg_pace_sec_per_km: None,
            avg_cadence: None,
            calories: None,
            provider_tss: None,
            provider_if: None,
            vo2_max: None,
        }
    }
}

impl SessionAccumulator {
    fn ingest(&mut self, record: &FitDataRecord) {
        if let Some(raw_sport) = field_string(record, "sport") {
            self.sport = map_fit_sport(&raw_sport);
            self.provider_activity_type = raw_sport;
        }
        if let Some(sub_sport) = field_string(record, "sub_sport")
            && sub_sport != "generic"
        {
            self.provider_activity_type = sub_sport;
        }
        self.start_time = self
            .start_time
            .or_else(|| field_timestamp(record, "start_time"));
        self.elapsed_sec = self
            .elapsed_sec
            .or_else(|| field_rounded_i64(record, "total_elapsed_time"));
        self.timer_sec = self
            .timer_sec
            .or_else(|| field_rounded_i64(record, "total_timer_time"));
        self.distance_m = self
            .distance_m
            .or_else(|| field_f64(record, "total_distance"));
        self.elevation_gain_m = self
            .elevation_gain_m
            .or_else(|| field_f64(record, "total_ascent"));
        self.avg_hr_bpm = self
            .avg_hr_bpm
            .or_else(|| field_rounded_i64(record, "avg_heart_rate"));
        self.max_hr_bpm = self
            .max_hr_bpm
            .or_else(|| field_rounded_i64(record, "max_heart_rate"));
        self.avg_power_w = self
            .avg_power_w
            .or_else(|| field_rounded_i64(record, "avg_power"));
        self.normalized_power_w = self
            .normalized_power_w
            .or_else(|| field_rounded_i64(record, "normalized_power"));
        self.max_power_w = self
            .max_power_w
            .or_else(|| field_rounded_i64(record, "max_power"));
        let speed =
            field_f64(record, "enhanced_avg_speed").or_else(|| field_f64(record, "avg_speed"));
        if self.avg_pace_sec_per_km.is_none() {
            self.avg_pace_sec_per_km = speed.filter(|s| *s > 0.1).map(|s| 1_000.0 / s);
        }
        self.avg_cadence = self.avg_cadence.or_else(|| {
            field_f64(record, "avg_cadence")
                .or_else(|| field_f64(record, "avg_running_cadence"))
                .map(|v| normalize_cadence(self.sport, v))
        });
        self.calories = self
            .calories
            .or_else(|| field_rounded_i64(record, "total_calories"));
        self.provider_tss = self
            .provider_tss
            .or_else(|| field_f64(record, "training_stress_score"));
        self.provider_if = self
            .provider_if
            .or_else(|| field_f64(record, "intensity_factor"));
        self.vo2_max = self.vo2_max.or_else(|| field_f64(record, "vo2_max"));
    }
}

/// Normalizes Garmin FIT running cadence (single-foot cycles/min, e.g. `85..=98`) to total
/// steps/min (`spm`, e.g. `170..=196`) so stream and summary cadence share one consistent unit.
fn normalize_cadence(sport: SportCategory, raw: f64) -> f64 {
    if sport == SportCategory::Running && raw.is_finite() && raw > 0.0 && raw < 120.0 {
        raw * 2.0
    } else {
        raw
    }
}

fn map_fit_sport(raw: &str) -> SportCategory {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("run") {
        SportCategory::Running
    } else if lower.contains("cycl") || lower.contains("bik") {
        SportCategory::Cycling
    } else if lower.contains("swim") {
        SportCategory::Swimming
    } else if lower.contains("tri") || lower.contains("multisport") {
        SportCategory::Triathlon
    } else if lower.contains("strength") || lower.contains("train") {
        SportCategory::Strength
    } else {
        SportCategory::Other
    }
}

fn build_stream_series(
    records: &[&FitDataRecord],
    start_time: DateTime<Utc>,
    sport: SportCategory,
) -> StreamSeries {
    let mut series = StreamSeries {
        t_s: Vec::with_capacity(records.len()),
        hr_bpm: Vec::with_capacity(records.len()),
        power_w: Vec::with_capacity(records.len()),
        cadence: Vec::with_capacity(records.len()),
        speed_mps: Vec::with_capacity(records.len()),
        altitude_m: Vec::with_capacity(records.len()),
        lat_deg: Vec::with_capacity(records.len()),
        lng_deg: Vec::with_capacity(records.len()),
        temp_c: Vec::with_capacity(records.len()),
    };

    for (idx, record) in records.iter().enumerate() {
        let offset = field_timestamp(record, "timestamp").map_or_else(
            || i64::try_from(idx).unwrap_or(0),
            |ts| (ts - start_time).num_seconds().max(0),
        );
        series.t_s.push(offset);
        series.hr_bpm.push(field_rounded_i64(record, "heart_rate"));
        series.power_w.push(field_rounded_i64(record, "power"));
        series
            .cadence
            .push(field_f64(record, "cadence").map(|v| normalize_cadence(sport, v)));
        series
            .speed_mps
            .push(field_f64(record, "enhanced_speed").or_else(|| field_f64(record, "speed")));
        series
            .altitude_m
            .push(field_f64(record, "enhanced_altitude").or_else(|| field_f64(record, "altitude")));
        series
            .lat_deg
            .push(field_f64(record, "position_lat").map(semicircles_to_deg));
        series
            .lng_deg
            .push(field_f64(record, "position_long").map(semicircles_to_deg));
        series.temp_c.push(field_f64(record, "temperature"));
    }

    series
}

fn build_lap_summaries(
    laps: &[&FitDataRecord],
    start_time: DateTime<Utc>,
    sport: SportCategory,
) -> Vec<LapSummary> {
    laps.iter()
        .enumerate()
        .map(|(idx, record)| {
            let start_offset_sec = field_timestamp(record, "start_time")
                .map_or(0, |ts| (ts - start_time).num_seconds().max(0));
            let speed =
                field_f64(record, "enhanced_avg_speed").or_else(|| field_f64(record, "avg_speed"));
            LapSummary {
                lap_number: i64::try_from(idx + 1).unwrap_or(1),
                start_offset_sec,
                duration_sec: field_rounded_i64(record, "total_elapsed_time")
                    .or_else(|| field_rounded_i64(record, "total_timer_time"))
                    .unwrap_or(0)
                    .max(0),
                distance_m: field_f64(record, "total_distance"),
                avg_hr_bpm: field_rounded_i64(record, "avg_heart_rate"),
                avg_power_w: field_rounded_i64(record, "avg_power"),
                avg_pace_sec_per_km: speed.filter(|s| *s > 0.1).map(|s| 1_000.0 / s),
                avg_cadence: field_f64(record, "avg_cadence").map(|v| normalize_cadence(sport, v)),
            }
        })
        .collect()
}

/// Infers the median positive sample interval in seconds for a monotonic timestamp series.
#[must_use]
pub fn infer_sample_interval_sec(t_s: &[i64]) -> i64 {
    if t_s.len() < 2 {
        return 1;
    }
    let mut deltas: Vec<i64> = t_s
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .filter(|&d| d > 0)
        .collect();
    if deltas.is_empty() {
        return 1;
    }
    deltas.sort_unstable();
    deltas[deltas.len() / 2].max(1)
}

fn slice_series(series: &StreamSeries, start: usize, end: usize) -> StreamSeries {
    StreamSeries {
        t_s: series.t_s[start..end].to_vec(),
        hr_bpm: series.hr_bpm[start..end].to_vec(),
        power_w: series.power_w[start..end].to_vec(),
        cadence: series.cadence[start..end].to_vec(),
        speed_mps: series.speed_mps[start..end].to_vec(),
        altitude_m: series.altitude_m[start..end].to_vec(),
        lat_deg: series.lat_deg[start..end].to_vec(),
        lng_deg: series.lng_deg[start..end].to_vec(),
        temp_c: series.temp_c[start..end].to_vec(),
    }
}

fn estimate_series_json_bytes(series: &StreamSeries) -> usize {
    let n = series.t_s.len();
    // Conservative upper bound per columnar row (9 arrays, formatted numbers/nulls + commas).
    512_usize.saturating_add(n.saturating_mul(220))
}

fn semicircles_to_deg(semicircles: f64) -> f64 {
    semicircles * SEMICIRCLES_TO_DEGREES
}

fn find_field<'a>(record: &'a FitDataRecord, name: &str) -> Option<&'a Value> {
    record
        .fields()
        .iter()
        .find(|f| f.name() == name)
        .map(fitparser::FitDataField::value)
}

fn field_timestamp(record: &FitDataRecord, name: &str) -> Option<DateTime<Utc>> {
    match find_field(record, name)? {
        Value::Timestamp(dt) => Some(dt.to_utc()),
        _ => None,
    }
}

fn field_string(record: &FitDataRecord, name: &str) -> Option<String> {
    match find_field(record, name)? {
        Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
        Value::Enum(v) => Some(v.to_string()),
        _ => None,
    }
}

fn field_f64(record: &FitDataRecord, name: &str) -> Option<f64> {
    match find_field(record, name)? {
        Value::Float32(v) => f64::from(*v).is_finite().then_some(f64::from(*v)),
        Value::Float64(v) => v.is_finite().then_some(*v),
        Value::SInt8(v) => Some(f64::from(*v)),
        Value::UInt8(v) | Value::UInt8z(v) | Value::Byte(v) | Value::Enum(v) => Some(f64::from(*v)),
        Value::SInt16(v) => Some(f64::from(*v)),
        Value::UInt16(v) | Value::UInt16z(v) => Some(f64::from(*v)),
        Value::SInt32(v) => Some(f64::from(*v)),
        Value::UInt32(v) | Value::UInt32z(v) => Some(f64::from(*v)),
        // ALLOW: FIT numeric fields are bounded well within f64 precision.
        #[allow(clippy::cast_precision_loss)]
        Value::SInt64(v) => Some(*v as f64),
        // ALLOW: FIT numeric fields are bounded well within f64 precision.
        #[allow(clippy::cast_precision_loss)]
        Value::UInt64(v) | Value::UInt64z(v) => Some(*v as f64),
        _ => None,
    }
}

fn field_rounded_i64(record: &FitDataRecord, name: &str) -> Option<i64> {
    let val = field_f64(record, name)?;
    // ALLOW: FIT telemetry integer metrics (HR, power, seconds, calories) fit comfortably in i64.
    #[allow(clippy::cast_possible_truncation)]
    Some(val.round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zones::default_hr_zones;
    use chrono::TimeZone;
    use std::io::Write;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    fn build_synthetic_fit(record_count: u32) -> Vec<u8> {
        let mut data = Vec::new();
        // FIT epoch: 1989-12-31T00:00:00Z -> 2026-12-31T08:00:00Z
        let fit_epoch = Utc.with_ymd_and_hms(1989, 12, 31, 0, 0, 0).unwrap();
        let start_ts = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
        let fit_start = u32::try_from((start_ts - fit_epoch).num_seconds()).unwrap();

        // Definition local 0: Session (mesg_num 18)
        data.extend_from_slice(&[0x40, 0x00, 0x00]);
        data.extend_from_slice(&18_u16.to_le_bytes());
        data.push(6); // 6 fields
        data.extend_from_slice(&[5, 1, 0x00]); // sport (enum)
        data.extend_from_slice(&[2, 4, 0x86]); // start_time (uint32)
        data.extend_from_slice(&[7, 4, 0x86]); // total_elapsed_time (uint32, scale 1000)
        data.extend_from_slice(&[9, 4, 0x86]); // total_distance (uint32, scale 100)
        data.extend_from_slice(&[16, 1, 0x02]); // avg_heart_rate (uint8)
        data.extend_from_slice(&[20, 2, 0x84]); // avg_power (uint16)

        // Data local 0: Session (running = 1)
        data.push(0x00);
        data.push(1);
        data.extend_from_slice(&fit_start.to_le_bytes());
        data.extend_from_slice(&(record_count * 1000).to_le_bytes());
        data.extend_from_slice(&1_000_000_u32.to_le_bytes()); // 10,000 m
        data.push(152);
        data.extend_from_slice(&285_u16.to_le_bytes());

        // Definition local 1: Lap (mesg_num 19)
        data.extend_from_slice(&[0x41, 0x00, 0x00]);
        data.extend_from_slice(&19_u16.to_le_bytes());
        data.push(3);
        data.extend_from_slice(&[2, 4, 0x86]); // start_time
        data.extend_from_slice(&[7, 4, 0x86]); // total_elapsed_time
        data.extend_from_slice(&[15, 1, 0x02]); // avg_heart_rate

        // Data local 1: Lap
        data.push(0x01);
        data.extend_from_slice(&fit_start.to_le_bytes());
        data.extend_from_slice(&(record_count * 1000).to_le_bytes());
        data.push(152);

        // Definition local 2: Record (mesg_num 20)
        data.extend_from_slice(&[0x42, 0x00, 0x00]);
        data.extend_from_slice(&20_u16.to_le_bytes());
        data.push(4);
        data.extend_from_slice(&[253, 4, 0x86]); // timestamp
        data.extend_from_slice(&[3, 1, 0x02]); // heart_rate
        data.extend_from_slice(&[7, 2, 0x84]); // power
        data.extend_from_slice(&[4, 1, 0x02]); // cadence

        for offset in 0..record_count {
            data.push(0x02);
            data.extend_from_slice(&(fit_start + offset).to_le_bytes());
            data.push(148);
            data.extend_from_slice(&260_u16.to_le_bytes());
            data.push(88);
        }

        let data_len = u32::try_from(data.len()).unwrap();
        let mut header = vec![14, 0x20, 0x00, 0x08];
        header.extend_from_slice(&data_len.to_le_bytes());
        header.extend_from_slice(b".FIT");
        let h_crc = fit_crc16(&header);
        header.extend_from_slice(&h_crc.to_le_bytes());

        let mut fit = header;
        fit.extend_from_slice(&data);
        let d_crc = fit_crc16(&data);
        fit.extend_from_slice(&d_crc.to_le_bytes());
        fit
    }

    fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut writer = ZipWriter::new(Cursor::new(&mut buf));
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            for &(name, contents) in entries {
                writer.start_file(name, opts).unwrap();
                writer.write_all(contents).unwrap();
            }
            writer.finish().unwrap();
        }
        buf
    }

    fn test_ctx() -> FitImportContext {
        FitImportContext {
            activity_id: ActivityId::new("manual__fit-test-1").unwrap(),
            source: ActivitySource::Manual,
            provider_activity_id: "fit-test-1".to_owned(),
            name_override: Some("Synthetic Test Run".to_owned()),
            imported_at: Utc.with_ymd_and_hms(2026, 12, 31, 9, 0, 0).unwrap(),
            local_date_override: None,
            user_hr_zones: default_hr_zones(190),
            ftp_watts: Some(260.0),
            resting_hr_bpm: Some(50.0),
            max_hr_bpm: Some(190.0),
            threshold_pace_sec_per_km: Some(270.0),
        }
    }

    fn assert_parsed_summary_and_chunks(parsed: &ParsedFitActivity) {
        assert_eq!(parsed.activity.sport_category, SportCategory::Running);
        assert_eq!(parsed.activity.name, "Synthetic Test Run");
        assert_eq!(parsed.activity.duration_sec, 650);
        assert_eq!(parsed.activity.avg_hr_bpm, Some(152));
        assert_eq!(parsed.activity.avg_power_w, Some(285));
        assert_eq!(parsed.activity.laps.len(), 1);
        assert!(parsed.activity.fit_parsed);
        assert_eq!(parsed.chunks.len(), 2);
        assert_eq!(parsed.chunks[0].id, "chunk_0000");
        assert_eq!(parsed.chunks[0].sample_count, 600);
        assert_eq!(parsed.chunks[1].id, "chunk_0001");
        assert_eq!(parsed.chunks[1].sample_count, 50);
        assert_eq!(parsed.chunks[0].series.cadence[0], Some(176.0));
    }

    fn assert_chunk_size_limits(chunks: &[StreamChunk]) {
        for chunk in chunks {
            let encoded = serde_json::to_vec(chunk).unwrap();
            assert!(encoded.len() <= MAX_STREAM_CHUNK_BYTES);
            assert!(encoded.len() < 1_048_576);
        }
    }

    #[test]
    fn test_parse_fit_or_zip_decodes_synthetic_zip_and_chunks_streams() {
        let fit = build_synthetic_fit(650);
        let zip = make_zip(&[("activity.fit", &fit)]);

        let parsed = parse_fit_or_zip(&zip, &test_ctx()).unwrap();
        assert_parsed_summary_and_chunks(&parsed);
        assert_chunk_size_limits(&parsed.chunks);
    }

    #[test]
    fn test_extract_single_fit_rejects_traversal_missing_and_multiple() {
        let fit = build_synthetic_fit(10);

        let traversal = make_zip(&[("../evil.fit", &fit)]);
        assert!(matches!(
            extract_single_fit_from_zip(&traversal),
            Err(EngineError::UnsafeZipPath { .. })
        ));

        let abs = make_zip(&[("/etc/activity.fit", &fit)]);
        assert!(matches!(
            extract_single_fit_from_zip(&abs),
            Err(EngineError::UnsafeZipPath { .. })
        ));

        let missing = make_zip(&[("readme.txt", b"hello")]);
        assert!(matches!(
            extract_single_fit_from_zip(&missing),
            Err(EngineError::MissingFitEntry)
        ));

        let multiple = make_zip(&[("a.fit", &fit), ("b.fit", &fit)]);
        assert!(matches!(
            extract_single_fit_from_zip(&multiple),
            Err(EngineError::MultipleFitEntries { count: 2 })
        ));
    }

    #[test]
    fn test_extract_single_fit_rejects_zip_bomb_ratio() {
        // 512 KiB of zeroes compresses to < 1 KiB (>100x ratio -> rejected!)
        let bomb_payload = vec![0_u8; 512 * 1024];
        let zip = make_zip(&[("bomb.fit", &bomb_payload)]);
        assert!(matches!(
            extract_single_fit_from_zip(&zip),
            Err(EngineError::ZipSafetyViolation(_))
        ));
    }

    #[test]
    fn test_parse_fit_or_zip_rejects_empty_and_corrupt_bytes() {
        let ctx = test_ctx();
        assert!(matches!(
            parse_fit_or_zip(&[], &ctx),
            Err(EngineError::EmptyPayload)
        ));
        assert!(matches!(
            parse_fit_or_zip(b"not a fit or zip file", &ctx),
            Err(EngineError::InvalidArchive(_))
        ));
        let mut fake_fit = vec![0_u8; 20];
        fake_fit[8..12].copy_from_slice(b".FIT");
        assert!(matches!(
            parse_fit_bytes(&fake_fit, &ctx),
            Err(EngineError::FitParseFailed(_))
        ));

        let mut truncated = vec![0_u8; 20];
        truncated[0] = 14;
        truncated[4..8].copy_from_slice(&500_u32.to_le_bytes());
        truncated[8..12].copy_from_slice(b".FIT");
        assert!(matches!(
            parse_fit_bytes(&truncated, &ctx),
            Err(EngineError::FitParseFailed(_))
        ));
    }

    #[test]
    fn test_enforce_fit_record_limit_rejects_above_max() {
        assert!(enforce_fit_record_limit(0).is_ok());
        assert!(enforce_fit_record_limit(MAX_FIT_RECORDS).is_ok());
        assert!(matches!(
            enforce_fit_record_limit(MAX_FIT_RECORDS + 1),
            Err(EngineError::FitParseFailed(msg)) if msg.contains("100000")
        ));
    }
}
