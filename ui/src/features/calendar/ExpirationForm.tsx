import { useState, type SubmitEvent } from 'react';
import { useTranslation } from 'react-i18next';
import type { Expiration } from '../../bindings/Expiration';
import { Button } from '../../components/Button';
import { Dialog, DialogActions } from '../../components/Dialog';
import { Field } from '../../components/Field';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import styles from './Calendar.module.css';

const DEFAULT_NOTICE = 14;

/** Apuntar o editar. No hay campo para una clave, y el núcleo rechaza lo que lo parezca. */
export function ExpirationForm({
  entry,
  onClose,
}: {
  /** `null`: una nueva. */
  entry: Expiration | null;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const [name, setName] = useState(entry?.name ?? '');
  const [date, setDate] = useState(entry?.date ?? '');
  const [notice, setNotice] = useState(String(entry?.noticeDays ?? DEFAULT_NOTICE));
  const [purpose, setPurpose] = useState(entry?.purpose ?? '');
  const [renewAt, setRenewAt] = useState(entry?.renewAt ?? '');
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const [saving, setSaving] = useState(false);

  const save = (event: SubmitEvent) => {
    event.preventDefault();
    setFailure(null);
    setSaving(true);
    transport
      .saveExpiration({
        id: entry?.id ?? null,
        name,
        date,
        purpose,
        renewAt,
        noticeDays: notice === '' ? null : Number(notice),
      })
      .then(onClose, (error: unknown) => {
        setFailure(errorCode(error));
        setSaving(false);
      });
  };

  return (
    <Dialog title={t(entry ? 'calendar.edit' : 'calendar.add')} onClose={onClose}>
      <p className={styles['warning']}>{t('calendar.noSecrets')}</p>
      <form className={styles['form']} onSubmit={save}>
        <Field
          label={t('calendar.name')}
          hint={t('calendar.nameHint')}
          value={name}
          onChange={(event) => setName(event.target.value)}
          required
          maxLength={120}
          autoComplete="off"
          data-autofocus=""
        />
        <Field
          label={t('calendar.date')}
          type="date"
          value={date}
          onChange={(event) => setDate(event.target.value)}
          required
          min="1970-01-01"
          max="9999-12-31"
        />
        <Field
          label={t('calendar.notice')}
          type="number"
          value={notice}
          onChange={(event) => setNotice(event.target.value)}
          min={0}
          max={365}
        />
        <Field
          label={t('calendar.purpose')}
          value={purpose}
          onChange={(event) => setPurpose(event.target.value)}
          maxLength={500}
          autoComplete="off"
        />
        <Field
          label={t('calendar.renewAt')}
          hint={t('calendar.renewAtHint')}
          value={renewAt}
          onChange={(event) => setRenewAt(event.target.value)}
          maxLength={500}
          autoComplete="off"
        />
        {failure && <ErrorState code={failure} />}
        <DialogActions>
          <Button onClick={onClose}>{t('calendar.cancel')}</Button>
          <Button type="submit" variant="primary" disabled={saving}>
            {t('calendar.save')}
          </Button>
        </DialogActions>
      </form>
    </Dialog>
  );
}
