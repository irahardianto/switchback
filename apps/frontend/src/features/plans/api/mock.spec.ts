import { describe, expect, it } from 'vitest';
import { ApiProblemError } from '@/lib/apiClient';
import { createMockPlansApi } from './mock';

describe('createMockPlansApi', () => {
  it('should filter plans by status and kind and reject unknown plan IDs with 404', async () => {
    const api = createMockPlansApi();

    const activeDateBound = await api.listPlans({ status: 'active', kind: 'date_bound' });
    expect(activeDateBound.items.length).toBeGreaterThanOrEqual(1);
    expect(activeDateBound.items.every((p) => p.kind === 'date_bound')).toBe(true);

    const paused = await api.listPlans({ status: 'paused' });
    expect(paused.items).toHaveLength(0);

    await expect(api.getPlan('missing')).rejects.toBeInstanceOf(ApiProblemError);
    await expect(api.updatePlan('missing', { title: 'Nope' })).rejects.toBeInstanceOf(
      ApiProblemError,
    );
    await expect(api.updatePlanPriority('missing', 'primary')).rejects.toBeInstanceOf(
      ApiProblemError,
    );
    await expect(api.deletePlan('missing')).rejects.toBeInstanceOf(ApiProblemError);
    await expect(api.getPlanBenchmarks('missing')).rejects.toBeInstanceOf(ApiProblemError);
    await expect(api.updateSession('missing', 'sess-1', { title: 'Nope' })).rejects.toBeInstanceOf(
      ApiProblemError,
    );
  });

  it('should demote competing primary plans on create, update, and priority promotion', async () => {
    const api = createMockPlansApi();
    const initial = await api.listPlans();
    const originalPrimary = initial.items.find((p) => p.priority === 'primary');
    if (!originalPrimary) throw new Error('Expected initial primary plan');

    const created = await api.createPlan({
      title: 'Fall Marathon Build',
      kind: 'date_bound',
      priority: 'primary',
      sports: ['running'],
      start_date: '2026-12-01',
      target_date: '2027-10-10',
      weekly_target_hours: 7,
      weekly_target_load: 380,
      goal_metric: {
        metric_type: 'race_goal',
        distance_label: 'Marathon',
        target_value: 12000,
        unit: 'sec',
      },
      notes: 'Protect long run',
    });
    expect(created.priority).toBe('primary');

    const afterCreate = await api.getPlan(originalPrimary.plan_id);
    expect(afterCreate.priority).toBe('supporting');

    // Update all patchable fields and restore primary on original plan.
    const updated = await api.updatePlan(originalPrimary.plan_id, {
      title: 'Spring HM Revised',
      priority: 'primary',
      status: 'active',
      target_date: '2027-04-25',
      goal_metric: null,
      weekly_target_hours: 6.5,
      weekly_target_load: 340,
      notes: 'Updated note',
    });
    expect(updated.title).toBe('Spring HM Revised');
    expect(updated.goal_metric).toBeNull();
    expect((await api.getPlan(created.plan_id)).priority).toBe('supporting');

    // Demote without promoting another plan.
    const demoted = await api.updatePlanPriority(originalPrimary.plan_id, 'supporting');
    expect(demoted.priority).toBe('supporting');
  });

  it('should update session fields and reject unknown session IDs', async () => {
    const api = createMockPlansApi();
    const detail = await api.getPlan((await api.listPlans()).items[0]?.plan_id ?? '');
    const session = detail.sessions[0];
    if (!session) throw new Error('Expected seeded session');

    await expect(
      api.updateSession(detail.plan_id, 'missing-session', { title: 'Nope' }),
    ).rejects.toBeInstanceOf(ApiProblemError);

    const updated = await api.updateSession(detail.plan_id, session.session_id, {
      date: session.date,
      title: 'Adjusted Easy Run',
      intensity: 'easy',
      planned_duration_min: 40,
      planned_load: 30,
      status: 'modified',
      description: 'Shortened for recovery',
    });
    expect(updated.title).toBe('Adjusted Easy Run');
    expect(updated.status).toBe('modified');
    expect(updated.planned_load).toBe(30);

    const schedule = await api.getSchedule({ start_date: '2026-12-28', end_date: '2027-01-03' });
    expect(schedule.start_date).toBe('2026-12-28');
  });
});
