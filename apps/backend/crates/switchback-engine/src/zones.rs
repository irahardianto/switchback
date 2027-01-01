//! Heart rate and power training zone builders, distributions, and Zone 2 weekly volume.

use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use switchback_domain::{Activity, HrZone, PowerZone};

/// Minimum physiological heart rate accepted during zone bucketing (filters sensor dropouts).
const MIN_VALID_HR_BPM: i64 = 30;

/// Distribution of time spent in a single training zone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZoneDistribution {
    /// 1-based zone index (`1..=5` for HR, `1..=7` for Coggan power).
    pub zone: i64,
    /// Human-readable zone label.
    pub label: String,
    /// Accumulated time in seconds.
    pub seconds: i64,
    /// Share of total valid time (`0.0..=100.0`).
    pub pct: f64,
}

/// Builds the default 5-zone heart rate model as contiguous percentages of `max_hr_bpm`.
///
/// Returns an empty vector if `max_hr_bpm <= 0`.
#[must_use]
pub fn default_hr_zones(max_hr_bpm: i64) -> Vec<HrZone> {
    if max_hr_bpm <= 0 {
        return Vec::new();
    }
    let pct = |p: f64| -> i64 {
        // ALLOW: max HR values are small positive integers (< 300).
        #[allow(clippy::cast_precision_loss)]
        let raw = (max_hr_bpm as f64) * p;
        // ALLOW: rounded bpm fits easily in i64 and is positive.
        #[allow(clippy::cast_possible_truncation)]
        {
            raw.round() as i64
        }
    };

    let z1_max = pct(0.60);
    let z2_max = pct(0.70).max(z1_max + 1);
    let z3_max = pct(0.80).max(z2_max + 1);
    let z4_max = pct(0.90).max(z3_max + 1);
    let z5_max = max_hr_bpm.max(z4_max + 1);

    vec![
        HrZone {
            zone: 1,
            label: "Recovery".to_owned(),
            min_bpm: pct(0.50),
            max_bpm: z1_max,
        },
        HrZone {
            zone: 2,
            label: "Aerobic".to_owned(),
            min_bpm: z1_max + 1,
            max_bpm: z2_max,
        },
        HrZone {
            zone: 3,
            label: "Tempo".to_owned(),
            min_bpm: z2_max + 1,
            max_bpm: z3_max,
        },
        HrZone {
            zone: 4,
            label: "Threshold".to_owned(),
            min_bpm: z3_max + 1,
            max_bpm: z4_max,
        },
        HrZone {
            zone: 5,
            label: "VO2 Max".to_owned(),
            min_bpm: z4_max + 1,
            max_bpm: z5_max,
        },
    ]
}

/// Builds the classic 7-zone Coggan cycling power model from `ftp_watts`.
///
/// Returns an empty vector if `ftp_watts <= 0`.
#[must_use]
pub fn default_power_zones(ftp_watts: i64) -> Vec<PowerZone> {
    if ftp_watts <= 0 {
        return Vec::new();
    }
    let pct = |p: f64| -> i64 {
        // ALLOW: FTP wattage is well below 2^52.
        #[allow(clippy::cast_precision_loss)]
        let raw = (ftp_watts as f64) * p;
        // ALLOW: rounded watts fit safely in i64.
        #[allow(clippy::cast_possible_truncation)]
        {
            raw.round() as i64
        }
    };

    let z1_max = pct(0.55);
    let z2_max = pct(0.75).max(z1_max + 1);
    let z3_max = pct(0.90).max(z2_max + 1);
    let z4_max = pct(1.05).max(z3_max + 1);
    let z5_max = pct(1.20).max(z4_max + 1);
    let z6_max = pct(1.50).max(z5_max + 1);
    let z7_max = ftp_watts.saturating_mul(4).max(z6_max + 1);

    vec![
        PowerZone {
            zone: 1,
            label: "Active Recovery".to_owned(),
            min_w: 0,
            max_w: z1_max,
        },
        PowerZone {
            zone: 2,
            label: "Endurance".to_owned(),
            min_w: z1_max + 1,
            max_w: z2_max,
        },
        PowerZone {
            zone: 3,
            label: "Tempo".to_owned(),
            min_w: z2_max + 1,
            max_w: z3_max,
        },
        PowerZone {
            zone: 4,
            label: "Lactate Threshold".to_owned(),
            min_w: z3_max + 1,
            max_w: z4_max,
        },
        PowerZone {
            zone: 5,
            label: "VO2 Max".to_owned(),
            min_w: z4_max + 1,
            max_w: z5_max,
        },
        PowerZone {
            zone: 6,
            label: "Anaerobic Capacity".to_owned(),
            min_w: z5_max + 1,
            max_w: z6_max,
        },
        PowerZone {
            zone: 7,
            label: "Neuromuscular Power".to_owned(),
            min_w: z6_max + 1,
            max_w: z7_max,
        },
    ]
}

