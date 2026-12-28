import { lazy, Suspense, useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { ErrorState, Loading } from '../components/States';
import { TodayPage } from '../features/today/TodayPage';
import { errorCode } from '../transport/transport';
import styles from './App.module.css';
import { ErrorBoundary } from './ErrorBoundary';
import { useAppStatus, useDataSync } from './queries';
import { href, ROUTES, useRoute, type Route } from './router';

// «Hoy» es la primera pantalla; las demás se cargan al visitarlas.
const ReposPage = lazy(async () => ({
  default: (await import('../features/repos/ReposPage')).ReposPage,
}));
const CiPage = lazy(async () => ({ default: (await import('../features/ci/CiPage')).CiPage }));
const SettingsPage = lazy(async () => ({
  default: (await import('../features/settings/SettingsPage')).SettingsPage,
}));

const PAGES: Record<Route, () => React.ReactNode> = {
  today: () => <TodayPage />,
  repos: () => <ReposPage />,
  ci: () => <CiPage />,
  settings: () => <SettingsPage />,
};

function Shell({ cacheRecreated }: { cacheRecreated: boolean }) {
  const { t } = useTranslation();
  const route = useRoute();
  const main = useRef<HTMLElement>(null);
  const previous = useRef(route);
  const title = t(`nav.${route}`);

  useEffect(() => {
    document.title = `${title} · ${t('app.title')}`;
  }, [title, t]);

  // Al cambiar de página, el foco va a su título; no al arrancar.
  useEffect(() => {
    if (previous.current !== route) {
      previous.current = route;
      main.current?.querySelector('h1')?.focus();
    }
  }, [route]);

  return (
    <div className={styles['shell']}>
      <button type="button" className={styles['skip']} onClick={() => main.current?.focus()}>
        {t('nav.skip')}
      </button>
      <header className={styles['header']}>
        <span className={styles['brand']}>{t('app.title')}</span>
        <nav aria-label={t('nav.label')}>
          <ul className={styles['nav']}>
            {ROUTES.map((each) => (
              <li key={each}>
                <a
                  className={styles['link']}
                  href={href(each)}
                  aria-current={each === route ? 'page' : undefined}
                >
                  {t(`nav.${each}`)}
                </a>
              </li>
            ))}
          </ul>
        </nav>
      </header>
      <main ref={main} className={styles['main']} tabIndex={-1}>
        {cacheRecreated && <p role="status">{t('app.cacheRecreated')}</p>}
        <h1 tabIndex={-1}>{title}</h1>
        <ErrorBoundary key={route}>
          <Suspense fallback={<Loading />}>{PAGES[route]()}</Suspense>
        </ErrorBoundary>
      </main>
    </div>
  );
}

export function App() {
  useDataSync();
  const status = useAppStatus();
  const { t } = useTranslation();
  const failure = status.isError ? errorCode(status.error) : status.data?.startupError;

  if (failure) {
    return (
      <main className={styles['main']}>
        <h1>{t('app.startup')}</h1>
        <ErrorState code={failure} />
      </main>
    );
  }
  if (!status.data) {
    return (
      <main className={styles['main']}>
        <Loading />
      </main>
    );
  }
  return <Shell cacheRecreated={status.data.cacheRecreated} />;
}
