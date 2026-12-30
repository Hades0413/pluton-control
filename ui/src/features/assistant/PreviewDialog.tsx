/** Lo que se va a enviar, tal cual, antes de enviarlo. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AiPreview } from '../../bindings/AiPreview';
import { Button } from '../../components/Button';
import { Dialog, DialogActions } from '../../components/Dialog';
import { DisclosureButton } from '../../components/Disclosure';
import { Facts } from '../detail/parts';
import styles from './Assistant.module.css';
import { count, money } from './format';

function Names({ title, names }: { title: string; names: readonly string[] }) {
  const [open, setOpen] = useState(false);
  return names.length === 0 ? (
    <p>{title}</p>
  ) : (
    <div className={styles['stack']}>
      <DisclosureButton open={open} onClick={() => setOpen(!open)}>
        <span className={styles['disclosure']}>{title}</span>
      </DisclosureButton>
      {open && (
        <ul className={styles['names']}>
          {names.map((name) => (
            <li key={name}>{name}</li>
          ))}
        </ul>
      )}
    </div>
  );
}

export function PreviewDialog({
  preview,
  stale,
  onSend,
  onCancel,
}: {
  preview: AiPreview;
  stale: boolean;
  onSend: () => void;
  onCancel: () => void;
}) {
  const { t, i18n } = useTranslation();
  const [readable, setReadable] = useState(false);
  const question = preview.messages.at(-1)?.text ?? '';
  const facts: [string, string][] = [
    [t('assistant.preview.destination'), preview.host],
    [t('assistant.preview.model'), preview.model],
    [
      t('assistant.preview.tokens'),
      t('assistant.preview.tokensValue', {
        input: count(preview.estimatedInputTokens, i18n.language),
        output: count(preview.maxOutputTokens, i18n.language),
      }),
    ],
  ];
  if (preview.estimatedCost !== null) {
    facts.push([t('assistant.preview.cost'), money(preview.estimatedCost, i18n.language)]);
  }
  return (
    <Dialog title={t('assistant.preview.title')} onClose={onCancel} wide>
      {stale && (
        <p className={styles['warning']} role="alert">
          {t('assistant.preview.stale')}
        </p>
      )}
      <p>{t(preview.firstTime ? 'assistant.preview.first' : 'assistant.preview.intro')}</p>
      <Facts items={facts} />
      {preview.estimatedCost !== null && (
        <p className={styles['muted']}>{t('assistant.preview.costNote')}</p>
      )}
      <Names
        title={t('assistant.preview.included', { count: preview.included.length })}
        names={preview.included}
      />
      <Names
        title={t('assistant.preview.omitted', { count: preview.omitted.length })}
        names={preview.omitted}
      />
      <h3>{t('assistant.preview.body')}</h3>
      <pre className={styles['raw']} tabIndex={0} aria-label={t('assistant.preview.body')}>
        {preview.body}
      </pre>
      <div className={styles['stack']}>
        <DisclosureButton open={readable} onClick={() => setReadable(!readable)}>
          <span className={styles['disclosure']}>{t('assistant.preview.readable')}</span>
        </DisclosureButton>
        {readable && (
          <pre className={styles['raw']} tabIndex={0} aria-label={t('assistant.preview.readable')}>
            {[preview.system, ...preview.messages.slice(0, -1).map((m) => m.text), question].join(
              '\n\n———\n\n',
            )}
          </pre>
        )}
      </div>
      <p className={styles['muted']}>{preview.url}</p>
      <DialogActions>
        <Button onClick={onCancel} data-autofocus>
          {t('actions.cancel')}
        </Button>
        <Button variant="primary" onClick={onSend}>
          {t('assistant.preview.send')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
