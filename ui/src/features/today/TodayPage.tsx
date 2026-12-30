import { lazy, Suspense, useDeferredValue, useEffect, useState } from 'react';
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
import { Actions } from './Actions';
import { PrioritySection } from './PrioritySection';
import { LazyPostponed, LazyUndo } from './lazy';
import { isFiltering, matches, NO_TODAY_FILTERS } from './filters';
import {
  itemKey,
  itemOwner,
  itemPlace,
  itemRepo,
  itemText,
  keepItems,
  scopeItems,
  sections,
} from './sections';
import { Ledger } from './Ledger';
import styles from './Today.module.css';

// Solo hacen falta en el primer uso: no van en la carga inicial.
const Onboarding = lazy(async () => ({
  default: (await import('../accounts/Onboarding')).Onboarding,
}));
// Ni la búsqueda ni el detalle hacen falta para la primera pintura.
const SearchBar = lazy(async () => ({ default: (await import('./SearchBar')).SearchBar }));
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
  const { t: translate } = useTranslation();
  const [filters, setFilters] = useSessionState('today.filters', NO_TODAY_FILTERS);
  // Escribir va primero; la bandeja se rehace después.
  const applied = useDeferredValue(filters);
  const labels = new Map(useRepos().data?.repos.map(({ repo }) => [repo.id, repo.labels]));
  const passes = (item: InboxItem) => {
    const repo = itemRepo(item);
    const named = item.kind === 'dependencyAlert' ? item.package : '';
    return matches(
      item,
      applied,
      `${itemPlace(item)} ${named} ${itemText(item, translate)}`,
      repo ? (labels.get(repo.id) ?? []) : [],
    );
  };
  const scoped = scopeItems(report.items, report.priorities, owner.shows);
  const { items, priorities } = keepItems(scoped.items, scoped.priorities, passes);
  const found = sections(items, priorities);
  const others = report.items.length - scoped.items.length;
  const postponed = report.postponed.filter(
    ({ item }) => owner.shows(itemOwner(item)) && passes(item),
  );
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

  const openFirst = (key: string) => {
    // Pulsar otra vez la recomendación no cierra lo que ya está abierto.
    if (selection.selected !== key) {
      selection.open(key);
    }
  };

  // Filtrando por propietario nunca se dice «todo bien»: solo que ahí no hay nada.
  let verdict: string;
  if (searching && items.length === 0) {
    // Buscando tampoco: lo que no coincide sigue ahí.
    verdict = t('today.noMatch');
  } else if (items.length > 0) {
    verdict = t('today.pending', { count: items.length });
  } else if (!data.complete) {
    verdict = t('today.unknown');
  } else if (postponed.length > 0) {
    // Con algo apartado nunca es «todo bien».
    verdict = t('today.only_postponed', { count: postponed.length });
  } else if (filtering) {
    verdict = t('today.nothingHere');
  } else if (data.hiddenOwners > 0) {
    // Con propietarios ocultos nunca un «todo bien» sin matiz.
    verdict = t('today.allGoodShown');
  } else {
    verdict = t(allGood ? 'today.allGood' : 'today.unknown');
  }

  return (
    <>
      <div className={styles['today']}>
        {report.items.length + report.postponed.length > 0 && (
          <Suspense>
            <SearchBar
              filters={filters}
              shown={items.length}
              total={scoped.items.length}
              onChange={(next) => {
                // Otra lista: a la primera página y sin detalle abierto.
                session.forget('page.today');
                session.forget('detail.today');
                setFilters(next);
              }}
            />
          </Suspense>
        )}
        {/* Buscando no se recomienda por dónde empezar: sería solo de una parte. */}
        {items.length > 0 && !searching && <Actions items={items} onOpen={openFirst} />}
        <div className={styles['verdict']}>
          {items.length === 0 && !searching && <Planet />}
          <p className={styles[items.length > 0 ? 'count' : 'headline']} role="status">
            {verdict}
          </p>
          {others > 0 && !searching && <p>{t('today.elsewhere', { count: others })}</p>}
          {items.length > 0 && postponed.length > 0 && (
            <p>{t('today.postponed', { count: postponed.length })}</p>
          )}
          {!report.postponedReadable && <p role="alert">{t('postpone.unreadable')}</p>}
          <LazyUndo />
        </div>
        <Ledger priorities={priorities} complete={data.complete} />
        <div className={styles['sections']}>
          {found.map((section) => (
            <PrioritySection key={section.priority} section={section} selection={selection} />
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
