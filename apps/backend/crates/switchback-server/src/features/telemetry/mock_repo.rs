//! Thread-safe in-memory implementation of [`TelemetryRepo`] for local dev and tests.

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use switchback_domain::{
    Activity, ActivityId, Benchmark, DailyWellness, PhysioZones, StreamChunk, UserId,
};

use crate::features::telemetry::error::TelemetryError;
use crate::features::telemetry::repo::{ActivityPage, ActivityQueryFilter, TelemetryRepo};

#[derive(Default)]
struct MockTelemetryState {
    wellness: BTreeMap<(UserId, NaiveDate), DailyWellness>,
    activities: BTreeMap<(UserId, String), Activity>,
    streams: BTreeMap<(UserId, String), Vec<StreamChunk>>,
    fit_errors: BTreeMap<(UserId, String), String>,
    physio_zones: BTreeMap<UserId, PhysioZones>,
    benchmarks: BTreeMap<(UserId, String), Benchmark>,
}

/// In-memory [`TelemetryRepo`] adapter used when `STORAGE_MODE=memory` and in unit tests.
#[derive(Clone, Default)]
pub struct MockTelemetryRepo {
    state: Arc<RwLock<MockTelemetryState>>,
}

impl MockTelemetryRepo {
    /// Creates an empty [`MockTelemetryRepo`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl TelemetryRepo for MockTelemetryRepo {
    async fn list_wellness(
        &self,
        uid: &UserId,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<DailyWellness>, TelemetryError> {
        let guard = self.state.read().map_err(|_| {
            TelemetryError::Internal(anyhow::anyhow!("mock telemetry lock poisoned"))
        })?;
        let mut items: Vec<DailyWellness> = guard
            .wellness
            .iter()
            .filter(|((owner, date), _)| owner == uid && *date >= start_date && *date <= end_date)
            .map(|(_, w)| w.clone())
            .collect();
        items.sort_by_key(|w| w.date);
        Ok(items)
    }

    async fn get_wellness(
        &self,
        uid: &UserId,
        date: NaiveDate,
    ) -> Result<Option<DailyWellness>, TelemetryError> {
        let guard = self.state.read().map_err(|_| {
            TelemetryError::Internal(anyhow::anyhow!("mock telemetry lock poisoned"))
        })?;
        Ok(guard.wellness.get(&(uid.clone(), date)).cloned())
    }

    async fn upsert_wellness_partial(
        &self,
        uid: &UserId,
        wellness: &DailyWellness,
    ) -> Result<(), TelemetryError> {
        let mut guard = self.state.write().map_err(|_| {
            TelemetryError::Internal(anyhow::anyhow!("mock telemetry lock poisoned"))
        })?;
        let key = (uid.clone(), wellness.date);
        if let Some(existing) = guard.wellness.get_mut(&key) {
            merge_wellness_in_place(existing, wellness);
        } else {
            guard.wellness.insert(key, wellness.clone());
        }
        Ok(())
    }

    async fn update_wellness_readiness(
        &self,
        uid: &UserId,
        input: &crate::features::telemetry::repo::UpdateWellnessReadinessInput<'_>,
    ) -> Result<(), TelemetryError> {
        let crate::features::telemetry::repo::UpdateWellnessReadinessInput {
            date,
            total_daily_tss,
            readiness,
            updated_at,
        } = *input;
        let mut guard = self.state.write().map_err(|_| {
            TelemetryError::Internal(anyhow::anyhow!("mock telemetry lock poisoned"))
        })?;
        let key = (uid.clone(), date);
        if let Some(existing) = guard.wellness.get_mut(&key) {
            existing.total_daily_tss = total_daily_tss;
            existing.readiness = Some(readiness.clone());
            existing.updated_at = updated_at;
        } else {
            guard.wellness.insert(
                key,
                DailyWellness {
                    date,
                    sleep: None,
                    hrv: None,
                    rhr_bpm: None,
                    body_battery: None,
                    stress: None,
                    spo2: None,
                    weight_kg: None,
                    steps: None,
                    hydration_ml: None,
                    active_kcal: None,
                    vo2_max: None,
                    fitness_age: None,
                    total_daily_tss,
                    readiness: Some(readiness.clone()),
                    sources: vec!["engine".to_owned()],
                    created_at: updated_at,
                    updated_at,
                },
            );
        }
        Ok(())
    }

    async fn list_activities(
        &self,
        uid: &UserId,
        filter: &ActivityQueryFilter,
    ) -> Result<ActivityPage, TelemetryError> {
        let guard = self.state.read().map_err(|_| {
            TelemetryError::Internal(anyhow::anyhow!("mock telemetry lock poisoned"))
        })?;
        let mut matched: Vec<Activity> = guard
            .activities
            .iter()
            .filter(|((owner, _), act)| owner == uid && matches_filter(act, filter))
            .map(|(_, act)| act.clone())
            .collect();
        matched.sort_by(|a, b| {
            b.local_date
                .cmp(&a.local_date)
                .then_with(|| b.id.as_str().cmp(a.id.as_str()))
        });
        let total_count = u64::try_from(matched.len()).ok();
        if let Some(cursor) = &filter.cursor {
            matched.retain(|a| {
                a.local_date < cursor.local_date
                    || (a.local_date == cursor.local_date && a.id.as_str() < cursor.id.as_str())
            });
        }
        let has_more = matched.len() > filter.limit;
        let items: Vec<Activity> = matched.into_iter().take(filter.limit).collect();
        let next_cursor = if has_more {
            items
                .last()
                .map(|last| crate::features::telemetry::repo::ActivityCursor {
                    local_date: last.local_date,
                    id: last.id.as_str().to_owned(),
                })
        } else {
            None
        };
        Ok(ActivityPage {
            items,
            next_cursor,
            has_more,
            total_count,
        })
    }

    async fn list_all_activities_in_range(
        &self,
        uid: &UserId,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<Activity>, TelemetryError> {
        let guard = self.state.read().map_err(|_| {
            TelemetryError::Internal(anyhow::anyhow!("mock telemetry lock poisoned"))
        })?;
        let mut items: Vec<Activity> = guard
            .activities
            .iter()
            .filter(|((owner, _), a)| {
                owner == uid && a.local_date >= start_date && a.local_date <= end_date
            })
            .map(|(_, a)| a.clone())
            .collect();
        items.sort_by(|a, b| {
            b.local_date
                .cmp(&a.local_date)
                .then_with(|| b.id.as_str().cmp(a.id.as_str()))
        });
        Ok(items)
    }

    async fn get_activity(
        &self,
        uid: &UserId,
        activity_id: &ActivityId,
    ) -> Result<Option<Activity>, TelemetryError> {
        let guard = self.state.read().map_err(|_| {
            TelemetryError::Internal(anyhow::anyhow!("mock telemetry lock poisoned"))
        })?;
        Ok(guard
            .activities
            .get(&(uid.clone(), activity_id.as_str().to_owned()))
            .cloned())
    }

    async fn upsert_activity_from_sync(
        &self,
        uid: &UserId,
        activity: &Activity,
    ) -> Result<(), TelemetryError> {
        let mut guard = self.state.write().map_err(|_| {
            TelemetryError::Internal(anyhow::anyhow!("mock telemetry lock poisoned"))
        })?;
        let key = (uid.clone(), activity.id.as_str().to_owned());
        if let Some(existing) = guard.activities.get(&key).cloned() {
            let mut merged = activity.clone();
            merged.user_notes = existing.user_notes;
            merged.perceived_exertion = existing.perceived_exertion;
            merged.matched_plan_id = existing.matched_plan_id;
            merged.matched_workout_id = existing.matched_workout_id;
            merged.adherence_status = existing.adherence_status;
            merged.adherence_score = existing.adherence_score;
            merged.fit_parsed = existing.fit_parsed;
            merged.stream_chunk_count = existing.stream_chunk_count;
            merged.stream_sample_count = existing.stream_sample_count;
            merged.created_at = existing.created_at;
            guard.activities.insert(key, merged);
        } else {
            guard.activities.insert(key, activity.clone());
        }
        Ok(())
    }

    async fn insert_or_replace_activity(
        &self,
        uid: &UserId,
        activity: &Activity,
    ) -> Result<(), TelemetryError> {
        let mut guard = self.state.write().map_err(|_| {
            TelemetryError::Internal(anyhow::anyhow!("mock telemetry lock poisoned"))
        })?;
        guard.activities.insert(
            (uid.clone(), activity.id.as_str().to_owned()),
            activity.clone(),
        );
        Ok(())
    }

    async fn update_activity_match(
        &self,
        uid: &UserId,
        update: &crate::features::telemetry::repo::ActivityMatchUpdate,
    ) -> Result<(), TelemetryError> {
        let mut guard = self.state.write().map_err(|_| {
            TelemetryError::Internal(anyhow::anyhow!("mock telemetry lock poisoned"))
        })?;
        if let Some(act) = guard
            .activities
            .get_mut(&(uid.clone(), update.activity_id.as_str().to_owned()))
        {
            act.matched_plan_id = Some(update.plan_id.clone());
            act.matched_workout_id = Some(update.workout_id.clone());
            act.adherence_status = update.status;
            act.adherence_score = Some(update.score);
            act.updated_at = update.updated_at;
        }
        Ok(())
    }

    async fn replace_activity_streams(
        &self,
        uid: &UserId,
        activity_id: &ActivityId,
        chunks: &[StreamChunk],
        updated_at: DateTime<Utc>,
    ) -> Result<(), TelemetryError> {
        let mut guard = self.state.write().map_err(|_| {
            TelemetryError::Internal(anyhow::anyhow!("mock telemetry lock poisoned"))
        })?;
        let key = (uid.clone(), activity_id.as_str().to_owned());
        let mut ordered = chunks.to_vec();
        ordered.sort_by_key(|c| c.chunk_index);
        let chunk_count = i64::try_from(ordered.len()).unwrap_or(0);
        let sample_count: i64 = ordered.iter().map(|c| c.sample_count).sum();
        // Write chunks BEFORE updating parent `fit_parsed = true`.
        guard.streams.insert(key.clone(), ordered);
        guard.fit_errors.remove(&key);
        if let Some(act) = guard.activities.get_mut(&key) {
            act.fit_parsed = true;
            act.stream_chunk_count = chunk_count;
            act.stream_sample_count = sample_count;
            act.updated_at = updated_at;
        }
        Ok(())
    }

    async fn apply_parsed_fit_enrichment(
        &self,
        uid: &UserId,
        enrichment: &crate::features::telemetry::repo::ParsedFitEnrichment<'_>,
    ) -> Result<(), TelemetryError> {
        let mut guard = self.state.write().map_err(|_| {
            TelemetryError::Internal(anyhow::anyhow!("mock telemetry lock poisoned"))
        })?;
        let key = (uid.clone(), enrichment.activity_id.as_str().to_owned());
        let mut ordered = enrichment.chunks.to_vec();
        ordered.sort_by_key(|c| c.chunk_index);
        let chunk_count = i64::try_from(ordered.len()).unwrap_or(0);
        let sample_count: i64 = ordered.iter().map(|c| c.sample_count).sum();
        // Write chunks BEFORE updating parent `fit_parsed = true`.
        guard.streams.insert(key.clone(), ordered);
        guard.fit_errors.remove(&key);
        if let Some(act) = guard.activities.get_mut(&key) {
            act.fit_parsed = true;
            act.stream_chunk_count = chunk_count;
            act.stream_sample_count = sample_count;
            act.laps = enrichment
                .laps
                .iter()
                .take(switchback_engine::MAX_LAPS)
                .copied()
                .collect();
            act.hr_zones_sec = enrichment.hr_zones_sec.to_vec();
            if let Some(pz) = enrichment.power_zones_sec {
                act.power_zones_sec = Some(pz.to_vec());
            }
            if let Some(np) = enrichment.normalized_power_w {
                act.normalized_power_w = Some(np);
            }
            if let Some(mp) = enrichment.max_power_w {
                act.max_power_w = Some(mp);
            }
            act.updated_at = enrichment.updated_at;
        }
        Ok(())
    }

    async fn mark_activity_fit_error(
        &self,
        uid: &UserId,
        activity_id: &ActivityId,
        sanitized_error: &str,
        updated_at: DateTime<Utc>,
    ) -> Result<(), TelemetryError> {
        let mut guard = self.state.write().map_err(|_| {
            TelemetryError::Internal(anyhow::anyhow!("mock telemetry lock poisoned"))
        })?;
        let key = (uid.clone(), activity_id.as_str().to_owned());
        guard
            .fit_errors
            .insert(key.clone(), sanitized_error.chars().take(300).collect());
        if let Some(act) = guard.activities.get_mut(&key) {
            act.fit_parsed = false;
            act.updated_at = updated_at;
        }
        Ok(())
    }

    async fn get_activity_streams(
        &self,
        uid: &UserId,
        activity_id: &ActivityId,
    ) -> Result<Vec<StreamChunk>, TelemetryError> {
        let guard = self.state.read().map_err(|_| {
            TelemetryError::Internal(anyhow::anyhow!("mock telemetry lock poisoned"))
        })?;
        Ok(guard
            .streams
            .get(&(uid.clone(), activity_id.as_str().to_owned()))
            .cloned()
            .unwrap_or_default())
    }

    async fn get_physio_zones(&self, uid: &UserId) -> Result<Option<PhysioZones>, TelemetryError> {
        let guard = self.state.read().map_err(|_| {
            TelemetryError::Internal(anyhow::anyhow!("mock telemetry lock poisoned"))
        })?;
        Ok(guard.physio_zones.get(uid).cloned())
    }

    async fn upsert_physio_zones(
        &self,
        uid: &UserId,
        zones: &PhysioZones,
    ) -> Result<(), TelemetryError> {
        let mut guard = self.state.write().map_err(|_| {
            TelemetryError::Internal(anyhow::anyhow!("mock telemetry lock poisoned"))
        })?;
        guard.physio_zones.insert(uid.clone(), zones.clone());
        Ok(())
    }

    async fn upsert_benchmarks(
        &self,
        uid: &UserId,
        benchmarks: &[Benchmark],
    ) -> Result<(), TelemetryError> {
        let mut guard = self.state.write().map_err(|_| {
            TelemetryError::Internal(anyhow::anyhow!("mock telemetry lock poisoned"))
        })?;
        for b in benchmarks {
            guard
                .benchmarks
                .insert((uid.clone(), b.id.clone()), b.clone());
        }
        Ok(())
    }

    async fn list_benchmarks(
        &self,
        uid: &UserId,
        start_date: Option<NaiveDate>,
        end_date: Option<NaiveDate>,
    ) -> Result<Vec<Benchmark>, TelemetryError> {
        let guard = self.state.read().map_err(|_| {
            TelemetryError::Internal(anyhow::anyhow!("mock telemetry lock poisoned"))
        })?;
        let mut out: Vec<Benchmark> = guard
            .benchmarks
            .iter()
            .filter(|((owner, _), b)| {
                owner == uid
                    && start_date.is_none_or(|s| b.recorded_date >= s)
                    && end_date.is_none_or(|e| b.recorded_date <= e)
            })
            .map(|(_, b)| b.clone())
            .collect();
        out.sort_by(|a, b| {
            a.recorded_date
                .cmp(&b.recorded_date)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(out)
    }
}

fn merge_wellness_in_place(existing: &mut DailyWellness, incoming: &DailyWellness) {
    if incoming.sleep.is_some() {
        existing.sleep.clone_from(&incoming.sleep);
    }
    if incoming.hrv.is_some() {
        existing.hrv.clone_from(&incoming.hrv);
    }
    if incoming.rhr_bpm.is_some() {
        existing.rhr_bpm = incoming.rhr_bpm;
    }
    if incoming.body_battery.is_some() {
        existing.body_battery = incoming.body_battery;
    }
    if incoming.stress.is_some() {
        existing.stress = incoming.stress;
    }
    if incoming.spo2.is_some() {
        existing.spo2 = incoming.spo2;
    }
    if incoming.weight_kg.is_some() {
        existing.weight_kg = incoming.weight_kg;
    }
    if incoming.steps.is_some() {
        existing.steps = incoming.steps;
    }
    if incoming.hydration_ml.is_some() {
        existing.hydration_ml = incoming.hydration_ml;
    }
    if incoming.active_kcal.is_some() {
        existing.active_kcal = incoming.active_kcal;
    }
    if incoming.vo2_max.is_some() {
        existing.vo2_max = incoming.vo2_max;
    }
    if incoming.fitness_age.is_some() {
        existing.fitness_age = incoming.fitness_age;
    }
    for src in &incoming.sources {
        if !existing.sources.contains(src) {
            existing.sources.push(src.clone());
        }
    }
    existing.updated_at = incoming.updated_at;
}

fn matches_filter(act: &Activity, filter: &ActivityQueryFilter) -> bool {
    if let Some(start) = filter.start_date
        && act.local_date < start
    {
        return false;
    }
    if let Some(end) = filter.end_date
        && act.local_date > end
    {
        return false;
    }
    if let Some(sport) = filter.sport
        && act.sport_category != sport
    {
        return false;
    }
    if let Some(term) = &filter.search {
        let name_hit = act.name.to_ascii_lowercase().contains(term);
        let sub_hit = act
            .provider_activity_type
            .to_ascii_lowercase()
            .contains(term);
        if !name_hit && !sub_hit {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use switchback_domain::{
        ActivitySource, AdherenceStatus, SleepSummary, SportCategory, TssSource,
    };

    fn sample_activity(id: &str, date: NaiveDate, sport: SportCategory) -> Activity {
        let ts = Utc.with_ymd_and_hms(2026, 12, 29, 13, 0, 0).unwrap();
        Activity {
            id: ActivityId::new(id).unwrap(),
            source: ActivitySource::Mock,
            provider_activity_id: id.to_owned(),
            dedup_fingerprint: "0123456789abcdef".to_owned(),
            name: "Threshold Run".to_owned(),
            sport_category: sport,
            provider_activity_type: "running".to_owned(),
            start_time: ts,
            end_time: None,
            local_date: date,
            duration_sec: 3000,
            moving_time_sec: Some(2950),
            distance_m: Some(10_000.0),
            elevation_gain_m: Some(100.0),
            avg_hr_bpm: Some(158),
            max_hr_bpm: Some(176),
            avg_power_w: None,
            normalized_power_w: None,
            max_power_w: None,
            avg_pace_sec_per_km: Some(300.0),
            avg_swim_pace_sec_per_100m: None,
            avg_cadence: Some(176.0),
            calories: Some(650),
            training_load: Some(68.0),
            intensity_factor: Some(0.92),
            tss_source: TssSource::Hr,
            strength_volume_kg: None,
            strength_sets: None,
            hr_zones_sec: vec![100, 900, 800, 1000, 200],
            power_zones_sec: None,
            laps: Vec::new(),
            matched_plan_id: None,
            matched_workout_id: None,
            adherence_status: AdherenceStatus::Unlinked,
            adherence_score: None,
            fit_parsed: false,
            stream_chunk_count: 0,
            stream_sample_count: 0,
            user_notes: Some("Felt sharp".to_owned()),
            perceived_exertion: Some(7),
            created_at: ts,
            updated_at: ts,
        }
    }

    #[tokio::test]
    async fn test_mock_telemetry_preserves_partial_wellness_and_user_activity_notes() {
        let repo = MockTelemetryRepo::new();
        let u1 = UserId::new("u1").unwrap();
        let u2 = UserId::new("u2").unwrap();
        let date = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 4, 0, 0).unwrap();

        let morning = DailyWellness {
            date,
            sleep: Some(SleepSummary {
                duration_sec: Some(27_000),
                score: Some(82),
                ..SleepSummary::default()
            }),
            hrv: None,
            rhr_bpm: Some(50),
            body_battery: None,
            stress: None,
            spo2: None,
            weight_kg: None,
            steps: None,
            hydration_ml: None,
            active_kcal: None,
            vo2_max: None,
            fitness_age: None,
            total_daily_tss: 0.0,
            readiness: None,
            sources: vec!["garmin_personal_api".to_owned()],
            created_at: now,
            updated_at: now,
        };
        repo.upsert_wellness_partial(&u1, &morning).await.unwrap();

        let evening = DailyWellness {
            sleep: None,
            rhr_bpm: None,
            steps: Some(10_500),
            ..morning.clone()
        };
        repo.upsert_wellness_partial(&u1, &evening).await.unwrap();
        let reloaded = repo.get_wellness(&u1, date).await.unwrap().unwrap();
        assert_eq!(reloaded.sleep.unwrap().score, Some(82));
        assert_eq!(reloaded.rhr_bpm, Some(50));
        assert_eq!(reloaded.steps, Some(10_500));
        assert!(repo.get_wellness(&u2, date).await.unwrap().is_none());

        let act = sample_activity("mock__1", date, SportCategory::Running);
        repo.insert_or_replace_activity(&u1, &act).await.unwrap();
        let mut resynced = act.clone();
        resynced.user_notes = None;
        resynced.perceived_exertion = None;
        resynced.name = "Updated Title".to_owned();
        repo.upsert_activity_from_sync(&u1, &resynced)
            .await
            .unwrap();
        let got = repo.get_activity(&u1, &act.id).await.unwrap().unwrap();
        assert_eq!(got.name, "Updated Title");
        assert_eq!(got.user_notes.as_deref(), Some("Felt sharp"));
        assert_eq!(got.perceived_exertion, Some(7));
        assert!(repo.get_activity(&u2, &act.id).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn test_mock_apply_parsed_fit_enrichment_updates_fields_and_clears_errors() {
        use switchback_domain::{LapSummary, StreamSeries};
        let repo = MockTelemetryRepo::new();
        let u1 = UserId::new("u1").unwrap();
        let date = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 5, 0, 0).unwrap();
        let act = sample_activity("mock__2", date, SportCategory::Cycling);
        repo.insert_or_replace_activity(&u1, &act).await.unwrap();
        repo.mark_activity_fit_error(&u1, &act.id, "temp error", now)
            .await
            .unwrap();

        let chunk = StreamChunk {
            id: "chunk_0000".to_owned(),
            activity_id: act.id.clone(),
            chunk_index: 0,
            start_offset_sec: 0,
            end_offset_sec: 1,
            sample_count: 2,
            resolution: "1hz".to_owned(),
            series: StreamSeries {
                t_s: vec![0, 1],
                hr_bpm: vec![Some(140), Some(142)],
                power_w: vec![Some(250), Some(260)],
                cadence: vec![None, None],
                speed_mps: vec![None, None],
                altitude_m: vec![None, None],
                lat_deg: vec![None, None],
                lng_deg: vec![None, None],
                temp_c: vec![None, None],
            },
        };
        let laps = vec![LapSummary {
            lap_number: 1,
            start_offset_sec: 0,
            duration_sec: 1200,
            distance_m: Some(10_000.0),
            avg_hr_bpm: Some(141),
            avg_power_w: Some(255),
            avg_pace_sec_per_km: None,
            avg_cadence: Some(90.0),
        }];
        let pz = vec![100, 200, 300];
        let enrichment = crate::features::telemetry::repo::ParsedFitEnrichment {
            activity_id: &act.id,
            chunks: &[chunk],
            laps: &laps,
            hr_zones_sec: &[10, 20, 30, 40, 50],
            power_zones_sec: Some(&pz),
            normalized_power_w: Some(265),
            max_power_w: Some(410),
            updated_at: now,
        };
        repo.apply_parsed_fit_enrichment(&u1, &enrichment)
            .await
            .unwrap();

        let got = repo.get_activity(&u1, &act.id).await.unwrap().unwrap();
        assert!(got.fit_parsed);
        assert_eq!(got.stream_chunk_count, 1);
        assert_eq!(got.stream_sample_count, 2);
        assert_eq!(got.laps, laps);
        assert_eq!(got.hr_zones_sec, vec![10, 20, 30, 40, 50]);
        assert_eq!(got.power_zones_sec.as_deref(), Some(&pz[..]));
        assert_eq!(got.normalized_power_w, Some(265));
        assert_eq!(got.max_power_w, Some(410));
        assert_eq!(
            repo.get_activity_streams(&u1, &act.id).await.unwrap().len(),
            1
        );
        assert!(
            !repo
                .state
                .read()
                .unwrap()
                .fit_errors
                .contains_key(&(u1, "mock__2".to_owned()))
        );
    }
}
