//! Wellness aggregation helpers for [`GarminPersonalApiClient`].

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use switchback_domain::{
    BodyBatterySummary, DailyWellness, Spo2Summary, StressSummary, Vo2MaxSummary,
};

use crate::error::ProviderError;
use crate::garmin::client::{GarminPersonalApiClient, SubEndpointTracker};
use crate::garmin::dto::{GarminDailySummaryV2ItemDto, parse_garmin_date};

struct WellnessMergeContext<'a> {
    start_date: NaiveDate,
    end_date: NaiveDate,
    now: DateTime<Utc>,
    days: &'a mut BTreeMap<NaiveDate, DailyWellness>,
    tracker: &'a mut SubEndpointTracker,
}

impl GarminPersonalApiClient {
    pub(super) async fn fetch_and_merge_wellness(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<DailyWellness>, ProviderError> {
        let now = self.clock.now_utc();
        let mut days: BTreeMap<NaiveDate, DailyWellness> = BTreeMap::new();
        let mut tracker = SubEndpointTracker::default();
        let mut ctx = WellnessMergeContext {
            start_date,
            end_date,
            now,
            days: &mut days,
            tracker: &mut tracker,
        };

        self.merge_sleep_range(&mut ctx).await?;
        self.merge_hrv_range(&mut ctx).await?;
        self.merge_body_battery_range(&mut ctx).await?;
        self.merge_stress_range(&mut ctx).await?;
        self.merge_steps_range(&mut ctx).await?;
        self.merge_hydration_range(&mut ctx).await?;
        self.merge_summaries_and_biometrics(&mut ctx).await?;
        tracker.finish_or_err(days.into_values().collect())
    }

    async fn merge_sleep_range(
        &self,
        ctx: &mut WellnessMergeContext<'_>,
    ) -> Result<(), ProviderError> {
        let res = self
            .fetch_sleep_summaries(ctx.start_date, ctx.end_date)
            .await;
        if let Some(sleep) = ctx.tracker.record("sleep_summaries", res)? {
            for item in sleep {
                let eff = item.effective();
                if let Some(date) = parse_garmin_date(eff.calendar_date.as_deref()) {
                    let row = entry_for_date(ctx.days, date, ctx.now);
                    row.sleep = Some(item.to_summary());
                    if row.rhr_bpm.is_none() {
                        row.rhr_bpm = eff.resting_heart_rate;
                    }
                }
            }
        }
        Ok(())
    }

    async fn merge_hrv_range(
        &self,
        ctx: &mut WellnessMergeContext<'_>,
    ) -> Result<(), ProviderError> {
        let res = self.fetch_hrv_summaries(ctx.start_date, ctx.end_date).await;
        if let Some(Some(hrv_range)) = ctx.tracker.record("hrv_summaries", res)? {
            for item in hrv_range.hrv_summaries {
                if let Some(date) = parse_garmin_date(item.calendar_date.as_deref()) {
                    entry_for_date(ctx.days, date, ctx.now).hrv = Some(item.to_summary());
                }
            }
        }
        Ok(())
    }

    async fn merge_body_battery_range(
        &self,
        ctx: &mut WellnessMergeContext<'_>,
    ) -> Result<(), ProviderError> {
        let res = self.fetch_body_battery(ctx.start_date, ctx.end_date).await;
        if let Some(body_battery) = ctx.tracker.record("body_battery", res)? {
            for item in body_battery {
                if let Some(date) = parse_garmin_date(item.date.as_deref()) {
                    entry_for_date(ctx.days, date, ctx.now).body_battery = Some(item.to_summary());
                }
            }
        }
        Ok(())
    }

    async fn merge_stress_range(
        &self,
        ctx: &mut WellnessMergeContext<'_>,
    ) -> Result<(), ProviderError> {
        let res = self.fetch_daily_stress(ctx.start_date, ctx.end_date).await;
        if let Some(stress) = ctx.tracker.record("daily_stress", res)? {
            for item in stress {
                if let Some(date) = parse_garmin_date(item.calendar_date.as_deref()) {
                    entry_for_date(ctx.days, date, ctx.now).stress = Some(item.to_summary());
                }
            }
        }
        Ok(())
    }

    async fn merge_steps_range(
        &self,
        ctx: &mut WellnessMergeContext<'_>,
    ) -> Result<(), ProviderError> {
        let res = self.fetch_daily_steps(ctx.start_date, ctx.end_date).await;
        if let Some(steps) = ctx.tracker.record("daily_steps", res)? {
            for item in steps {
                if let Some(date) = parse_garmin_date(item.calendar_date.as_deref()) {
                    entry_for_date(ctx.days, date, ctx.now).steps = item.total_steps;
                }
            }
        }
        Ok(())
    }

    async fn merge_hydration_range(
        &self,
        ctx: &mut WellnessMergeContext<'_>,
    ) -> Result<(), ProviderError> {
        let res = self
            .fetch_daily_hydration(ctx.start_date, ctx.end_date)
            .await;
        if let Some(hydration) = ctx.tracker.record("daily_hydration", res)? {
            for item in hydration {
                if let Some(date) = parse_garmin_date(item.calendar_date.as_deref()) {
                    entry_for_date(ctx.days, date, ctx.now).hydration_ml = item.value_in_ml;
                }
            }
        }
        Ok(())
    }

    async fn merge_summaries_and_biometrics(
        &self,
        ctx: &mut WellnessMergeContext<'_>,
    ) -> Result<(), ProviderError> {
        self.merge_daily_summaries_v2(ctx).await?;
        self.merge_weight_range(ctx).await?;
        self.merge_vo2_max(ctx).await?;
        self.backfill_recent_rhr(ctx.start_date, ctx.end_date, ctx.now, ctx.days)
            .await;
        self.merge_latest_spo2_and_fitness_age(ctx).await
    }

    async fn merge_daily_summaries_v2(
        &self,
        ctx: &mut WellnessMergeContext<'_>,
    ) -> Result<(), ProviderError> {
        let res = self
            .fetch_daily_summaries_v2(ctx.start_date, ctx.end_date)
            .await;
        if let Some(summaries) = ctx.tracker.record("daily_summaries_v2", res)? {
            for item in summaries.data {
                if let Some(date) = parse_garmin_date(item.calendar_date.as_deref()) {
                    merge_daily_summary_v2_item(entry_for_date(ctx.days, date, ctx.now), &item);
                }
            }
        }
        Ok(())
    }

    async fn merge_weight_range(
        &self,
        ctx: &mut WellnessMergeContext<'_>,
    ) -> Result<(), ProviderError> {
        let res = self.fetch_weight_range(ctx.start_date, ctx.end_date).await;
        if let Some(Some(weights)) = ctx.tracker.record("weight_range", res)? {
            for (date, kg) in weights.daily_weights_kg() {
                entry_for_date(ctx.days, date, ctx.now).weight_kg = Some(kg);
            }
        }
        Ok(())
    }

    async fn merge_vo2_max(&self, ctx: &mut WellnessMergeContext<'_>) -> Result<(), ProviderError> {
        let res = self
            .fetch_vo2_max(ctx.start_date, ctx.end_date, &["RUNNING", "CYCLING"])
            .await;
        if let Some(vo2) = ctx.tracker.record("vo2_max", res)? {
            for item in vo2 {
                if let Some(date) = item.date() {
                    let (running, cycling) = item.values();
                    if running.is_some() || cycling.is_some() {
                        entry_for_date(ctx.days, date, ctx.now).vo2_max =
                            Some(Vo2MaxSummary { running, cycling });
                    }
                }
            }
        }
        Ok(())
    }

    async fn merge_latest_spo2_and_fitness_age(
        &self,
        ctx: &mut WellnessMergeContext<'_>,
    ) -> Result<(), ProviderError> {
        if let Some(Some(spo2)) = ctx
            .tracker
            .record("spo2_day", self.fetch_spo2(ctx.end_date).await)?
        {
            entry_for_date(ctx.days, ctx.end_date, ctx.now).spo2 = Some(spo2.to_summary());
        }
        if let Some(Some(age)) = ctx
            .tracker
            .record("fitness_age", self.fetch_fitness_age(ctx.end_date).await)?
            && let Some(val) = age.fitness_age
        {
            entry_for_date(ctx.days, ctx.end_date, ctx.now).fitness_age = opt_fitness_age_int(val);
        }
        Ok(())
    }

    async fn backfill_recent_rhr(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
        now: DateTime<Utc>,
        days: &mut BTreeMap<NaiveDate, DailyWellness>,
    ) {
        let rhr_start = start_date.max(end_date - chrono::Duration::days(6));
        let mut cursor = end_date;
        while cursor >= rhr_start {
            let needs_rhr = days.get(&cursor).is_none_or(|day| day.rhr_bpm.is_none());
            if needs_rhr {
                match self.fetch_daily_heart_rate(cursor).await {
                    Ok(Some(hr)) if hr.resting_heart_rate.is_some() => {
                        entry_for_date(days, cursor, now).rhr_bpm = hr.resting_heart_rate;
                    }
                    Ok(_) => {}
                    Err(err) => {
                        tracing::debug!(
                            date = %cursor,
                            error = %err,
                            "skipping daily heart rate backfill for day"
                        );
                    }
                }
            }
            match cursor.pred_opt() {
                Some(prev) => cursor = prev,
                None => break,
            }
        }
    }
}

fn merge_daily_summary_v2_item(row: &mut DailyWellness, item: &GarminDailySummaryV2ItemDto) {
    if item.resting_heart_rate.is_some() {
        row.rhr_bpm = item.resting_heart_rate;
    }
    if row.steps.is_none() {
        row.steps = item.total_steps;
    }
    if item.active_kilocalories.is_some() {
        row.active_kcal = item.active_kilocalories;
    }
    if row.stress.is_none()
        && (item.average_stress_level.is_some() || item.max_stress_level.is_some())
    {
        row.stress = Some(StressSummary {
            avg_level: item.average_stress_level,
            max_level: item.max_stress_level,
            rest_sec: None,
            low_sec: None,
            medium_sec: None,
            high_sec: None,
        });
    }
    if row.body_battery.is_none()
        && (item.body_battery_highest_value.is_some()
            || item.body_battery_lowest_value.is_some()
            || item.body_battery_most_recent_value.is_some())
    {
        row.body_battery = Some(BodyBatterySummary {
            charged: item.body_battery_charged_value,
            drained: item.body_battery_drained_value,
            morning_high: item.body_battery_highest_value,
            evening_low: item.body_battery_lowest_value,
            current: item.body_battery_most_recent_value,
        });
    }
    if row.spo2.is_none() && (item.average_spo2.is_some() || item.lowest_spo2.is_some()) {
        row.spo2 = Some(Spo2Summary {
            avg_pct: item.average_spo2,
            lowest_pct: item.lowest_spo2,
            latest_pct: item.average_spo2,
        });
    }
}

fn entry_for_date(
    days: &mut BTreeMap<NaiveDate, DailyWellness>,
    date: NaiveDate,
    now: DateTime<Utc>,
) -> &mut DailyWellness {
    days.entry(date).or_insert_with(|| DailyWellness {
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
        total_daily_tss: 0.0,
        readiness: None,
        sources: vec!["garmin_personal_api".to_owned()],
        created_at: now,
        updated_at: now,
    })
}

fn opt_fitness_age_int(val: f64) -> Option<i64> {
    if !val.is_finite() || !(0.0..=150.0).contains(&val) {
        return None;
    }
    // ALLOW: value is finite and explicitly bounded within 0.0..=150.0.
    #[allow(clippy::cast_possible_truncation)]
    Some(val.round() as i64)
}
