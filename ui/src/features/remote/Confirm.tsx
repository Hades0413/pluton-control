/** Toda acción en GitHub pasa por aquí: qué va a ocurrir, dónde, y un botón que lo dice con las mismas palabras. */
import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Dialog, DialogActions } from '../../components/Dialog';
import { ErrorState } from '../../components/States';
import type { TransportErrorCode } from '../../transport/transport';
import { isOver } from './remote';
import styles from './Remote.module.css';

export function Confirm({
  title,
  go,
  danger = false,
  disabled = false,
  sending,
  failure,
  onGo,
  onClose,
  children,
}: {
  title: string;
  go: string;
  danger?: boolean;
  /** Falta algo por rellenar. */
  disabled?: boolean;
  sending: boolean;
  failure: TransportErrorCode | null;
  onGo: () => void;
  onClose: () => void;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const over = failure !== null && isOver(failure);
  return (
    <Dialog title={title} onClose={onClose} busy={sending}>
      <form
        className={styles['form']}
        onSubmit={(event) => {
          event.preventDefault();
          if (!sending && !disabled && !over) {
            onGo();
          }
        }}
      >
        {children}
        {failure && <ErrorState code={failure} />}
        <DialogActions>
          <Button disabled={sending} onClick={onClose}>
            {t(over ? 'detail.close' : 'actions.cancel')}
          </Button>
          {!over && (
            <Button
              type="submit"
              variant={danger ? 'danger' : 'primary'}
              disabled={sending || disabled}
            >
              {sending ? t('remote.sending') : go}
            </Button>
          )}
        </DialogActions>
      </form>
    </Dialog>
  );
}
