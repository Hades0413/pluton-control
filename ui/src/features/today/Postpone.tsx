/** Apartar de «Hoy». Solo en este equipo: a GitHub no se le dice nada. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useSession } from '../../app/session';
import type { Postpone } from '../../bindings/Postpone';
import { Button } from '../../components/Button';
import { Glyph } from '../../components/Icon';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import styles from './Postpone.module.css';

/** Lo último apartado, para poder deshacerlo. */
export const UNDO_KEY = 'today.undo';

const CHOICES: Postpone[] = ['day', 'week', 'month', 'untilChange'];

export function PostponeChoices({
  keys,
  secret,
  label,
  titled = true,
  onDone,
}: {
  keys: string[];
  /** Con un secreto filtrado no hay «hasta que cambie»: tiene que volver. */
  secret: boolean;
  label: string;
  /** Sin título a la vista cuando ya lo dice quien lo despliega. */
  titled?: boolean;
  onDone?: () => void;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const session = useSession();
  const [sending, setSending] = useState(false);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);

  const postpone = (how: Postpone) => {
    setSending(true);
    setFailure(null);
    transport.postpone(keys, how).then(
      () => {
        setSending(false);
        session.set(UNDO_KEY, keys);
        onDone?.();
      },
      (error: unknown) => {
        setSending(false);
        setFailure(errorCode(error));
      },
    );
  };

  return (
    <div className={styles['box']} role="group" aria-label={label}>
      {titled && <p className={styles['title']}>{label}</p>}
      <div className={styles['choices']}>
        {CHOICES.filter((how) => !secret || how !== 'untilChange').map((how) => (
          <Button key={how} disabled={sending} onClick={() => postpone(how)}>
            {t(`postpone.${how}`)}
          </Button>
        ))}
      </div>
      <p className={styles['note']}>{t('postpone.note')}</p>
      {failure && <ErrorState code={failure} />}
    </div>
  );
}

/** Apartar el grupo entero: una acción discreta en su encabezado, que despliega las opciones debajo. */
export function PostponeGroup({
  name,
  keys,
  secret,
}: {
  /** El repositorio o la librería del grupo. */
  name: string;
  keys: string[];
  secret: boolean;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const label = t('postpone.group', { count: keys.length, name });
  return (
    <>
      <span className={styles['group']}>
        <Button aria-expanded={open} aria-label={label} onClick={() => setOpen(!open)}>
          {t('postpone.short', { count: keys.length })}
          {/* Hacia abajo: se despliega aquí, no lleva a otra parte. */}
          <Glyph name="chevron" />
        </Button>
      </span>
      {open && (
        <div className={styles['choicesRow']}>
          <PostponeChoices keys={keys} secret={secret} label={label} titled={false} />
        </div>
      )}
    </>
  );
}
