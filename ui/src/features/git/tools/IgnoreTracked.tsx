/** Git ya lo sigue: ignorarlo solo no basta, se ofrece además dejar de seguirlo. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { IgnoreScope } from '../../../bindings/IgnoreScope';
import { Button } from '../../../components/Button';
import { Checkbox } from '../../../components/Checkbox';
import { Dialog, DialogActions } from '../../../components/Dialog';
import { useGit } from '../context';
import { ignoreTargets } from '../FileRows';

export interface Ignoring {
  path: string;
  scope: IgnoreScope;
}

export function IgnoreTracked({ path, scope, onClose }: Ignoring & { onClose: () => void }) {
  const { t } = useTranslation();
  const { act } = useGit();
  const [untrack, setUntrack] = useState(true);
  return (
    <Dialog title={t(`git.ignoring.title.${scope}`, ignoreTargets(path))} onClose={onClose}>
      <p>{t('git.ignoring.tracked', { path })}</p>
      <Checkbox label={t('git.ignoring.untrack')} checked={untrack} onChange={setUntrack} />
      <DialogActions>
        <Button onClick={onClose}>{t('git.confirm.cancel')}</Button>
        <Button
          variant="primary"
          onClick={() => {
            onClose();
            void act({ kind: 'ignore', path, scope, untrack });
          }}
        >
          {t('git.ignoring.go')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
