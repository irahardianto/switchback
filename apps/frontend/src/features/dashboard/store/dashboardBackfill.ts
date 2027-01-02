import { ref } from 'vue';
import type { Ref } from 'vue';
import type { DashboardApi } from '../api';
import { runBackfillLoop } from '../backfillRunner';
import type {
  BackfillProgressUpdate,
  BackfillRetryReason,
  BackfillRunnerPhase,
} from '../backfillRunner';
import type { BackfillHorizon, BackfillState, HistoryCoverage, SyncStatusResponse } from '../types';

/** Reactive snapshot of browser-side historical backfill execution state. */
export interface BackfillRunSnapshot {
  readonly phase: BackfillRunnerPhase;
  readonly currentChunkLabel: string;
  readonly retryAfterSecs: number;
  readonly retryReason: BackfillRetryReason | null;
  readonly errorMessage: string | null;
  readonly failedChunkLabel: string | null;
  readonly failedChunkNumber: number | null;
  readonly completionDismissed: boolean;
}

/** Reactive refs owned by the backfill controller inside `useDashboardStore`. */
export interface DashboardBackfillState {
  readonly historyCoverage: Ref<HistoryCoverage | null>;
  readonly loadingCoverage: Ref<boolean>;
  readonly mutatingBackfill: Ref<boolean>;
  readonly backfillRunState: Ref<BackfillRunSnapshot>;
  readonly backfillError: Ref<string | null>;
}

const IDLE_RUN_STATE: BackfillRunSnapshot = {
  phase: 'idle',
  currentChunkLabel: '',
  retryAfterSecs: 0,
  retryReason: null,
  errorMessage: null,
  failedChunkLabel: null,
  failedChunkNumber: null,
  completionDismissed: false,
};

/** Allocates default reactive refs for historical backfill state. */
export function createDashboardBackfillState(): DashboardBackfillState {
  return {
    historyCoverage: ref<HistoryCoverage | null>(null),
    loadingCoverage: ref(false),
    mutatingBackfill: ref(false),
    backfillRunState: ref<BackfillRunSnapshot>({ ...IDLE_RUN_STATE }),
    backfillError: ref<string | null>(null),
  };
}

function applyProgressToState(state: DashboardBackfillState, update: BackfillProgressUpdate): void {
  state.backfillRunState.value = {
    phase: update.phase,
    currentChunkLabel: update.chunkLabel,
    retryAfterSecs: update.retryAfterSecs,
    retryReason: update.retryReason,
    errorMessage: update.errorMessage,
    failedChunkLabel: update.failedChunkLabel,
    failedChunkNumber: update.failedChunkNumber,
    completionDismissed: false,
  };
}

function formatError(err: unknown, fallback: string): string {
  return err instanceof Error ? err.message : fallback;
}

/** Coordinates backfill API mutations, coverage refreshes, and cancellable chunk chaining. */
export class DashboardBackfillController {
  private abortController: AbortController | null = null;

  constructor(
    private readonly api: DashboardApi,
    private readonly state: DashboardBackfillState,
    private readonly syncStatus: Ref<SyncStatusResponse | null>,
  ) {}

  stopLocalRunner(): void {
    if (this.abortController) {
      this.abortController.abort();
      this.abortController = null;
    }
  }

  dismissCompletion(): void {
    this.state.backfillRunState.value = {
      ...this.state.backfillRunState.value,
      completionDismissed: true,
    };
  }

  async loadHistoryCoverage(): Promise<void> {
    this.state.loadingCoverage.value = true;
    try {
      this.state.historyCoverage.value = await this.api.getHistoryCoverage();
    } catch (err: unknown) {
      // Coverage is advisory; log failure and keep existing snapshot without breaking dashboard load.
      console.error('[dashboardBackfill] Failed to refresh history coverage', err);
    } finally {
      this.state.loadingCoverage.value = false;
    }
  }

  private applyServerBackfill(next: BackfillState): void {
    if (this.syncStatus.value) {
      this.syncStatus.value = { ...this.syncStatus.value, backfill: next };
    }
  }

