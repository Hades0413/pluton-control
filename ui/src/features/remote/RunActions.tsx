/** Relanzar o cancelar una ejecución de Actions. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { RemoteAction } from '../../bindings/RemoteAction';
import type { RunDetail } from '../../bindings/RunDetail';
import { Button } from '../../components/Button';
import { runTone } from '../ci/status';
import { Confirm } from './Confirm';
import { Limits } from './Limits';
import { mayWrite, useAct, usePowers } from './remote';
import styles from './Remote.module.css';

type Asking = 'failed' | 'all' | 'cancel';

/** `onDone`: la ejecución vuelve a moverse y hay que mirarla otra vez. */
export function RunActions({ detail, onDone }: { detail: RunDetail; onDone: () => void }) {
  const { t } = useTranslation();
  const { repo, run } = detail;
  const powers = usePowers(repo.id).data;
  const { act, sending, failure } = useAct(repo.id);
  const [asking, setAsking] = useState<Asking | null>(null);
  const [done, setDone] = useState<'rerun' | 'cancel' | null>(null);
  if (!powers) {
    return null;
  }
  const may = mayWrite(powers) && powers.push;
  const ended = run.status.state === 'completed';
  const options: readonly Asking[] = !ended
    ? ['cancel']
    : runTone(run.status) === 'danger'
      ? ['failed', 'all']
      : ['all'];
  const action = (kind: Asking): RemoteAction =>
    kind === 'cancel'
      ? { kind: 'cancel', runId: run.id }
      : { kind: 'rerun', runId: run.id, onlyFailed: kind === 'failed' };
  return (
    <div className={styles['box']}>
      <div className={styles['buttons']} role="group" aria-label={t('remote.label')}>
        {options.map((each) => (
          <Button key={each} disabled={!may} onClick={() => setAsking(each)}>
            {t(`remote.run.${each}.open`)}
          </Button>
        ))}
      </div>
      <Limits powers={powers} />
      <p className={styles['done']} role="status">
        {done && t(`remote.done.${done}`)}
      </p>
      {asking && (
        <Confirm
          title={t(`remote.run.${asking}.title`)}
          go={t(`remote.run.${asking}.go`)}
          danger={asking === 'cancel'}
          sending={sending}
          failure={failure}
          onGo={() =>
            void act(action(asking)).then((sent) => {
              if (sent) {
                setAsking(null);
                setDone(asking === 'cancel' ? 'cancel' : 'rerun');
                onDone();
              }
            })
          }
          onClose={() => setAsking(null)}
        >
          <p>{t(`remote.run.${asking}.body`, { workflow: run.workflow, branch: run.branch })}</p>
        </Confirm>
      )}
    </div>
  );
}