/// Computes time in seconds and percentage per heart rate zone from a stream of HR samples.
///
/// Samples below `30` bpm or `None` are ignored as sensor dropouts. Valid readings below Zone 1's
/// lower bound bucket into the lowest zone; readings above the top zone bucket into the top zone.
#[must_use]
pub fn compute_hr_zone_distribution(
    hr_samples: &[Option<i64>],
    sample_interval_sec: i64,
    zones: &[HrZone],
) -> Vec<ZoneDistribution> {
    if zones.is_empty() {
        return Vec::new();
    }
    let step_sec = sample_interval_sec.max(1);
    let mut ordered: Vec<&HrZone> = zones.iter().collect();
    ordered.sort_by_key(|z| z.zone);

    let mut seconds = vec![0_i64; ordered.len()];
    for bpm in hr_samples.iter().filter_map(|s| *s) {
        if bpm < MIN_VALID_HR_BPM {
            continue;
        }
        let idx = find_zone_index(ordered.len(), |i| bpm <= ordered[i].max_bpm);
        seconds[idx] = seconds[idx].saturating_add(step_sec);
    }

    finalize_distribution(
        ordered.into_iter().map(|z| (z.zone, z.label.as_str())),
        &seconds,
    )
}

/// Computes Coggan 7-zone power distribution (seconds and percentage) given `ftp_watts`.
///
/// Coasting (`0 W`) counts toward Zone 1 (`Active Recovery`); negative and `None` samples are
/// ignored. Returns an empty vector when `ftp_watts <= 0`.
#[must_use]
pub fn compute_power_zone_distribution(
    power_samples: &[Option<i64>],
    sample_interval_sec: i64,
    ftp_watts: i64,
) -> Vec<ZoneDistribution> {
    let zones = default_power_zones(ftp_watts);
    compute_power_zone_distribution_with_zones(power_samples, sample_interval_sec, &zones)
}

/// Computes power zone distribution against caller-provided [`PowerZone`] bounds.
#[must_use]
pub fn compute_power_zone_distribution_with_zones(
    power_samples: &[Option<i64>],
    sample_interval_sec: i64,
    zones: &[PowerZone],
) -> Vec<ZoneDistribution> {
    if zones.is_empty() {
        return Vec::new();
    }
    let step_sec = sample_interval_sec.max(1);
    let mut ordered: Vec<&PowerZone> = zones.iter().collect();
    ordered.sort_by_key(|z| z.zone);

    let mut seconds = vec![0_i64; ordered.len()];
    for watts in power_samples.iter().filter_map(|s| *s) {
        if watts < 0 {
            continue;
        }
        let idx = find_zone_index(ordered.len(), |i| watts <= ordered[i].max_w);
        seconds[idx] = seconds[idx].saturating_add(step_sec);
    }

    finalize_distribution(
        ordered.into_iter().map(|z| (z.zone, z.label.as_str())),
        &seconds,
    )
}

