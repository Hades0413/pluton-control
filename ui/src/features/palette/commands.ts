/**
 * Lo que se puede hacer desde la paleta. Solo ir, mirar, actualizar y cambiar de apariencia: nada que borre,
 * desconecte o excluya.
 */
import { useTranslation } from 'react-i18next';
import {
  useAssistant,
  useRefreshCore,
  useRepos,
  useSettings,
  useStoreSettings,
  useThemes,
} from '../../app/queries';
import { useInterface } from '../../app/remember';
import { href, ROUTES, type Route } from '../../app/router';
import { useSession } from '../../app/session';
import { REPO_KEY, useLocalRepos } from '../git/queries';
import { openRepo } from '../git/tools/bus';
import { useTransport } from '../../transport/transport';
import { useOwner, OWNER_KEY } from '../owner/scope';
import { NO_FILTERS, REPO_RULES, REPO_VIEWS } from '../repos/filters';
import { chooseTheme } from '../themes/choose';
import { BUILT_IN_THEMES } from '../themes/tokens';
import { NO_TODAY_FILTERS, TODAY_RULES, TODAY_VIEWS } from '../today/filters';
import { restore } from '../views/views';

export const GROUPS = ['go', 'actions', 'views', 'repos', 'local', 'owners', 'themes'] as const;
export type Group = (typeof GROUPS)[number];

/** `message`: queda abierta diciéndolo. `focus`: a dónde va el foco al cerrar, en vez de a quien la abrió. */
export type Done = { message: string } | { focus: string | null };

export interface Command {
  id: string;
  group: Group;
  label: string;
  /** Más palabras por las que se encuentra. */
  keywords?: string;
  run: () => Done | Promise<Done>;
}

function navigate(route: Route): void {
  window.location.hash = href(route);
}

export function useCommands(): Command[] {
  const { t } = useTranslation();
  const transport = useTransport();
  const session = useSession();
  const owner = useOwner();
  const refresh = useRefreshCore();
  const store = useStoreSettings();
  const settings = useSettings().data;
  const assistant = useAssistant().data?.enabled === true;
  const { views } = useInterface();
  // Con las exclusiones ilegibles no se nombra nada de lo que quede en caché.
  const blocked = Boolean(settings?.labelsProblem);
  const cached = useRepos().data?.repos ?? [];
  const repos = blocked ? [] : cached;
  const themes = useThemes().data?.themes ?? [];
  const local = useLocalRepos(60_000).data?.repos ?? [];

  /** Cambia de pantalla; en la misma, el foco va a `focus`. */
  const go = (route: Route, focus: string | null = 'h1'): Done => {
    const same = window.location.hash === href(route);
    navigate(route);
    return { focus: same || focus !== 'h1' ? focus : null };
  };

  const screens: Command[] = ROUTES.filter((route) => route !== 'assistant' || assistant).map(
    (route) => ({
      id: `go:${route}`,
      group: 'go',
      label: t('palette.goTo', { name: t(`nav.${route}`) }),
      run: () => go(route),
    }),
  );

  const actions: Command[] = [
    {
      id: 'refresh',
      group: 'actions',
      label: t('sync.now'),
      run: async () => {
        const { accepted, retryAfterSecs } = await transport.syncNow();
        void refresh('activity');
        return accepted
          ? { focus: null }
          : { message: t('sync.tooSoon', { count: retryAfterSecs }) };
      },
    },
  ];

  const apply = (screen: 'today' | 'repos', values: Record<string, string>): Done => {
    session.forget('detail.');
    session.forget('page.');
    if (screen === 'today') {
      session.set('today.filters', restore(values, NO_TODAY_FILTERS, TODAY_RULES));
    } else {
      session.set('repos.filters', restore(values, NO_FILTERS, REPO_RULES));
    }
    return go(screen);
  };
  const saved: Command[] = [
    ...TODAY_VIEWS.map(({ id, filters }) => ({
      screen: 'today' as const,
      name: t(`views.factory.${id}`),
      filters,
    })),
    ...REPO_VIEWS.map(({ id, filters }) => ({
      screen: 'repos' as const,
      name: t(`views.factory.${id}`),
      filters,
    })),
    ...views,
  ].map(({ screen, name, filters }) => ({
    id: `view:${screen}:${name}`,
    group: 'views',
    label: t('palette.view', { name, screen: t(`nav.${screen}`) }),
    run: () =>
      apply(
        screen,
        Object.fromEntries(
          Object.entries(filters).flatMap(([key, value]) =>
            value === undefined ? [] : [[key, value]],
          ),
        ),
      ),
  }));

  // Solo los que el núcleo devuelve: ni excluidos ni ocultos.
  const repositories: Command[] = repos.map(({ repo }) => ({
    id: `repo:${repo.id}`,
    group: 'repos',
    label: `${repo.owner}/${repo.name}`,
    run: () => {
      // Que la lista lo contenga: sin filtros y con su propietario a la vista.
      if (!owner.shows(repo.owner)) {
        session.set(OWNER_KEY, '');
      }
      session.forget('repos.');
      session.forget('page.');
      const done = go('repos', '[data-panel]');
      session.set('detail.repos', repo.id);
      return done;
    },
  }));

  const folders: Command[] = local.map(({ id, name }) => ({
    id: `local:${id}`,
    group: 'local',
    label: t('git.palette.open', { name }),
    run: () => {
      session.set(REPO_KEY, id);
      return go('git');
    },
  }));

  // Con un repositorio abierto y a la vista, lo que se hace con él.
  const opened = window.location.hash === href('git') ? openRepo() : null;
  const gitActions: Command[] = (opened?.available() ?? []).map((command) => ({
    id: `git:${command}`,
    group: 'actions',
    label: t('git.palette.action', {
      action: t(`git.palette.actions.${command}`),
      name: opened!.name,
    }),
    keywords: 'git',
    run: () => {
      // Cuando la paleta ya se ha cerrado: un diálogo no se abre encima de otro.
      setTimeout(() => opened!.run(command));
      return { focus: null };
    },
  }));

  const owners: Command[] =
    blocked || owner.owners.length < 2
      ? []
      : ['', ...owner.owners].map((name) => ({
          id: `owner:${name}`,
          group: 'owners',
          label: name ? t('palette.owner', { name }) : t('palette.allOwners'),
          run: () => {
            owner.select(name);
            return { focus: null };
          },
        }));

  const custom = settings?.preferences.customTheme ?? null;
  const theme = (choice: Parameters<typeof chooseTheme>[2], name: string): Command => ({
    id: `theme:${choice}`,
    group: 'themes',
    label: t('palette.theme', { name }),
    run: async () => {
      await chooseTheme(transport, custom, choice, store);
      return { focus: null };
    },
  });
  const appearance: Command[] = [
    ...BUILT_IN_THEMES.map((each) => theme(each, t(`preferences.themes.${each}`))),
    ...themes.flatMap((file) => (file.theme ? [theme(`custom:${file.id}`, file.theme.name)] : [])),
  ];

  return [
    ...screens,
    ...actions,
    ...gitActions,
    ...saved,
    ...repositories,
    ...folders,
    ...owners,
    ...appearance,
  ];
}
