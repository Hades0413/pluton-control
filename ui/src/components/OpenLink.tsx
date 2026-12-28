import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { errorCode, useTransport, type TransportErrorCode } from '../transport/transport';
import { Button } from './Button';
import { ErrorState } from './States';

/** Un botón, no un enlace: la ventana nunca navega fuera; lo abre el navegador del sistema. */
export function OpenLink({ url, subject }: { url: string; subject: string }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  return (
    <>
      <Button
        aria-label={t('link.openOf', { subject })}
        onClick={() => {
          setFailure(null);
          transport.openLink(url).catch((error: unknown) => setFailure(errorCode(error)));
        }}
      >
        {t('link.open')}
      </Button>
      {failure && <ErrorState code={failure} />}
    </>
  );
}
