import { Suspense, lazy, useDeferredValue, useEffect, useState, useSyncExternalStore } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { useRepos, useToday } from '../../app/queries';
import { useSession, useSessionState } from '../../app/session';
import type { InboxItem } from '../../bindings/InboxItem';
import type { TodayReport } from '../../bindings/TodayReport';
import { useInterface } from '../../app/remember';
import { showIndex } from '../../components/pages';
import { QueryView } from '../../components/QueryView';
import { Loading } from '../../components/States';
import { useSelection } from '../detail/selection';
import { AllHidden } from '../owner/OwnerSelect';
import { useOwner } from '../owner/scope';
import { Planet } from '../../components/Icon';
import { Actions, useActions } from './Actions';
import { PrioritySection } from './PrioritySection';
import { LazyPostponed, LazyUndo } from './lazy';
import { isFiltering, matches, NO_TODAY_FILTERS, type TodayFilters } from './filters';
import {
  itemKey,
  itemOwner,
  itemPlace,
  itemRepo,
  itemText,
  keepItems,
  scopeItems,
  sections,
  useGrouping,
} from './sections';
import styles from './Today.module.css';

// Solo hacen falta en el primer uso: no van en la carga inicial.
const Onboarding = lazy(async () => ({
  default: (await import('../accounts/Onboarding')).Onboarding,
}));
// Ni los filtros ni el detalle hacen falta para la primera pintura.
const Filters = lazy(async () => ({ default: (await import('./SearchBar')).Filters }));
const loadDetail = () => import('./TodayDetail');
const TodayDetail = lazy(async () => ({ default: (await loadDetail()).TodayDetail }));
const ConnectDialog = lazy(async () => ({
  default: (await import('../accounts/ConnectDialog')).ConnectDialog,
}));

