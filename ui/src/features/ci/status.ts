import type { Conclusion } from '../../bindings/Conclusion';
import type { DeploymentState } from '../../bindings/DeploymentState';
import type { RunStatus } from '../../bindings/RunStatus';
import type { Tone } from '../../components/Badge';

const CONCLUSIONS: Record<Conclusion, Tone> = {
  success: 'ok',
  failure: 'danger',
  cancelled: 'neutral',
  skipped: 'neutral',
  neutral: 'neutral',
  timedOut: 'danger',
  actionRequired: 'warning',
  startupFailure: 'danger',
  stale: 'neutral',
};

export function runTone(status: RunStatus): Tone {
  switch (status.state) {
    case 'completed':
      return CONCLUSIONS[status.conclusion];
    case 'inProgress':
      return 'running';
    case 'waiting':
      return 'warning';
    case 'queued':
      return 'neutral';
  }
}

export function runLabel(status: RunStatus) {
  return status.state === 'completed'
    ? (`conclusion.${status.conclusion}` as const)
    : (`runStatus.${status.state}` as const);
}

export const DEPLOYMENT_TONES: Record<DeploymentState, Tone> = {
  pending: 'neutral',
  queued: 'neutral',
  inProgress: 'running',
  success: 'ok',
  failure: 'danger',
  error: 'danger',
  inactive: 'neutral',
};
