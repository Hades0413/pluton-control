import { lazy, Suspense, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAppearance } from './appearance';
import { useInputMode } from './inputMode';
import { DataNotice } from './DataNotice';
import { Glyph, Planet } from '../components/Icon';
import { ErrorState, Loading } from '../components/States';
import { DetailSlotContext } from '../features/detail/slot';
import { OwnerNotice, OwnerSelect } from '../features/owner/OwnerSelect';
import { OWNER_KEY, OwnerContext, useOwnerState } from '../features/owner/scope';
import { TodayPage } from '../features/today/TodayPage';
import { UpdateBanner } from '../features/update/UpdateBanner';
import { errorCode, useTransport } from '../transport/transport';
import styles from './App.module.css';
import { ErrorBoundary } from './ErrorBoundary';
import { ConfigBlocked } from './ConfigBlocked';
import { useAppStatus, useAssistant, useDataSync, useSettings } from './queries';
import { href, ROUTES, useRoute, type Route } from './router';
import { SessionContext, SessionStore, useSession } from './session';

// «Hoy» es la primera pantalla; las demás se cargan al visitarlas.
const ReposPage = lazy(async () => ({
  default: (await import('../features/repos/ReposPage')).ReposPage,
}));
const CiPage = lazy(async () => ({ default: (await import('../features/ci/CiPage')).CiPage }));
const AssistantPage = lazy(async () => ({
  default: (await import('../features/assistant/AssistantPage')).AssistantPage,
}));
const SettingsPage = lazy(async () => ({
  default: (await import('../features/settings/SettingsPage')).SettingsPage,
}));

const PAGES: Record<Route, () => React.ReactNode> = {
  today: () => <TodayPage />,
  repos: () => <ReposPage />,
  ci: () => <CiPage />,
  assistant: () => <AssistantPage />,
  settings: () => <SettingsPage />,
};

const NAV_GLYPHS = {
  today: 'today',
  repos: 'repos',
  ci: 'ci',
  assistant: 'assistant',
  settings: 'settings',
} as const;

/** Al pulsar un aviso: «Hoy», y en él el elemento si era de uno solo. */
function useOpenFromNotice(): void {
  const transport = useTransport();
  const session = useSession();
  useEffect(
    () =>
      transport.onOpenToday((key) => {
        session.forget('detail.');
        session.forget('page.');
        // Con otro propietario elegido el elemento no se vería.
        session.set(OWNER_KEY, '');
        session.set('detail.today', key);
        window.location.hash = href('today');
      }),
    [transport, session],
  );
}

function Shell({ cacheRecreated }: { cacheRecreated: boolean }) {
  const { t } = useTranslation();
  const route = useRoute();
  // Con las exclusiones ilegibles no se enseña ningún dato; en Ajustes se ve qué arreglar.
  const settings = useSettings().data;
  const blocked = route !== 'settings' ? settings?.labelsProblem : null;
  const main = useRef<HTMLElement>(null);
  const scroll = useRef<HTMLDivElement>(null);
  const [slot, setSlot] = useState<HTMLDivElement | null>(null);
  const session = useSession();
  const owner = useOwnerState();
  // Apagado, el asistente no está en el menú.
  const assistant = useAssistant().data?.enabled === true;
  const routes = ROUTES.filter((each) => each !== 'assistant' || assistant);
  // La pantalla del asistente no depende del propietario elegido.
  const scoped = route !== 'settings' && route !== 'assistant';
  useOpenFromNotice();
  const previous = useRef(route);
  const title = t(`nav.${route}`);

  useEffect(() => {
    document.title = `${title} · ${t('app.title')}`;
  }, [title, t]);

  // Al cambiar de página, el foco va a su título; no al arrancar.
  useEffect(() => {
    if (previous.current !== route) {
      // Al irse de una pantalla su detalle se cierra: se vuelve a la lista, en su misma página.
      session.forget(`detail.${previous.current}`);
      previous.current = route;
      scroll.current?.scrollTo?.(0, 0);
      main.current?.querySelector('h1')?.focus();
    }
  }, [route, session]);

  const content = (
    <div className={styles['shell']}>
      <div className={styles['grid']}>
        <button
          type="button"
          className={styles['skip']}
          onClick={() => {
            // En estrecho el panel tapa la lista (y el armazón deja de desplazarla): el contenido es el panel.
            const covered =
              scroll.current && getComputedStyle(scroll.current).overflow === 'hidden';
            const panel = covered ? slot?.querySelector<HTMLElement>('[data-panel]') : null;
            (panel ?? main.current)?.focus();
          }}
        >
          {t('nav.skip')}
        </button>
        <header className={styles['rail']}>
          <span className={styles['brand']}>
            <Planet />
            <span className={styles['brandName']}>{t('app.title')}</span>
          </span>
          <nav aria-label={t('nav.label')}>
            <ul className={styles['nav']}>
              {routes.map((each) => (
                <li key={each}>
                  <a
                    className={styles['link']}
                    href={href(each)}
                    aria-current={each === route ? 'page' : undefined}
                  >
                    <Glyph name={NAV_GLYPHS[each]} />
                    {t(`nav.${each}`)}
                  </a>
                </li>
              ))}
            </ul>
          </nav>
        </header>
        <section className={styles['top']} aria-label={t('data.barLabel')}>
          {!blocked && <DataNotice />}
          {scoped && !blocked && <OwnerSelect />}
        </section>
        <div className={styles['frame']}>
          <div className={styles['body']}>
            <div ref={scroll} className={styles['scroll']} data-scroll="">
              <main ref={main} className={styles['main']} tabIndex={-1}>
                {cacheRecreated && (
                  <div className={styles['notice']} role="status">
                    <p>{t('app.cacheRecreated')}</p>
                    <a href={href('settings')}>{t('accounts.goToSettings')}</a>
                  </div>
                )}
                <h1 tabIndex={-1}>{title}</h1>
                <UpdateBanner />
                {scoped && !blocked && <OwnerNotice />}
                <ErrorBoundary key={route}>
                  <Suspense fallback={<Loading />}>
                    {blocked ? (
                      <ConfigBlocked problem={blocked} dir={settings?.configDir ?? null} />
                    ) : (
                      PAGES[route]()
                    )}
                  </Suspense>
                </ErrorBoundary>
              </main>
            </div>
            {/* Aquí dibuja cada pantalla su panel de detalle. */}
            <div ref={setSlot} className={styles['slot']} />
          </div>
        </div>
      </div>
    </div>
  );

  return (
    <OwnerContext value={owner}>
      <DetailSlotContext value={slot}>{content}</DetailSlotContext>
    </OwnerContext>
  );
}

export function App() {
  useDataSync();
  useInputMode();
  useAppearance();
  const status = useAppStatus();
  const [session] = useState(() => new SessionStore());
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
  return (
    <SessionContext value={session}>
      <Shell cacheRecreated={status.data.cacheRecreated} />
    </SessionContext>
  );
}
