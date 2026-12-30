/**
 * Una mezcla, un rebase o unos conflictos a medias: qué pasa, archivo por archivo con qué quedarse, y cómo acabar. En un
 * rebase los lados de git van al revés, así que cada operación tiene sus propios nombres.
 */
import { useId } from 'react';
import { useTranslation } from 'react-i18next';
import { Icon } from '../../components/Icon';
import { Explain } from '../help/Help';
import { ActionButton } from './Action';
import { useGit } from './context';
import styles from './Git.module.css';

export function Operation() {
  const { t } = useTranslation();
  const { state, running, act, openFile } = useGit();
  const title = useId();
  const { operation, conflicts, repo } = state;
  if (operation === null && conflicts.length === 0) {
    return null;
  }
  const kind = operation ?? 'conflicts';
  const branch = repo.branch ?? t('git.commit.thisBranch');
  const blocked = running !== null;
  return (
    <section className={styles['operation']} aria-labelledby={title}>
      <div className={styles['operationText']}>
        <h2 id={title}>
          <Icon tone="warning" />
          {t(`git.op.${kind}.title`)}
        </h2>
        <p>{t(`git.op.${kind}.about`, { branch })}</p>
        <p className={styles['muted']}>
          {conflicts.length > 0 ? t(`git.op.${kind}.legend`, { branch }) : t('git.op.solved')}
        </p>
      </div>
      {conflicts.length > 0 && <p className={styles['muted']}>{t('git.op.overwrites')}</p>}
      {conflicts.length > 0 && (
        <ul className={styles['conflicts']}>
          {conflicts.map(({ path }) => (
            <li key={path}>
              <button
                type="button"
                className={styles['path']}
                onClick={() => openFile({ path, source: 'unstaged' })}
              >
                {path}
              </button>
              <span
                className={styles['sides']}
                role="group"
                aria-label={t('git.op.sides', { path })}
              >
                {(['current', 'incoming', 'asIs'] as const).map((side) => (
                  <ActionButton
                    key={side}
                    blocked={blocked}
                    onClick={() => void act({ kind: 'resolveConflict', path, side })}
                  >
                    {side === 'asIs' ? t('git.op.fixed') : t(`git.op.${kind}.${side}`, { branch })}
                  </ActionButton>
                ))}
              </span>
            </li>
          ))}
        </ul>
      )}
      {operation !== null && (
        <div className={styles['fixes']}>
          <ActionButton
            variant="primary"
            blocked={blocked || conflicts.length > 0}
            busy={running === 'continueOperation'}
            onClick={() => void act({ kind: 'continueOperation' })}
          >
            {t('git.op.continue')}
          </ActionButton>
          <ActionButton
            blocked={blocked}
            busy={running === 'abortOperation'}
            onClick={() => void act({ kind: 'abortOperation' })}
          >
            {t('git.op.abort')}
          </ActionButton>
          {conflicts.length > 0 && (
            <span className={styles['muted']}>{t('git.op.left', { count: conflicts.length })}</span>
          )}
          <Explain term="conflict" />
        </div>
      )}
    </section>
  );
}
