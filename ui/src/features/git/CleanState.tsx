/** Sin nada que guardar: en qué rama se está, el último commit y lo que queda por subir o bajar. */
import { useTranslation } from 'react-i18next';
import { ActionButton } from './Action';
import styles from './CleanState.module.css';
import { useGit } from './context';
import { GitIcon } from './GitIcon';
import { usePull } from './tools/usePull';

export function CleanState({ onAmend }: { onAmend: () => void }) {
  const { t } = useTranslation();
  const { state, running, act, openCommit } = useGit();
  const pull = usePull();
  const { repo, head, lastMessage, upstream, remotes, branches } = state;
  const blocked = running !== null;
  const unpublished = remotes.length > 0 && upstream === null && branches.some((b) => b.current);
  const push = () => void act({ kind: 'push', replace: false, anyKey: false, allowSecrets: false });
  const [subject] = (lastMessage ?? '').split('\n');

  return (
    <div className={styles['clean']}>
      <div className={styles['top']}>
        <span className={styles['mark']}>
          <GitIcon name="check" />
        </span>
        <h3>{t('git.clean.title')}</h3>
        <p>
          {repo.branch === null
            ? t('git.clean.detached')
            : t('git.clean.on', { branch: repo.branch })}
        </p>
      </div>
      {head === null ? (
        <p className={styles['muted']}>{t('git.clean.empty')}</p>
      ) : (
        <button type="button" className={styles['last']} onClick={() => openCommit(head)}>
          <span className={styles['muted']}>{t('git.clean.last')}</span>
          <span className={styles['subject']}>{subject || t('git.clean.lastOpen')}</span>
          <code className={styles['muted']}>{head.slice(0, 7)}</code>
        </button>
      )}
      <ul className={styles['pending']}>
        {remotes.length === 0 ? (
          <li>
            <p>{t('git.clean.noRemote')}</p>
          </li>
        ) : unpublished ? (
          <li>
            <p>{t('git.clean.publish')}</p>
            <ActionButton
              variant="primary"
              blocked={blocked}
              busy={running === 'push'}
              onClick={push}
            >
              <GitIcon name="push" />
              {t('git.clean.publishGo')}
            </ActionButton>
          </li>
        ) : (
          <>
            {repo.behind > 0 && (
              <li>
                <p>{t('git.clean.behind', { count: repo.behind })}</p>
                <ActionButton
                  variant={repo.ahead > 0 ? 'secondary' : 'primary'}
                  blocked={blocked}
                  busy={running === 'pull'}
                  onClick={() => pull('fastForward')}
                >
                  <GitIcon name="pull" />
                  {t('git.clean.pull', { count: repo.behind })}
                </ActionButton>
              </li>
            )}
            {repo.ahead > 0 && (
              <li>
                <p>{t('git.clean.ahead', { count: repo.ahead })}</p>
                <ActionButton
                  variant="primary"
                  blocked={blocked}
                  busy={running === 'push'}
                  onClick={push}
                >
                  <GitIcon name="push" />
                  {t('git.clean.push', { count: repo.ahead })}
                </ActionButton>
              </li>
            )}
            {repo.ahead === 0 && repo.behind === 0 && (
              <li>
                <p className={styles['muted']}>{t('git.clean.synced')}</p>
              </li>
            )}
          </>
        )}
      </ul>
      {head !== null && (
        <ActionButton blocked={blocked} onClick={onAmend}>
          {t('git.clean.amend')}
        </ActionButton>
      )}
    </div>
  );
}
