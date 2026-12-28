import { lazy, Suspense, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAppearance } from './appearance';
import { ErrorState, Loading } from '../components/States';
import { TodayPage } from '../features/today/TodayPage';
import { errorCode } from '../transport/transport';
import styles from './App.module.css';
import { ErrorBoundary } from './ErrorBoundary';
import { ConfigBlocked } from './ConfigBlocked';
import { useAppStatus, useDataSync, useSettings } from './queries';
import { href, ROUTES, useRoute, type Route } from './router';
import { SessionContext, type SessionStore } from './session';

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
  // Con las exclusiones ilegibles no se enseña ningún dato; en Ajustes se ve qué arreglar.
  const settings = useSettings().data;
  const blocked = route !== 'settings' ? settings?.labelsProblem : null;
  const main = useRef<HTMLElement>(null);
  const scroll = useRef<HTMLDivElement>(null);
  const [session] = useState<SessionStore>(() => new Map());
  const previous = useRef(route);
  const title = t(`nav.${route}`);

  useEffect(() => {
    document.title = `${title} · ${t('app.title')}`;
  }, [title, t]);

  // Al cambiar de página, el foco va a su título; no al arrancar.
  useEffect(() => {
    if (previous.current !== route) {
      previous.current = route;
      scroll.current?.scrollTo?.(0, 0);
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
      <div ref={scroll} className={styles['scroll']}>
        <main ref={main} className={styles['main']} tabIndex={-1}>
          {cacheRecreated && (
            <div className={styles['notice']} role="status">
              <p>{t('app.cacheRecreated')}</p>
              <a href={href('settings')}>{t('accounts.goToSettings')}</a>
            </div>
          )}
          <h1 tabIndex={-1}>{title}</h1>
          <SessionContext value={session}>
            <ErrorBoundary key={route}>
              <Suspense fallback={<Loading />}>
                {blocked ? (
                  <ConfigBlocked problem={blocked} dir={settings?.configDir ?? null} />
                ) : (
                  PAGES[route]()
                )}
              </Suspense>
            </ErrorBoundary>
          </SessionContext>
        </main>
      </div>
    </div>
  );
}

export function App() {
  useDataSync();
  useAppearance();
  const status = useAppStatus();
  const { t } = useTranslation();
  const failure = status.isError ? errorCode(status.error) : status.data?.startupError;

  if (failure) {
    return (
      <main className={styles['main']}>
        <h1>{t('app.startup')}</h1>
        <ErrorState code={failure} />
        <p>{t('app.startupHelp')}</p>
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
