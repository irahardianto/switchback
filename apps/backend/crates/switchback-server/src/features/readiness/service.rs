//! Business orchestration service for the `readiness` vertical slice.

use std::sync::Arc;

use chrono::{Duration, NaiveDate};
use switchback_domain::{Clock, LifeEvent, LifeEventId, UserId};
use switchback_engine::{
    DEFAULT_TARGET_SLEEP_SEC, ReadinessInput, compute_load_series, evaluate_readiness,
};

use crate::features::readiness::error::ReadinessError;
use crate::features::readiness::logic;
use crate::features::readiness::models::{
    CreateLifeEventRequest, CreateLifeEventResponse, LifeEventListResponse, LifeEventResponse,
    ListLifeEventsQuery, OverviewQuery, ReadinessOverviewResponse, ReadinessTrendsResponse,
    TrendsQuery, UpdateLifeEventRequest,
};
use crate::features::readiness::repo::{
    ReadinessRepo, ReadinessTelemetryPort, ReadinessTriagePort,
};

/// Constructor-injected service handling readiness overview, trends, and life events.
pub struct ReadinessService {
    repo: Arc<dyn ReadinessRepo>,
    telemetry: Arc<dyn ReadinessTelemetryPort>,
    triage: Arc<dyn ReadinessTriagePort>,
    clock: Arc<dyn Clock>,
}

