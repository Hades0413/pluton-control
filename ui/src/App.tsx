import { useQuery } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import styles from './App.module.css';
import { useTransport } from './transport/transport';

export function App() {
  const { t } = useTranslation();
  const transport = useTransport();
  const appInfo = useQuery({
    queryKey: ['app-info'],
    queryFn: () => transport.appInfo(),
    // No cambia mientras la app está en marcha.
    staleTime: Infinity,
    // IPC local: reintentar no arregla un fallo.
    retry: false,
  });

  return (
    <main className={styles['main']}>
      <h1 className={styles['title']}>{t('app.title')}</h1>
      {appInfo.isPending && <p className={styles['status']}>{t('app.loading')}</p>}
      {appInfo.isError && (
        <p className={styles['error']} role="alert">
          {t('app.error')}
        </p>
      )}
      {appInfo.isSuccess && (
        <p className={styles['status']}>{t('app.version', { version: appInfo.data.version })}</p>
      )}
    </main>
  );
}
