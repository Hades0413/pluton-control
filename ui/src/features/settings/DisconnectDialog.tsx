import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { Account } from '../../bindings/Account';
import { Button } from '../../components/Button';
import { Dialog, DialogActions } from '../../components/Dialog';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';

export function DisconnectDialog({
  account,
  onClose,
}: {
  account: Account;
  onClose: (removed: boolean) => void;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const [sending, setSending] = useState(false);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);

  const confirm = () => {
    setSending(true);
    setFailure(null);
    transport.disconnectAccount(account.id).then(
      () => onClose(true),
      (error: unknown) => {
        setSending(false);
        setFailure(errorCode(error));
      },
    );
  };

  return (
    <Dialog
      title={t('accounts.disconnectTitle', { owner: account.owner })}
      onClose={() => onClose(false)}
    >
      <p>{t('accounts.disconnectWarning')}</p>
      {failure && <ErrorState code={failure} />}
      <DialogActions>
        <Button onClick={() => onClose(false)}>{t('actions.cancel')}</Button>
        <Button variant="danger" disabled={sending} onClick={confirm}>
          {t('accounts.disconnect')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