impl ReadinessService {
    /// Constructs a new [`ReadinessService`] from injected dependencies.
    #[must_use]
    pub fn new(
        repo: Arc<dyn ReadinessRepo>,
        telemetry: Arc<dyn ReadinessTelemetryPort>,
        triage: Arc<dyn ReadinessTriagePort>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            repo,
            telemetry,
            triage,
            clock,
        }
    }

    /// Computes readiness overview for `?date=` (defaults to today in user TZ, falling back to
    /// the most recent synced wellness day within the prior 7 days when today has no reading yet).
    ///
    /// # Errors
    /// Returns [`ReadinessError`] on invalid date or persistence/port failures.
    pub async fn get_overview(
        &self,
        uid: &UserId,
        query: &OverviewQuery,
    ) -> Result<ReadinessOverviewResponse, ReadinessError> {
        let tz = self.telemetry.get_user_timezone(uid).await?;
        if let Some(raw) = query.date.as_deref() {
            let target_date = logic::parse_date_field("date", raw)?;
            return self.compute_overview_for_date(uid, target_date).await;
        }
        let today = self.clock.today_in_tz(tz);
        let fetch_start = today - Duration::days(logic::BASELINE_WARMUP_DAYS);
        let wellness = self
            .telemetry
            .list_wellness(uid, fetch_start, today)
            .await?;
        let effective_date = logic::resolve_effective_overview_date(today, &wellness);
        if effective_date == today {
            self.compute_overview_with_wellness(uid, today, wellness)
                .await
        } else {
            self.compute_overview_for_date(uid, effective_date).await
        }
    }

    /// Computes readiness and training load trend points over `?days=` (`7..=365`).
    ///
    /// # Errors
    /// Returns [`ReadinessError`] on invalid query range or port failures.
    pub async fn get_trends(
        &self,
        uid: &UserId,
        query: &TrendsQuery,
    ) -> Result<ReadinessTrendsResponse, ReadinessError> {
        let days = logic::validate_trend_days(query.days)?;
        let tz = self.telemetry.get_user_timezone(uid).await?;
        let end_date = self.clock.today_in_tz(tz);
        let start_date = end_date - Duration::days(days - 1);
        let fetch_start = start_date - Duration::days(logic::BASELINE_WARMUP_DAYS);

        let sensitivity = self.telemetry.get_recovery_sensitivity(uid).await?;
        let wellness = self
            .telemetry
            .list_wellness(uid, fetch_start, end_date)
            .await?;
        let activities = self
            .telemetry
            .list_activities(uid, fetch_start, end_date)
            .await?;

        let points =
            logic::build_trend_points(start_date, end_date, &wellness, &activities, sensitivity);
        Ok(ReadinessTrendsResponse {
            days,
            start_date,
            end_date,
            points,
        })
    }

    /// Lists life events for `uid` matching optional date window and active flag.
    ///
    /// # Errors
    /// Returns [`ReadinessError`] on invalid date filters or storage errors.
    pub async fn list_life_events(
        &self,
        uid: &UserId,
        query: &ListLifeEventsQuery,
    ) -> Result<LifeEventListResponse, ReadinessError> {
        let start_date = match query.start_date.as_deref() {
            Some(raw) => Some(logic::parse_date_field("start_date", raw)?),
            None => None,
        };
        let end_date = match query.end_date.as_deref() {
            Some(raw) => Some(logic::parse_date_field("end_date", raw)?),
            None => None,
        };
        if let (Some(s), Some(e)) = (start_date, end_date) {
            logic::validate_date_order(s, e)?;
        }
        let active_only = query.active_only.unwrap_or(true);
        let items = self
            .repo
            .list_life_events(uid, start_date, end_date, active_only)
            .await?;
        Ok(LifeEventListResponse {
            items: items.iter().map(LifeEventResponse::from).collect(),
        })
    }

    /// Creates a new life event and optionally invokes [`ReadinessTriagePort`].
    ///
    /// # Errors
    /// Returns [`ReadinessError`] on validation, storage, or triage failures.
    pub async fn create_life_event(
        &self,
        uid: &UserId,
        req: CreateLifeEventRequest,
    ) -> Result<CreateLifeEventResponse, ReadinessError> {
        let kind = logic::parse_life_event_kind(&req.kind)?;
        let severity = logic::parse_life_event_severity(&req.severity)?;
        let title = logic::validate_title(&req.title)?;
        let start_date = logic::parse_date_field("start_date", &req.start_date)?;
        let end_date = match req.end_date.as_deref() {
            Some(raw) => logic::parse_date_field("end_date", raw)?,
            None => start_date,
        };
        logic::validate_date_order(start_date, end_date)?;
        let notes = logic::validate_notes(req.notes.as_deref().unwrap_or_default())?;

        let now = self.clock.now_utc();
        let mut event = LifeEvent {
            id: LifeEventId::generate(),
            kind,
            title,
            start_date,
            end_date,
            severity,
            notes,
            impact_tags: logic::default_impact_tags(kind),
            active: true,
            triggered_proposal_id: None,
            created_at: now,
            updated_at: now,
        };
        self.repo.upsert_life_event(uid, &event).await?;

        let tz = self.telemetry.get_user_timezone(uid).await?;
        let today = self.clock.today_in_tz(tz);
        let overview = self.compute_overview_for_date(uid, today).await?;

        let mut proposal_id = None;
        if req.evaluate_proposals
            && let Some(pid) = self
                .triage
                .evaluate_life_event(uid, &event, &overview)
                .await?
        {
            event.triggered_proposal_id = Some(pid.clone());
            event.updated_at = self.clock.now_utc();
            self.repo.upsert_life_event(uid, &event).await?;
            proposal_id = Some(pid.as_str().to_owned());
        }

        Ok(CreateLifeEventResponse {
            event: LifeEventResponse::from(&event),
            readiness_score: overview.score,
            proposal_id,
        })
    }

    /// Fetches a single active life event (`404` if missing or soft-deleted).
    ///
    /// # Errors
    /// Returns [`ReadinessError::NotFound`] or [`ReadinessError::Storage`].
    pub async fn get_life_event(
        &self,
        uid: &UserId,
        raw_event_id: &str,
    ) -> Result<LifeEventResponse, ReadinessError> {
        let event = self.require_active_event(uid, raw_event_id).await?;
        Ok(LifeEventResponse::from(&event))
    }

    /// Updates editable fields on an active life event.
    ///
    /// # Errors
    /// Returns [`ReadinessError::NotFound`], [`ReadinessError::Validation`], or storage errors.
    pub async fn update_life_event(
        &self,
        uid: &UserId,
        raw_event_id: &str,
        req: UpdateLifeEventRequest,
    ) -> Result<LifeEventResponse, ReadinessError> {
        let mut event = self.require_active_event(uid, raw_event_id).await?;
        if let Some(kind_raw) = req.kind {
            event.kind = logic::parse_life_event_kind(&kind_raw)?;
            event.impact_tags = logic::default_impact_tags(event.kind);
        }
        if let Some(title_raw) = req.title {
            event.title = logic::validate_title(&title_raw)?;
        }
        if let Some(severity_raw) = req.severity {
            event.severity = logic::parse_life_event_severity(&severity_raw)?;
        }
        if let Some(notes_raw) = req.notes {
            event.notes = logic::validate_notes(&notes_raw)?;
        }
        if let Some(start_raw) = req.start_date {
            event.start_date = logic::parse_date_field("start_date", &start_raw)?;
        }
        match req.end_date {
            Some(Some(end_raw)) => {
                event.end_date = logic::parse_date_field("end_date", &end_raw)?;
            }
            Some(None) => {
                event.end_date = event.start_date;
            }
            None => {}
        }
        logic::validate_date_order(event.start_date, event.end_date)?;

        event.updated_at = self.clock.now_utc();
        self.repo.upsert_life_event(uid, &event).await?;
        Ok(LifeEventResponse::from(&event))
    }

    /// Soft-deletes a life event by setting `active = false`.
    ///
    /// # Errors
    /// Returns [`ReadinessError::NotFound`] if missing/already inactive or storage error.
    pub async fn delete_life_event(
        &self,
        uid: &UserId,
        raw_event_id: &str,
    ) -> Result<(), ReadinessError> {
        let mut event = self.require_active_event(uid, raw_event_id).await?;
        event.active = false;
        event.updated_at = self.clock.now_utc();
        self.repo.upsert_life_event(uid, &event).await?;
        Ok(())
    }

    async fn require_active_event(
        &self,
        uid: &UserId,
        raw_event_id: &str,
    ) -> Result<LifeEvent, ReadinessError> {
        let event_id = LifeEventId::new(raw_event_id)
            .map_err(|_| ReadinessError::NotFound("Life event not found.".to_owned()))?;
        let found = self.repo.get_life_event(uid, &event_id).await?;
        match found {
            Some(event) if event.active => Ok(event),
            _ => Err(ReadinessError::NotFound("Life event not found.".to_owned())),
        }
    }

    async fn compute_overview_for_date(
        &self,
        uid: &UserId,
        target_date: NaiveDate,
    ) -> Result<ReadinessOverviewResponse, ReadinessError> {
        let fetch_start = target_date - Duration::days(logic::BASELINE_WARMUP_DAYS);
        let wellness = self
            .telemetry
            .list_wellness(uid, fetch_start, target_date)
            .await?;
        self.compute_overview_with_wellness(uid, target_date, wellness)
            .await
    }

    async fn compute_overview_with_wellness(
        &self,
        uid: &UserId,
        target_date: NaiveDate,
        wellness: Vec<switchback_domain::DailyWellness>,
    ) -> Result<ReadinessOverviewResponse, ReadinessError> {
        let fetch_start = target_date - Duration::days(logic::BASELINE_WARMUP_DAYS);
        let sensitivity = self.telemetry.get_recovery_sensitivity(uid).await?;
        let activities = self
            .telemetry
            .list_activities(uid, fetch_start, target_date)
            .await?;
        let active_events = self
            .repo
            .list_life_events(uid, Some(target_date), Some(target_date), true)
            .await?;
        let pending_proposal_count = self.telemetry.count_pending_proposals(uid).await?;

        let load_points = logic::build_daily_load_points(&wellness, &activities);
        let load_series = compute_load_series(&load_points);
        let load_metrics = load_series
            .iter()
            .find(|m| m.date == target_date)
            .or_else(|| load_series.iter().rfind(|m| m.date <= target_date));

        let eval = evaluate_readiness(&ReadinessInput {
            as_of_date: target_date,
            wellness_history: &wellness,
            load_metrics,
            target_sleep_sec: DEFAULT_TARGET_SLEEP_SEC,
            sensitivity,
            strength_load_7d: logic::compute_strength_load_7d(&activities, target_date),
        });

        Ok(logic::build_overview_response(
            &eval,
            load_metrics,
            &active_events,
            pending_proposal_count,
            self.clock.now_utc(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::readiness::mock_repo::MockReadinessRepo;
    use crate::features::readiness::repo::{EmptyReadinessTelemetryPort, NoopTriagePort};
    use async_trait::async_trait;
    use chrono::{TimeZone, Utc};
    use switchback_domain::{FixedClock, ProposalId};

    struct StubTriagePort(ProposalId);

    #[async_trait]
    impl ReadinessTriagePort for StubTriagePort {
        async fn evaluate_life_event(
            &self,
            _uid: &UserId,
            _event: &LifeEvent,
            _overview: &ReadinessOverviewResponse,
        ) -> Result<Option<ProposalId>, ReadinessError> {
            Ok(Some(self.0.clone()))
        }
    }

    #[tokio::test]
    async fn test_life_event_crud_and_soft_delete_and_triage_port() {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
        let uid = UserId::new("athlete-1").unwrap();
        let other = UserId::new("athlete-2").unwrap();
        let prop_id = ProposalId::new("prop-travel-1").unwrap();
        let service = ReadinessService::new(
            Arc::new(MockReadinessRepo::new()),
            Arc::new(EmptyReadinessTelemetryPort),
            Arc::new(StubTriagePort(prop_id.clone())),
            Arc::new(FixedClock::new(now)),
        );

        let created = service
            .create_life_event(
                &uid,
                CreateLifeEventRequest {
                    kind: "travel".to_owned(),
                    title: "Flight to Denver".to_owned(),
                    start_date: "2026-12-31".to_owned(),
                    end_date: None,
                    severity: "moderate".to_owned(),
                    notes: Some("Red-eye".to_owned()),
                    evaluate_proposals: true,
                },
            )
            .await
            .unwrap();
        assert_eq!(created.event.end_date, created.event.start_date);
        assert_eq!(created.proposal_id.as_deref(), Some("prop-travel-1"));

        // Tenant isolation: another user gets 404.
        assert!(matches!(
            service
                .get_life_event(&other, &created.event.event_id)
                .await,
            Err(ReadinessError::NotFound(_))
        ));

        // Patch updates severity and end_date.
        let updated = service
            .update_life_event(
                &uid,
                &created.event.event_id,
                UpdateLifeEventRequest {
                    severity: Some("high".to_owned()),
                    end_date: Some(Some("2027-01-02".to_owned())),
                    ..UpdateLifeEventRequest::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(updated.severity, "high");
        assert_eq!(
            updated.end_date,
            NaiveDate::from_ymd_opt(2027, 1, 2).unwrap()
        );

        // Soft delete hides record from get and active list.
        service
            .delete_life_event(&uid, &created.event.event_id)
            .await
            .unwrap();
        assert!(matches!(
            service.get_life_event(&uid, &created.event.event_id).await,
            Err(ReadinessError::NotFound(_))
        ));
        let active_list = service
            .list_life_events(
                &uid,
                &ListLifeEventsQuery {
                    active_only: Some(true),
                    ..ListLifeEventsQuery::default()
                },
            )
            .await
            .unwrap();
        assert!(active_list.items.is_empty());

        // Noop triage port returns None.
        let svc_noop = ReadinessService::new(
            Arc::new(MockReadinessRepo::new()),
            Arc::new(EmptyReadinessTelemetryPort),
            Arc::new(NoopTriagePort),
            Arc::new(FixedClock::new(now)),
        );
        let no_prop = svc_noop
            .create_life_event(
                &uid,
                CreateLifeEventRequest {
                    kind: "note".to_owned(),
                    title: "Mild soreness".to_owned(),
                    start_date: "2026-12-31".to_owned(),
                    end_date: None,
                    severity: "low".to_owned(),
                    notes: None,
                    evaluate_proposals: true,
                },
            )
            .await
            .unwrap();
        assert!(no_prop.proposal_id.is_none());
    }

    #[tokio::test]
    async fn test_list_life_events_defaults_to_active_only_after_soft_delete() {
        let now = Utc.with_ymd_and_hms(2027, 1, 2, 8, 0, 0).unwrap();
        let uid = UserId::new("athlete-soft-delete").unwrap();
        let service = ReadinessService::new(
            Arc::new(MockReadinessRepo::new()),
            Arc::new(EmptyReadinessTelemetryPort),
            Arc::new(NoopTriagePort),
            Arc::new(FixedClock::new(now)),
        );

        let created = service
            .create_life_event(
                &uid,
                CreateLifeEventRequest {
                    kind: "travel".to_owned(),
                    title: "Red-eye flight".to_owned(),
                    start_date: "2027-01-02".to_owned(),
                    end_date: None,
                    severity: "moderate".to_owned(),
                    notes: None,
                    evaluate_proposals: false,
                },
            )
            .await
            .unwrap();

        service
            .delete_life_event(&uid, &created.event.event_id)
            .await
            .unwrap();

        let default_list = service
            .list_life_events(&uid, &ListLifeEventsQuery::default())
            .await
            .unwrap();
        assert!(default_list.items.is_empty());

        let audit_list = service
            .list_life_events(
                &uid,
                &ListLifeEventsQuery {
                    active_only: Some(false),
                    ..ListLifeEventsQuery::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(audit_list.items.len(), 1);
    }

    struct StubWellnessTelemetryPort {
        wellness: Vec<switchback_domain::DailyWellness>,
    }

    #[async_trait]
    impl ReadinessTelemetryPort for StubWellnessTelemetryPort {
        async fn get_user_timezone(&self, _uid: &UserId) -> Result<chrono_tz::Tz, ReadinessError> {
            Ok(chrono_tz::Tz::UTC)
        }
        async fn get_recovery_sensitivity(
            &self,
            _uid: &UserId,
        ) -> Result<switchback_domain::RecoverySensitivity, ReadinessError> {
            Ok(switchback_domain::RecoverySensitivity::Balanced)
        }
        async fn list_wellness(
            &self,
            _uid: &UserId,
            start: NaiveDate,
            end: NaiveDate,
        ) -> Result<Vec<switchback_domain::DailyWellness>, ReadinessError> {
            Ok(self
                .wellness
                .iter()
                .filter(|d| d.date >= start && d.date <= end)
                .cloned()
                .collect())
        }
        async fn list_activities(
            &self,
            _uid: &UserId,
            _start: NaiveDate,
            _end: NaiveDate,
        ) -> Result<Vec<switchback_domain::Activity>, ReadinessError> {
            Ok(Vec::new())
        }
        async fn count_pending_proposals(&self, _uid: &UserId) -> Result<i64, ReadinessError> {
            Ok(0)
        }
    }

    #[tokio::test]
    async fn test_get_overview_falls_back_to_latest_synced_day_when_date_omitted() {
        let now = Utc.with_ymd_and_hms(2027, 1, 2, 6, 32, 0).unwrap();
        let today = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let yesterday = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let uid = UserId::new("athlete-1").unwrap();

        let yesterday_doc = switchback_domain::DailyWellness {
            date: yesterday,
            sleep: Some(switchback_domain::SleepSummary {
                duration_sec: Some(27_000),
                deep_sec: Some(5_400),
                light_sec: Some(16_200),
                rem_sec: Some(5_400),
                awake_sec: Some(600),
                score: Some(82),
                efficiency_pct: Some(92.0),
                start_at: None,
                end_at: None,
            }),
            hrv: Some(switchback_domain::HrvSummary {
                weekly_avg_ms: Some(56.0),
                last_night_avg_ms: Some(58.0),
                last_night_5min_high_ms: Some(74.0),
                baseline_low_ms: Some(48.0),
                baseline_high_ms: Some(64.0),
                status: switchback_domain::HrvStatus::Balanced,
            }),
            rhr_bpm: Some(51),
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
        // Steps-only doc for today has NO core physiological readings.
        let empty_today_doc = switchback_domain::DailyWellness {
            date: today,
            sleep: None,
            hrv: None,
            rhr_bpm: None,
            body_battery: None,
            stress: None,
            spo2: None,
            weight_kg: None,
            steps: Some(400),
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

        let service = ReadinessService::new(
            Arc::new(MockReadinessRepo::new()),
            Arc::new(StubWellnessTelemetryPort {
                wellness: vec![yesterday_doc, empty_today_doc],
            }),
            Arc::new(NoopTriagePort),
            Arc::new(FixedClock::new(now)),
        );

        let fallback = service
            .get_overview(&uid, &OverviewQuery::default())
            .await
            .unwrap();
        assert_eq!(fallback.date, yesterday);
        assert_eq!(fallback.signals.hrv_ms, Some(58.0));
        assert_eq!(fallback.signals.resting_hr_bpm, Some(51));
        assert_eq!(fallback.signals.sleep_duration_min, Some(450));

        let explicit_today = service
            .get_overview(
                &uid,
                &OverviewQuery {
                    date: Some("2027-01-02".to_owned()),
                },
            )
            .await
            .unwrap();
        assert_eq!(explicit_today.date, today);
        assert_eq!(explicit_today.signals.hrv_ms, None);
        assert_eq!(explicit_today.signals.resting_hr_bpm, None);
        assert_eq!(explicit_today.signals.sleep_duration_min, None);
    }
}
