/** El aviso de una acción que ha fallado, con lo que se puede hacer. Llega en su trozo: casi nunca hace falta. */
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { CopyButton } from '../../components/CopyButton';
import { ActionButton } from './Action';
import { useGit } from './context';
import styles from './Git.module.css';
import { ProblemText } from './Problem';
import { AUTHOR_COMMANDS, RETRY, type Failure } from './problems';

export function Problem({ failure, onClose }: { failure: Failure; onClose: () => void }) {
  const { t } = useTranslation();
  const { state, running, act, ask } = useGit();
  const { problem, action, output } = failure;
  const blocked = running !== null;
  // El núcleo dice en qué archivos, uno por línea.
  const listed = problem === 'secrets' || problem === 'ignoredFiles';
  const paths = output?.split('\n').filter(Boolean) ?? [];
  const unstage = state.staged.map((file) => file.path).filter((path) => paths.includes(path));
  const remote = action && 'anyKey' in action ? action : null;

  return (
    <div className={styles['problem']} role="alert">
      {failure.saved && <p className={styles['problemTitle']}>{t('git.commit.savedNotPushed')}</p>}
      <ProblemText failure={failure} />
      {listed && (
        <ul className={styles['paths']}>
          {paths.map((path) => (
            <li key={path}>
              <code>{path}</code>
            </li>
          ))}
        </ul>
      )}
      {problem === 'noAuthor' && (
        <div className={styles['commands']}>
          <code>{AUTHOR_COMMANDS.name}</code>
          <CopyButton text={AUTHOR_COMMANDS.name} label={t('git.fix.copyName')} />
          <code>{AUTHOR_COMMANDS.email}</code>
          <CopyButton text={AUTHOR_COMMANDS.email} label={t('git.fix.copyEmail')} />
        </div>
      )}
      <div className={styles['fixes']}>
        {problem === 'remoteAhead' && (
          <ActionButton
            variant="primary"
            blocked={blocked}
            onClick={() => void act({ kind: 'pull', mode: 'fastForward', anyKey: false })}
          >
            {t('git.fix.pull')}
          </ActionButton>
        )}
        {problem === 'diverged' &&
          (['merge', 'rebase'] as const).map((mode) => (
            <ActionButton
              key={mode}
              blocked={blocked}
              onClick={() =>
                // Aquí es donde pueden salir conflictos: antes se mira.
                ask({
                  kind: 'incoming',
                  mode: 'pull',
                  branch: state.upstream ?? '',
                  run: () => void act({ kind: 'pull', mode, anyKey: false }),
                })
              }
            >
              {t(`git.fix.${mode}`)}
            </ActionButton>
          ))}
        {problem === 'dirtyTree' && (
          <ActionButton variant="primary" blocked={blocked} onClick={() => ask({ kind: 'stash' })}>
            {t('git.fix.stash')}
          </ActionButton>
        )}
        {problem === 'secrets' && unstage.length > 0 && (
          <ActionButton
            variant="primary"
            blocked={blocked}
            onClick={() => void act({ kind: 'unstage', paths: unstage })}
          >
            {t('git.fix.unstage')}
          </ActionButton>
        )}
        {problem === 'secrets' && action?.kind === 'commit' && (
          <ActionButton
            variant="danger"
            blocked={blocked}
            onClick={() => void act({ ...action, allowSecrets: true })}
          >
            {t('git.fix.commitAnyway')}
          </ActionButton>
        )}
        {action && RETRY.includes(problem) && (
          <ActionButton blocked={blocked} onClick={() => void act(action)}>
            {t('git.problem.retry')}
          </ActionButton>
        )}
        {problem === 'agentEmpty' && remote && (
          <ActionButton blocked={blocked} onClick={() => void act({ ...remote, anyKey: true })}>
            {t('git.fix.anyway')}
          </ActionButton>
        )}
        <Button onClick={onClose}>{t('git.problem.close')}</Button>
      </div>
    </div>
  );
}