function Inbox({ report }: { report: TodayReport }) {
  const { t } = useTranslation();
  const session = useSession();
  const { pageSize } = useInterface();
  const owner = useOwner();
  // Se trae ya pintada la bandeja: al abrir un elemento no hay que esperar.
  useEffect(() => {
    void loadDetail();
  }, []);
  const { data, allGood } = report;
  // La cifra va en la línea del título de la pantalla, que lo pone `App`.
  // En el primer pintado aún no está; React vuelve a mirarlo al montar.
  const aside = useSyncExternalStore(noChanges, () => document.getElementById('title-aside'));
  const { t: translate } = useTranslation();
  const [filters, setFilters] = useSessionState('today.filters', NO_TODAY_FILTERS);
  // Escribir va primero; la bandeja se rehace después.
  const applied = useDeferredValue(filters);
  const labels = new Map(useRepos().data?.repos.map(({ repo }) => [repo.id, repo.labels]));
  const passes = (item: InboxItem, wanted: TodayFilters = applied) => {
    const repo = itemRepo(item);
    // También se busca por la librería y por la ruta del secreto.
    const named =
      item.kind === 'dependencyAlert'
        ? item.package
        : item.kind === 'leakedSecret'
          ? (item.path ?? `#${item.number}`)
          : '';
    return matches(
      item,
      wanted,
      `${itemPlace(item)} ${named} ${itemText(item, translate)}`,
      repo ? (labels.get(repo.id) ?? []) : [],
    );
  };
  const scoped = scopeItems(report.items, report.priorities, owner.shows);
  const { items, priorities } = keepItems(scoped.items, scoped.priorities, (item) => passes(item));
  const counted = keepItems(scoped.items, scoped.priorities, (item) =>
    passes(item, { ...applied, priority: '', only: 'all' }),
  );
  const [highBy] = useGrouping('highAlert');
  const [criticalBy] = useGrouping('criticalAlert');
  const found = sections(items, priorities, { highAlert: highBy, criticalAlert: criticalBy });
  // Lo de arriba no depende del filtro: así el campo no se mueve al escribir.
  const pending = scoped.items.length;
  const actions = useActions(scoped.items);
  const recommended = new Set(actions.map((action) => action.priority));
  const others = report.items.length - scoped.items.length;
  const apart = report.postponed.filter(({ item }) => owner.shows(itemOwner(item)));
  const postponed = apart.filter(({ item }) => passes(item));
  const filtering = owner.selected !== '';
  const searching = isFiltering(applied);

  const all = found.flatMap(({ priority, groups }) =>
    groups.flatMap((group, groupIndex) =>
      group.items.map((item, index) => ({
        key: itemKey(item),
        item,
        priority,
        group,
        groupIndex,
        index,
      })),
    ),
  );
  const selection = useSelection(
    'today',
    all.map(({ key }) => key),
    (key) => {
      const target = all.find((each) => each.key === key);
      if (!target) {
        return;
      }
      const { priority, group, groupIndex, index } = target;
      showIndex(session, `today.${priority}`, groupIndex, pageSize);
      if (group.items.length > 1) {
        session.set(`today.open.${priority}.${group.key}`, true);
        showIndex(session, `today.${priority}.${group.key}`, index, pageSize);
      }
    },
  );

  const changeFilters = (next: TodayFilters) => {
    // Otra lista: a la primera página y sin detalle abierto.
    session.forget('page.today');
    session.forget('detail.today');
    setFilters(next);
  };

  const openFirst = (key: string) => {
    // Si el filtro lo esconde, se quita.
    const hidden = !all.some((each) => each.key === key);
    if (hidden) {
      changeFilters(NO_TODAY_FILTERS);
    }
    // Pulsar otra vez la recomendación no cierra lo que ya está abierto.
    if (hidden || selection.selected !== key) {
      selection.open(key);
    }
  };

  // Filtrando por propietario nunca se dice «todo bien»: solo que ahí no hay nada.
  let verdict: string;
  if (pending > 0) {
    verdict = t('today.pending', { count: pending });
  } else if (!data.complete) {
    verdict = t('today.unknown');
  } else if (apart.length > 0) {
    // Con algo apartado nunca es «todo bien».
    verdict = t('today.only_postponed', { count: apart.length });
  } else if (filtering) {
    verdict = t('today.nothingHere');
  } else if (data.hiddenOwners > 0) {
    // Con propietarios ocultos nunca un «todo bien» sin matiz.
    verdict = t('today.allGoodShown');
  } else {
    verdict = t(allGood ? 'today.allGood' : 'today.unknown');
  }

  const status = (
    <p className={styles[pending > 0 ? 'count' : 'headline']} role="status">
      {verdict}
    </p>
  );

  return (
    <>
      {pending > 0 && aside && createPortal(status, aside)}
      <div className={styles['today']}>
        <div className={styles['verdict']}>
          {pending === 0 && <Planet />}
          {pending === 0 && status}
          {others > 0 && <p>{t('today.elsewhere', { count: others })}</p>}
          {pending > 0 && apart.length > 0 && (
            <p>{t('today.postponed', { count: apart.length })}</p>
          )}
          {!report.postponedReadable && <p role="alert">{t('postpone.unreadable')}</p>}
          <LazyUndo />
        </div>
        <Actions actions={actions} onOpen={openFirst} />
        <Suspense>
          <Filters
            searchable={report.items.length + report.postponed.length > 0}
            filters={filters}
            shown={items.length}
            total={pending}
            totals={scoped.priorities}
            shownByPriority={counted.priorities}
            data={data}
            onChange={changeFilters}
          />
        </Suspense>
        <div className={styles['sections']} data-filtering={searching || undefined}>
          {searching && items.length === 0 && <p role="status">{t('today.noMatch')}</p>}
          {found.map((section) => (
            <PrioritySection
              key={section.priority}
              section={section}
              recommended={recommended.has(section.priority)}
              selection={selection}
            />
          ))}
          {postponed.length > 0 && <LazyPostponed entries={postponed} />}
        </div>
      </div>
      {selection.selected !== null && (
        <Suspense>
          <TodayDetail
            found={all.find((each) => each.key === selection.selected)}
            selection={selection}
          />
        </Suspense>
      )}
    </>
  );
}

const noChanges = () => () => {};

export function TodayPage() {
  // El diálogo vive fuera de la guía de primer uso: al conectar, la guía desaparece y el resultado tiene que verse.
  const [connecting, setConnecting] = useState(false);
  return (
    <>
      <QueryView query={useToday()}>
        {(report) =>
          report.data.sources.length === 0 && report.data.hiddenOwners > 0 ? (
            <AllHidden />
          ) : report.data.sources.length === 0 ? (
            <Suspense fallback={<Loading />}>
              <Onboarding onConnect={() => setConnecting(true)} />
            </Suspense>
          ) : (
            <Inbox report={report} />
          )
        }
      </QueryView>
      {connecting && (
        <Suspense>
          <ConnectDialog onClose={() => setConnecting(false)} />
        </Suspense>
      )}
    </>
  );
}
