import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { Assistant } from '../../bindings/Assistant';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import { Select } from '../../components/Select';
import styles from './Assistant.module.css';
import { isActive } from './chat';
import { Announce, Exchange } from './Exchange';
import { useChat } from './useChat';

export interface LogStep {
  jobId: string;
  step: number;
  name: string;
}

export interface AskProps {
  subject:
    | { kind: 'dependencyAlert' | 'secret' | 'pullRequest'; repoId: string; number: number }
    | { kind: 'ci'; repoId: string; runId: string };
  /** Los pasos fallidos cuyo registro se puede incluir. */
  logSteps?: readonly LogStep[];
}

export function AskAbout({
  subject,
  logSteps = [],
  assistant,
}: AskProps & { assistant: Assistant }) {
  const { t } = useTranslation();
  const [chat, turns] = useChat();
  const [withLog, setWithLog] = useState(false);
  const [chosen, setChosen] = useState('0');
  const scope = `${subject.kind}:${subject.repoId}:${'runId' in subject ? subject.runId : subject.number}`;
  const turn = turns.findLast((each) => each.scope === scope);
  const busy = turn !== undefined && isActive(turn);

  useEffect(() => () => chat.leave(scope), [chat, scope]);

  const log = withLog ? (logSteps[Number(chosen)] ?? logSteps[0]) : undefined;
  const ask = (inspect: boolean) => {
    if (busy) {
      return;
    }
    void chat.ask({
      scope,
      subject:
        subject.kind === 'ci'
          ? { ...subject, log: log ? { jobId: log.jobId, step: log.step } : null }
          : subject,
      question: null,
      origin: assistant.origin,
      // Con el registro dentro se mira siempre antes de enviar.
      inspect: inspect || log !== undefined,
    });
  };

  return (
    <section className={styles['ask']} aria-label={t('assistant.title')}>
      {logSteps.length > 0 && (
        <div className={styles['stack']}>
          <Checkbox label={t('assistant.ask.log')} checked={withLog} onChange={setWithLog} />
          {withLog && (
            <>
              {logSteps.length > 1 && (
                <Select
                  label={t('assistant.ask.logStep')}
                  value={chosen}
                  options={logSteps.map((step, index) => [String(index), step.name] as const)}
                  onChange={setChosen}
                />
              )}
              <p className={styles['warning']}>{t('assistant.ask.logWarning')}</p>
            </>
          )}
        </div>
      )}
      <div className={styles['actions']}>
        <Button variant="primary" aria-disabled={busy || undefined} onClick={() => ask(false)}>
          {t('assistant.ask.explain')}
        </Button>
        <Button aria-disabled={busy || undefined} onClick={() => ask(true)}>
          {t('assistant.ask.inspect')}
        </Button>
      </div>
      <Announce turn={turn} />
      {turn && <Exchange turn={turn} />}
    </section>
  );
}