/// Calculates total Zone 2 minutes across activities in the trailing 7-day window ending on
/// `as_of_date` (inclusive).
///
/// Uses `hr_zones_sec[1]` when present, falling back to `power_zones_sec[1]` if HR zones are
/// unavailable for an activity.
#[must_use]
pub fn compute_zone2_weekly_minutes(activities: &[Activity], as_of_date: NaiveDate) -> f64 {
    let start_date = as_of_date - Duration::days(6);
    compute_zone2_minutes_in_window(activities, start_date, as_of_date)
}

/// Calculates total Zone 2 minutes across activities falling inside `[start_date, end_date]`.
#[must_use]
pub fn compute_zone2_minutes_in_window(
    activities: &[Activity],
    start_date: NaiveDate,
    end_date: NaiveDate,
) -> f64 {
    if end_date < start_date {
        return 0.0;
    }
    let total_sec: i64 = activities
        .iter()
        .filter(|act| act.local_date >= start_date && act.local_date <= end_date)
        .filter_map(|act| {
            act.hr_zones_sec
                .get(1)
                .copied()
                .filter(|&sec| sec >= 0)
                .or_else(|| {
                    act.power_zones_sec
                        .as_ref()
                        .and_then(|pz| pz.get(1).copied())
                        .filter(|&sec| sec >= 0)
                })
        })
        .fold(0_i64, i64::saturating_add);

    // ALLOW: weekly Zone 2 seconds are tiny relative to f64 mantissa precision.
    #[allow(clippy::cast_precision_loss)]
    {
        (total_sec as f64) / 60.0
    }
}

fn find_zone_index(len: usize, predicate: impl Fn(usize) -> bool) -> usize {
    for idx in 0..len {
        if predicate(idx) {
            return idx;
        }
    }
    len.saturating_sub(1)
}