  private async launchRunner(initialState: BackfillState): Promise<void> {
    this.stopLocalRunner();
    const controller = new AbortController();
    this.abortController = controller;
    await runBackfillLoop({
      api: this.api,
      initialState,
      signal: controller.signal,
      onProgress: (update) => {
        applyProgressToState(this.state, update);
      },
      onChunkCompleted: async () => {
        // Fetch fresh status directly so failures throw instead of returning stale cursor state.
        const [freshStatus] = await Promise.all([
          this.api.getSyncStatus(),
          this.loadHistoryCoverage(),
        ]);
        this.syncStatus.value = freshStatus;
        return freshStatus.backfill ?? null;
      },
    });
    if (this.abortController === controller) {
      this.abortController = null;
    }
  }

  async startBackfill(horizonDays: BackfillHorizon, backgroundAssist?: boolean): Promise<void> {
    this.state.mutatingBackfill.value = true;
    this.state.backfillError.value = null;
    let configured: BackfillState;
    try {
      configured = await this.api.configureBackfill({
        horizon_days: horizonDays,
        ...(backgroundAssist !== undefined ? { background_assist: backgroundAssist } : {}),
      });
      this.applyServerBackfill(configured);
    } catch (err: unknown) {
      this.state.backfillError.value = formatError(err, 'Unable to start historical import.');
      throw err;
    } finally {
      this.state.mutatingBackfill.value = false;
    }

    if (configured.status === 'in_progress') {
      void this.launchRunner(configured);
    } else if (configured.status === 'completed') {
      this.state.backfillRunState.value = { ...IDLE_RUN_STATE, phase: 'completed' };
    } else {
      this.state.backfillRunState.value = { ...IDLE_RUN_STATE };
    }
  }

  async pauseBackfill(): Promise<void> {
    this.stopLocalRunner();
    this.state.mutatingBackfill.value = true;
    this.state.backfillError.value = null;
    try {
      const updated = await this.api.updateBackfill({ action: 'pause' });
      this.applyServerBackfill(updated);
      this.state.backfillRunState.value = {
        ...this.state.backfillRunState.value,
        phase: 'paused',
        retryAfterSecs: 0,
        retryReason: null,
        errorMessage: null,
      };
    } catch (err: unknown) {
      this.state.backfillError.value = formatError(err, 'Unable to pause import.');
      throw err;
    } finally {
      this.state.mutatingBackfill.value = false;
    }
  }

  async resumeBackfill(): Promise<void> {
    this.state.mutatingBackfill.value = true;
    this.state.backfillError.value = null;
    let updated: BackfillState;
    try {
      updated = await this.api.updateBackfill({ action: 'resume' });
      this.applyServerBackfill(updated);
    } catch (err: unknown) {
      this.state.backfillError.value = formatError(err, 'Unable to resume import.');
      throw err;
    } finally {
      this.state.mutatingBackfill.value = false;
    }

    if (updated.status === 'in_progress') {
      void this.launchRunner(updated);
    }
  }

  async retryFailedChunk(): Promise<void> {
    const current = this.syncStatus.value?.backfill;
    if (!current) return;
    if (current.status === 'paused') {
      await this.resumeBackfill();
      return;
    }
    if (current.status === 'in_progress') {
      void this.launchRunner(current);
    }
  }

  async cancelBackfill(): Promise<void> {
    this.stopLocalRunner();
    this.state.mutatingBackfill.value = true;
    this.state.backfillError.value = null;
    try {
      const updated = await this.api.updateBackfill({ action: 'cancel' });
      this.applyServerBackfill(updated);
      this.state.backfillRunState.value = { ...IDLE_RUN_STATE, phase: 'cancelled' };
    } catch (err: unknown) {
      this.state.backfillError.value = formatError(err, 'Unable to stop import.');
      throw err;
    } finally {
      this.state.mutatingBackfill.value = false;
    }
  }

  async setBackgroundAssist(enabled: boolean): Promise<void> {
    this.state.mutatingBackfill.value = true;
    this.state.backfillError.value = null;
    try {
      const updated = await this.api.updateBackfill({ background_assist: enabled });
      this.applyServerBackfill(updated);
    } catch (err: unknown) {
      this.state.backfillError.value = formatError(err, 'Unable to update background setting.');
      throw err;
    } finally {
      this.state.mutatingBackfill.value = false;
    }
  }
}
