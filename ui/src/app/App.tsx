import { lazy, Suspense, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAppearance } from './appearance';
import { useInputMode } from './inputMode';
import { useKeepFocus } from './keepFocus';
import { Glyph, Planet } from '../components/Icon';
import { ErrorState, Loading } from '../components/States';
import { DetailSlotContext } from '../features/detail/slot';
import { OwnerNotice, OwnerSelect } from '../features/owner/OwnerSelect';
import { OwnerContext, useOwnerState } from '../features/owner/scope';
import { PaletteHost } from '../features/palette/PaletteHost';
import { TodayPage } from '../features/today/TodayPage';
import { UpdateBanner } from '../features/update/UpdateBanner';
import { errorCode, useTransport } from '../transport/transport';
import styles from './App.module.css';
import { ErrorBoundary } from './ErrorBoundary';
import { useAppStatus, useAssistant, useDataSync, useSettings } from './queries';
import { canHide, orderedModules, useInterface } from './remember';
import { openToday, restoredSession, takeScreen, useRelease } from './release';
import { href, useRoute, type Route } from './router';
import { SessionContext, useSession } from './session';

// «Hoy» es la primera pantalla; las demás se cargan al visitarlas. Tampoco hacen falta para pintarla la barra de estado
// ni el aviso de configuración rota.
const DataNotice = lazy(async () => ({ default: (await import('./DataNotice')).DataNotice }));
const ConfigBlocked = lazy(async () => ({
  default: (await import('./ConfigBlocked')).ConfigBlocked,
}));
const ReposHub = lazy(async () => ({
  default: (await import('../features/audit/ReposHub')).ReposHub,
}));
const GitPage = lazy(async () => ({ default: (await import('../features/git/GitPage')).GitPage }));
const CalendarPage = lazy(async () => ({
  default: (await import('../features/calendar/CalendarPage')).CalendarPage,
}));
const CiPage = lazy(async () => ({ default: (await import('../features/ci/CiPage')).CiPage }));
const PullsPage = lazy(async () => ({
  default: (await import('../features/pulls/PullsPage')).PullsPage,
}));
const GuidePage = lazy(async () => ({
  default: (await import('../features/guide/GuidePage')).GuidePage,
}));
const AssistantPage = lazy(async () => ({
  default: (await import('../features/assistant/AssistantPage')).AssistantPage,
}));
const TrendsPage = lazy(async () => ({
  default: (await import('../features/trends/TrendsPage')).TrendsPage,
}));
const PcPage = lazy(async () => ({ default: (await import('../features/pc/PcPage')).PcPage }));
const SettingsPage = lazy(async () => ({
  default: (await import('../features/settings/SettingsPage')).SettingsPage,
}));

const PAGES: Record<Route, () => React.ReactNode> = {
  today: () => <TodayPage />,
  repos: () => <ReposHub />,
  git: () => <GitPage />,
  calendar: () => <CalendarPage />,
  ci: () => <CiPage />,
  pulls: () => <PullsPage />,
  trends: () => <TrendsPage />,
  pc: () => <PcPage />,
  assistant: () => <AssistantPage />,
  guide: () => <GuidePage />,
  settings: () => <SettingsPage />,
};

const NAV_GLYPHS = {
  today: 'today',
  repos: 'repos',
  git: 'git',
  ci: 'ci',
  pulls: 'pulls',
  trends: 'trends',
  pc: 'pc',
  calendar: 'calendar',
  assistant: 'assistant',
  guide: 'guide',
  settings: 'settings',
} as const;

/** Al pulsar un aviso: «Hoy», y en él el elemento si era de uno solo. */
function useOpenFromNotice(): void {
  const transport = useTransport();
  const session = useSession();
  useEffect(() => transport.onOpenToday((key) => openToday(session, key)), [transport, session]);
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
  // Apagado, el asistente no está en el menú; lo oculto, tampoco (la dirección sigue sirviendo).
  const assistant = useAssistant().data?.enabled === true;
  const pc = settings?.preferences.myPc === true;
  const { moduleOrder, hiddenModules } = useInterface();
  const routes = orderedModules(moduleOrder).filter(
    (each) =>
      !(canHide(each) && hiddenModules.includes(each)) &&
      (each !== 'assistant' || assistant) &&
      // Apagado, «Mi PC» tampoco está: se activa en Ajustes o desde la paleta.
      (each !== 'pc' || pc),
  );
  // Estas pantallas no dependen del propietario elegido.
  const scoped = !['settings', 'assistant', 'calendar', 'trends', 'pc', 'guide', 'git'].includes(
    route,
  );
  useOpenFromNotice();
  useRelease();
  useKeepFocus();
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
                    title={t(`nav.${each}`)}
                  >
                    <Glyph name={NAV_GLYPHS[each]} />
                    <span>{t(`nav.${each}`)}</span>
                  </a>
                </li>
              ))}
            </ul>
          </nav>
        </header>
        <section className={styles['top']} aria-label={t('data.barLabel')}>
          {!blocked && (
            <Suspense>
              <DataNotice />
            </Suspense>
          )}
          {scoped && !blocked && <OwnerSelect />}
          <PaletteHost />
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
                <div className={styles['title']}>
                  <h1 tabIndex={-1}>{title}</h1>
                  {/* Aquí pone cada pantalla su cifra, en la línea del título. */}
                  <span id="title-aside" />
                </div>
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

/** Sin una dirección ya puesta, se abre por la pantalla elegida (salvo que esté oculta). */
function Start({ cacheRecreated }: { cacheRecreated: boolean }) {
  const { startScreen, hiddenModules } = useInterface();
  // Una sola vez y antes de que nadie lea la dirección: no se ve «Hoy» de paso.
  useState(() => {
    if (!window.location.hash && !hiddenModules.includes(startScreen)) {
      window.history.replaceState(null, '', href(startScreen));
    }
  });
  return <Shell cacheRecreated={cacheRecreated} />;
}

export function App() {
  useDataSync();
  useInputMode();
  useAppearance();
  const status = useAppStatus();
  // Lo recordado tiene que estar antes de pintar la primera lista.
  const remembering = useSettings().isPending;
  const [session] = useState(() => restoredSession(takeScreen()));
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
  if (!status.data || remembering) {
    return (
      <main className={styles['main']}>
        <Loading />
      </main>
    );
  }
  return (
    <SessionContext value={session}>
      <Start cacheRecreated={status.data.cacheRecreated} />
    </SessionContext>
  );
}
