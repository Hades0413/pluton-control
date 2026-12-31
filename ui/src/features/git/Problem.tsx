/** Un problema de git dicho claro: qué ha pasado, qué hacer, el botón que lo arregla y, plegado, lo que dijo git. */
import { useTranslation } from 'react-i18next';
import states from '../../components/States.module.css';
import type { TransportErrorCode } from '../../transport/transport';
import { Button } from '../../components/Button';
import { Icon } from '../../components/Icon';
import styles from './Git.module.css';
import type { Failure } from './problems';

export function ProblemText({ failure }: { failure: Pick<Failure, 'problem' | 'output'> }) {
  const { t } = useTranslation();
  return (
    <>
      <p className={styles['problemTitle']}>
        <Icon tone={failure.problem === 'cancelled' ? 'neutral' : 'danger'} />
        {t(`git.problem.${failure.problem}.title`)}
      </p>
      <p>{t(`git.problem.${failure.problem}.todo`)}</p>
      {/* Con secretos o ignorados, lo que dice son los archivos: se enseñan como lista. */}
      {failure.output && !['secrets', 'ignoredFiles'].includes(failure.problem) && (
        <details className={styles['said']}>
          <summary>{t('git.problem.said')}</summary>
          <pre tabIndex={0}>{failure.output}</pre>
        </details>
      )}
    </>
  );
}

/** Los códigos que comparte con GitHub dicen aquí otra cosa. */
const OWN_ERRORS = ['notFound', 'invalidId', 'sourceUnavailable', 'stateNotSaved'] as const;

export function GitError({ code, onRetry }: { code: TransportErrorCode; onRetry?: () => void }) {
  const { t } = useTranslation();
  const own = OWN_ERRORS.find((each) => each === code);
  return (
    <div className={states['error']} role="alert">
      <p>{own ? t(`git.error.${own}`) : t(`errors.${code}`)}</p>
      {onRetry && <Button onClick={onRetry}>{t('state.retry')}</Button>}
    </div>
  );
}
