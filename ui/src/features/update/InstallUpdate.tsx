/**
 * Descargar la versión nueva y abrirla con el instalador del sistema, siempre a petición de la persona. La aplicación
 * no instala ni pide privilegios: la contraseña la pide el instalador.
 */
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
import { Button } from '../../components/Button';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import styles from './Update.module.css';

const QUERY = ['update', 'install'];

const REPOSITORY = 'Hades0413/pluton-control';

/** La comprobación de origen que se hace a mano, como en el README: exige el flujo y la etiqueta. */
const attestationCommand = (path: string, version: string) =>
  `gh attestation verify ${path} --repo ${REPOSITORY} ` +
  `--signer-workflow ${REPOSITORY}/.github/workflows/release.yml --source-ref refs/tags/v${version}`;

export function InstallUpdate({ version }: { version: string }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const client = useQueryClient();
  const install = useQuery({ queryKey: QUERY, queryFn: () => transport.updateInstall() }).data;
  // En la sesión: el aviso de arriba y Ajustes enseñan la misma descarga, y sigue al cambiar de pantalla.
  const [percent, setPercent] = useSessionState<number | null>('update.progress', null);
  const [failure, setFailure] = useSessionState<TransportErrorCode | null>('update.failure', null);
  const [opened, setOpened] = useSessionState('update.opened', false);

  if (!install) {
    return null;
  }
  if (!install.supported) {
    return <p>{t('update.install.unsupported')}</p>;
  }
  const ready = install.ready?.version === version ? install.ready : null;
  const downloading = percent !== null || install.downloading;

  const download = () => {
    setFailure(null);
    setOpened(false);
    setPercent(0);
    let shown = 0;
    transport
      .downloadUpdate(({ received, total }) => {
        const next = total > 0 ? Math.floor((received * 100) / total) : 0;
        // Llegan miles de trozos: solo se repinta cuando cambia el número.
        if (next !== shown) {
          shown = next;
          setPercent(next);
        }
      })
      .then(
        (state) => client.setQueryData(QUERY, state),
        (error: unknown) => {
          const code = errorCode(error);
          // Cancelar es lo que se ha pedido, no un fallo.
          setFailure(code === 'cancelled' ? null : code);
          void client.invalidateQueries({ queryKey: QUERY });
        },
      )
      .finally(() => setPercent(null));
  };
  const open = () => {
    setFailure(null);
    transport.openUpdate().then(
      () => setOpened(true),
      (error: unknown) => {
        setFailure(errorCode(error));
        void client.invalidateQueries({ queryKey: QUERY });
      },
    );
  };
  const cancel = () => {
    void transport.cancelUpdateDownload().finally(() => {
      setPercent(null);
      void client.invalidateQueries({ queryKey: QUERY });
    });
  };

  return (
    <div className={styles['install']}>
      {downloading && (
        <p className={styles['progress']}>
          {t('update.install.downloading', { version })}
          <progress max={100} value={percent ?? undefined} aria-label={t('update.install.label')} />
          {percent !== null && <span>{t('update.install.percent', { percent })}</span>}
        </p>
      )}
      <div className={styles['actions']}>
        {/* Un solo botón que cambia: el foco no se pierde entre un paso y el siguiente. */}
        <Button
          variant={downloading ? 'secondary' : 'primary'}
          onClick={downloading ? cancel : ready ? open : download}
        >
          {downloading
            ? t('update.install.cancel')
            : ready
              ? t('update.install.open')
              : t('update.install.download', { version })}
        </Button>
      </div>
      <div role="status">
        {ready && <p>{t('update.install.ready', { path: ready.path })}</p>}
        {ready && opened && <p>{t('update.install.opened')}</p>}
      </div>
      {ready ? (
        <>
          <p className={styles['muted']}>{t('update.install.integrity')}</p>
          <code className={styles['command']}>{attestationCommand(ready.path, ready.version)}</code>
          <p className={styles['muted']}>
            {t('update.install.sum')} <code className={styles['sum']}>{ready.sha256}</code>
          </p>
        </>
      ) : (
        <p className={styles['muted']}>{t('update.install.about')}</p>
      )}
      {failure && <ErrorState code={failure} />}
    </div>
  );
}
