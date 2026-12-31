/** «Limpiar ramas»: borra de una en una las que la persona deja marcadas, y cuenta cómo ha ido. */
import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import { Dialog, DialogActions } from '../../components/Dialog';
import { Icon } from '../../components/Icon';
import { shortDate } from '../../format/format';
import { useNowText } from '../../format/now';
import { ActionButton } from './Action';
import styles from './CleanBranches.module.css';
import { useGit } from './context';
import { prunable } from './prune';

function When({ at }: { at: number }) {
  const { t, i18n } = useTranslation();
  const text = useNowText((now) => shortDate(at, now, i18n.language));
  return <>{t('git.prune.lastAt', { date: text })}</>;
}

export function CleanBranches({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const { state, running, act } = useGit();
  // La foto de cuando se abrió: las que se van borrando no hacen saltar la lista.
  const [list] = useState(() => prunable(state));
  const [chosen, setChosen] = useState<ReadonlySet<string>>(
    // Las que perderían commits, solo si la persona las marca.
    () => new Set(list.filter((branch) => branch.merged).map((branch) => branch.name)),
  );
  const [busy, setBusy] = useState<number | null>(null);
  const [result, setResult] = useState<{ done: number; failed: string[] } | null>(null);
  // Cerrar a mitad: se termina la que va y no se borra ninguna más.
  const left = useRef(false);
  useEffect(() => {
    left.current = false;
    return () => {
      left.current = true;
    };
  }, []);
  const current = state.repo.branch ?? t('git.commit.thisBranch');
  const marked = list.filter((branch) => chosen.has(branch.name));
  const unsafe = marked.filter((branch) => !branch.merged).length;

  const remove = async () => {
    let done = 0;
    const failed: string[] = [];
    for (const [index, { name, merged }] of marked.entries()) {
      if (left.current) {
        return;
      }
      setBusy(index + 1);
      // Forzar solo en las que se han dejado marcadas viendo el aviso.
      if (await act({ kind: 'deleteBranch', name, force: !merged })) {
        done += 1;
      } else {
        failed.push(name);
      }
    }
    setBusy(null);
    setResult({ done, failed });
  };

  return (
    <Dialog title={t('git.prune.title')} onClose={onClose}>
      {result ? (
        <div role="status">
          <p>{t('git.prune.done', { count: result.done })}</p>
          {result.failed.length > 0 && (
            <p>{t('git.prune.failed', { names: result.failed.join(', ') })}</p>
          )}
        </div>
      ) : (
        <>
          <p>{t('git.prune.about')}</p>
          {list.length > 1 && (
            <Checkbox
              label={t('git.prune.all')}
              checked={chosen.size === list.length}
              disabled={busy !== null}
              onChange={(all) => setChosen(new Set(all ? list.map((branch) => branch.name) : []))}
            />
          )}
          <ul className={styles['list']}>
            {list.map((branch) => (
              <li key={branch.name}>
                <Checkbox
                  label={<span className={styles['name']}>{branch.name}</span>}
                  checked={chosen.has(branch.name)}
                  disabled={busy !== null}
                  onChange={(on) => {
                    const next = new Set(chosen);
                    if (on) {
                      next.add(branch.name);
                    } else {
                      next.delete(branch.name);
                    }
                    setChosen(next);
                  }}
                />
                <p className={styles['why']}>
                  {branch.merged && <span>{t('git.prune.merged')}</span>}
                  {branch.upstreamGone && <span>{t('git.prune.gone')}</span>}
                  {branch.updatedAt !== null && (
                    <span>
                      <When at={branch.updatedAt} />
                    </span>
                  )}
                </p>
                {!branch.merged && (
                  <p className={styles['warn']}>
                    <Icon tone="warning" />
                    {t('git.prune.warn', { branch: current })}
                  </p>
                )}
              </li>
            ))}
          </ul>
          {unsafe > 0 && (
            <p className={styles['unsafe']} role="alert">
              {t('git.prune.unsafe', { count: unsafe, branch: current })}
            </p>
          )}
        </>
      )}
      <p className={styles['why']}>{t('git.prune.undo')}</p>
      {busy !== null && (
        <p role="status">{t('git.prune.busy', { index: busy, total: marked.length })}</p>
      )}
      <DialogActions>
        {result ? (
          <Button data-autofocus="" onClick={onClose}>
            {t('git.prune.close')}
          </Button>
        ) : (
          <>
            <Button onClick={onClose}>{t('git.confirm.cancel')}</Button>
            <ActionButton
              variant="danger"
              blocked={marked.length === 0 || (running !== null && busy === null)}
              busy={busy !== null}
              onClick={() => void remove()}
            >
              {marked.length === 0
                ? t('git.prune.goNone')
                : t('git.prune.go', { count: marked.length })}
            </ActionButton>
          </>
        )}
      </DialogActions>
    </Dialog>
  );
}