fn finalize_distribution<'a>(
    zones: impl Iterator<Item = (i64, &'a str)>,
    seconds: &[i64],
) -> Vec<ZoneDistribution> {
    let total_sec: i64 = seconds.iter().copied().fold(0_i64, i64::saturating_add);
    zones
        .zip(seconds.iter().copied())
        .map(|((zone, label), sec)| {
            let pct = if total_sec > 0 {
                // ALLOW: zone seconds fit accurately in f64 for activity durations.
                #[allow(clippy::cast_precision_loss)]
                let share = (sec as f64) / (total_sec as f64) * 100.0;
                share
            } else {
                0.0
            };
            ZoneDistribution {
                zone,
                label: label.to_owned(),
                seconds: sec,
                pct,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use switchback_domain::{
        ActivityId, ActivitySource, AdherenceStatus, SportCategory, TssSource,
    };

    fn make_activity(date: NaiveDate, hr_z2: i64, power_z2: Option<i64>) -> Activity {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
        Activity {
            id: ActivityId::new("act-1").unwrap(),
            source: ActivitySource::Mock,
            provider_activity_id: "1".to_owned(),
            dedup_fingerprint: "0000000000000000".to_owned(),
            name: "Base Run".to_owned(),
            sport_category: SportCategory::Running,
            provider_activity_type: "running".to_owned(),
            start_time: now,
            end_time: Some(now),
            local_date: date,
            duration_sec: 3600,
            moving_time_sec: Some(3600),
            distance_m: Some(10_000.0),
            elevation_gain_m: None,
            avg_hr_bpm: Some(138),
            max_hr_bpm: Some(150),
            avg_power_w: None,
            normalized_power_w: None,
            max_power_w: None,
            avg_pace_sec_per_km: None,
            avg_swim_pace_sec_per_100m: None,
            avg_cadence: None,
            calories: None,
            training_load: Some(50.0),
            intensity_factor: None,
            tss_source: TssSource::Hr,
            strength_volume_kg: None,
            strength_sets: None,
            hr_zones_sec: if hr_z2 >= 0 {
                vec![300, hr_z2, 100, 0, 0]
            } else {
                Vec::new()
            },
            power_zones_sec: power_z2.map(|p| vec![0, p, 0, 0, 0, 0, 0]),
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
    fn test_default_hr_zones_contiguous_and_rejects_zero() {
        assert!(default_hr_zones(0).is_empty());
        assert!(default_hr_zones(-100).is_empty());

        let zones = default_hr_zones(190);
        assert_eq!(zones.len(), 5);
        for pair in zones.windows(2) {
            assert_eq!(pair[1].min_bpm, pair[0].max_bpm + 1);
        }
        assert_eq!(zones[4].max_bpm, 190);
    }

    #[test]
    fn test_default_power_zones_coggan_seven_zones() {
        assert!(default_power_zones(0).is_empty());
        let zones = default_power_zones(250);
        assert_eq!(zones.len(), 7);
        assert_eq!(zones[0].min_w, 0);
        assert_eq!(zones[0].max_w, 138);
        assert_eq!(zones[1].max_w, 188);
        for pair in zones.windows(2) {
            assert_eq!(pair[1].min_w, pair[0].max_w + 1);
        }
    }

    #[test]
    fn test_compute_hr_zone_distribution_buckets_and_percentages() {
        let zones = default_hr_zones(200);
        // Z1<=120, Z2<=140, Z3<=160, Z4<=180, Z5>180
        let samples = vec![
            None,
            Some(10),  // dropout ignored
            Some(100), // Z1
            Some(130), // Z2
            Some(135), // Z2
            Some(155), // Z3
            Some(175), // Z4
            Some(195), // Z5
        ];

        let dist = compute_hr_zone_distribution(&samples, 5, &zones);
        assert_eq!(dist.len(), 5);
        assert_eq!(dist[0].seconds, 5);
        assert_eq!(dist[1].seconds, 10);
        assert_eq!(dist[2].seconds, 5);
        assert_eq!(dist[3].seconds, 5);
        assert_eq!(dist[4].seconds, 5);
        let total_pct: f64 = dist.iter().map(|z| z.pct).sum();
        assert!((total_pct - 100.0).abs() < 1e-6);
    }

    #[test]
    fn test_compute_hr_zone_distribution_empty_samples_no_nan() {
        let zones = default_hr_zones(185);
        let dist = compute_hr_zone_distribution(&[], 1, &zones);
        assert_eq!(dist.len(), 5);
        assert!(dist.iter().all(|z| z.seconds == 0 && z.pct == 0.0));
        assert!(compute_hr_zone_distribution(&[Some(140)], 1, &[]).is_empty());
    }

    #[test]
    fn test_compute_power_zone_distribution_handles_coasting_and_all_zones() {
        let samples = vec![
            None,
            Some(-5),  // invalid negative ignored
            Some(0),   // Z1 coasting
            Some(160), // Z2 (FTP=250 -> 139..=188)
            Some(210), // Z3
            Some(250), // Z4
            Some(285), // Z5
            Some(350), // Z6
            Some(600), // Z7
        ];

        let dist = compute_power_zone_distribution(&samples, 10, 250);
        assert_eq!(dist.len(), 7);
        assert!(dist.iter().all(|z| z.seconds == 10));
        assert!(compute_power_zone_distribution(&samples, 1, 0).is_empty());
    }

    #[test]
    fn test_compute_zone2_weekly_minutes_prefers_hr_and_falls_back_to_power() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let activities = vec![
            make_activity(today, 1800, Some(600)),
            make_activity(today - Duration::days(3), -1, Some(2400)),
            make_activity(today - Duration::days(6), 1200, None),
            make_activity(today - Duration::days(7), 9999, None), // outside 7d window
        ];

        let minutes = compute_zone2_weekly_minutes(&activities, today);
        assert!((minutes - 90.0).abs() < 1e-6);
        assert!(
            compute_zone2_minutes_in_window(&activities, today, today - Duration::days(1)).abs()
                < 1e-6
        );
    }
}
