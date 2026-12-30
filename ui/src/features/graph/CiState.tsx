import { useTranslation } from 'react-i18next';
import type { CommitCi } from '../../bindings/CommitCi';
import { Badge, type Tone } from '../../components/Badge';

const TONES: Record<CommitCi, Tone> = {
  passing: 'ok',
  failing: 'danger',
  running: 'running',
  inconclusive: 'neutral',
  noRuns: 'neutral',
};

/** El estado de las comprobaciones de un commit, con icono y texto. */
export function CiState({ status }: { status: CommitCi }) {
  const { t } = useTranslation();
  return <Badge tone={TONES[status]}>{t(`ci.graph.state.${status}`)}</Badge>;
}
