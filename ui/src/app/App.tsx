import { useEffect, useRef, useState } from 'react';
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
import { DataNotice } from './pieces';
import { useAppStatus, useAssistant, useDataSync, useSettings } from './queries';
import { canHide, groupStarts, orderedModules, useInterface } from './remember';
import { ready } from './ready';
import { openToday, restoredSession, takeScreen, useRelease } from './release';
import { href, useRoute, type Route } from './router';
import { SessionContext, useSession } from './session';

// «Hoy» es la primera pantalla; las demás, en su propio archivo, que se pide al acercarse a su enlace. Tampoco hacen
// falta para pintarla la barra de estado ni el aviso de configuración rota.
const ConfigBlocked = ready(async () => (await import('./ConfigBlocked')).ConfigBlocked);
const PAGES = {
  today: TodayPage,
  repos: ready(async () => (await import('../features/audit/ReposHub')).ReposHub),
  git: ready(async () => (await import('../features/git/GitPage')).GitPage),
  calendar: ready(async () => (await import('../features/calendar/CalendarPage')).CalendarPage),
  ci: ready(async () => (await import('../features/ci/CiPage')).CiPage),
  pulls: ready(async () => (await import('../features/pulls/PullsPage')).PullsPage),
  trends: ready(async () => (await import('../features/trends/TrendsPage')).TrendsPage),
  pc: ready(async () => (await import('../features/pc/PcPage')).PcPage),
  assistant: ready(async () => (await import('../features/assistant/AssistantPage')).AssistantPage),
  guide: ready(async () => (await import('../features/guide/GuidePage')).GuidePage),
  settings: ready(async () => (await import('../features/settings/SettingsPage')).SettingsPage),
};

const preload = (route: Route) => {
  if (route !== 'today') {
    void PAGES[route].preload();
  }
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

/** Ctrl+1…9: las pantallas del menú, en el orden en que se ven. */
function useNumberKeys(routes: readonly Route[]): void {
  const order = routes.join();
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) {
        return;
      }
      const route = /^[1-9]$/.test(event.key) && order.split(',')[Number(event.key) - 1];
      // Con un diálogo abierto se termina antes lo que se estaba haciendo.
      if (route && !document.querySelector('dialog[open]')) {
        event.preventDefault();
        window.location.hash = href(route as Route);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [order]);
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
  // «Guía» y «Ajustes» no son de cada día: si van al final, bajan al pie del menú.
  const daily = routes.findLastIndex((each) => each !== 'guide' && each !== 'settings');
  const starts = groupStarts(routes);
  const tail = daily < routes.length - 1 ? daily + 1 : -1;
  useNumberKeys(routes);
  useOpenFromNotice();
  useRelease();
  useKeepFocus();
  const previous = useRef(route);
  const title = t(`nav.${route}`);
  const Page = PAGES[route];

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
              {routes.map((each, at) => (
                <li key={each} data-tail={at === tail || undefined}>
                  {starts.has(each) && (
                    <span className={styles['group']}>{t(`nav.group.${starts.get(each)!}`)}</span>
                  )}
                  <a
                    className={styles['link']}
                    href={href(each)}
                    aria-current={each === route ? 'page' : undefined}
                    // El globo solo hace falta con el nombre oculto: si no, tapa el enlace de debajo.
                    onPointerEnter={({ currentTarget }) => {
                      const hidden = (currentTarget.lastElementChild?.clientWidth ?? 0) <= 1;
                      currentTarget.title = hidden ? t(`nav.${each}`) : '';
                      preload(each);
                    }}
                    onFocus={() => preload(each)}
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
          {!blocked && <DataNotice />}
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
                  {blocked ? (
                    <ConfigBlocked problem={blocked} dir={settings?.configDir ?? null} />
                  ) : (
                    <Page />
                  )}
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
