import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { errorCode, useTransport, type TransportErrorCode } from '../transport/transport';
import { Button } from './Button';
import { ErrorState } from './States';

/** Un botón, no un enlace: la ventana nunca navega fuera; lo abre el navegador del sistema. */
export function OpenLink({
  url,
  subject,
  label,
}: {
  url: string;
  subject: string;
  /** Texto visible si no es el de siempre. */
  label?: string;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const text = label ?? t('link.open');
  return (
    <>
      <Button
        aria-label={t('link.of', { action: text, subject })}
        onClick={() => {
          setFailure(null);
          transport.openLink(url).catch((error: unknown) => setFailure(errorCode(error)));
        }}
      >
        {text}
      </Button>
      {failure && <ErrorState code={failure} />}
    </>
  );
}
