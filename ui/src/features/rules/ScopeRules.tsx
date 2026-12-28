/** Etiquetar o excluir un propietario o un repositorio: se escribe en `labels.toml` y se aplica en el acto. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useSettings, useStoreSettings } from '../../app/queries';
import type { Label } from '../../bindings/Label';
import type { Scope } from '../../bindings/Scope';
import type { Settings } from '../../bindings/Settings';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import { Dialog, DialogActions } from '../../components/Dialog';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import styles from './Rules.module.css';
import { sameScope, scopeName } from './scopes';

const LABELS: Label[] = ['work', 'client'];

function ExcludeDialog({ target, onClose }: { target: Scope; onClose: () => void }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const store = useStoreSettings();
  const [sending, setSending] = useState(false);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const confirm = () => {
    setSending(true);
    setFailure(null);
    transport.setExclusion(target, true).then(
      (settings) => {
        store(settings);
        onClose();
      },
      (error: unknown) => {
        setSending(false);
        setFailure(errorCode(error));
      },
    );
  };
  return (
    <Dialog title={t('rules.confirmTitle', { name: scopeName(target) })} onClose={onClose}>
      <p>{t('rules.confirm')}</p>
      {failure && <ErrorState code={failure} />}
      <DialogActions>
        <Button onClick={onClose}>{t('actions.cancel')}</Button>
        <Button variant="danger" disabled={sending} onClick={confirm}>
          {t('rules.exclude')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}

export function ScopeRules({ target }: { target: Scope }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const store = useStoreSettings();
  const rules = useSettings().data?.labelRules;
  const [confirming, setConfirming] = useState(false);
  const [sending, setSending] = useState(false);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);

  // Con `labels.toml` roto no se escribe: Ajustes ya lo explica.
  if (!rules) {
    return null;
  }
  const name = scopeName(target);
  const set = (scope: Scope) =>
    rules.labels.filter((each) => sameScope(each.scope, scope)).map((each) => each.label);
  const own = set(target);
  const inherited = target.repo === null ? [] : set({ owner: target.owner, repo: null });
  const save = (change: Promise<Settings>) => {
    setSending(true);
    setFailure(null);
    change.then(
      (settings) => {
        setSending(false);
        store(settings);
      },
      (error: unknown) => {
        setSending(false);
        setFailure(errorCode(error));
      },
    );
  };

  return (
    <div className={styles['rules']}>
      <div className={styles['choices']} role="group" aria-label={t('rules.labelsOf', { name })}>
        {LABELS.map((label) => (
          <Checkbox
            key={label}
            label={t(`label.${label}`)}
            checked={own.includes(label) || inherited.includes(label)}
            disabled={sending || inherited.includes(label)}
            onChange={(checked) =>
              save(
                transport.setLabels(
                  target,
                  checked ? [...own, label] : own.filter((each) => each !== label),
                ),
              )
            }
          />
        ))}
        <Button
          aria-label={t(target.repo === null ? 'rules.excludeOf' : 'rules.excludeRepoOf', { name })}
          disabled={sending}
          onClick={() => setConfirming(true)}
        >
          {t(target.repo === null ? 'rules.exclude' : 'rules.excludeRepo')}
        </Button>
      </div>
      {inherited.length > 0 && <p className={styles['note']}>{t('rules.fromOwner')}</p>}
      {failure && <ErrorState code={failure} />}
      {confirming && <ExcludeDialog target={target} onClose={() => setConfirming(false)} />}
    </div>
  );
}
