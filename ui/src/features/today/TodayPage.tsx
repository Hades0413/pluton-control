import { lazy, Suspense, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { DataNotice } from '../../app/DataNotice';
import { useToday } from '../../app/queries';
import { useSession } from '../../app/session';
import type { TodayReport } from '../../bindings/TodayReport';
import { showIndex } from '../../components/pages';
import { QueryView } from '../../components/QueryView';
import { Loading } from '../../components/States';
import { useSelection } from '../detail/selection';
import { AllHidden } from '../owner/OwnerSelect';
import { useOwner } from '../owner/scope';
import { PrioritySection } from './PrioritySection';
import { LazyPostponed, LazyUndo } from './lazy';
import { itemKey, itemOwner, scopeItems, sections } from './sections';
import { Ledger } from './Ledger';
import { TodayDetail } from './TodayDetail';
import styles from './Today.module.css';

// Solo hacen falta en el primer uso: no van en la carga inicial.
const Onboarding = lazy(async () => ({
  default: (await import('../accounts/Onboarding')).Onboarding,
}));
const ConnectDialog = lazy(async () => ({
  default: (await import('../accounts/ConnectDialog')).ConnectDialog,
}));

function Inbox({ report }: { report: TodayReport }) {
  const { t } = useTranslation();
  const session = useSession();
  const owner = useOwner();
  const { data, allGood } = report;
  const { items, priorities } = scopeItems(report.items, report.priorities, owner.shows);
  const found = sections(items, priorities);
  const others = report.items.length - items.length;
  const postponed = report.postponed.filter(({ item }) => owner.shows(itemOwner(item)));
  const filtering = owner.selected !== '';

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
      showIndex(session, `today.${priority}`, groupIndex);
      if (group.items.length > 1) {
        session.set(`today.open.${priority}.${group.key}`, true);
        showIndex(session, `today.${priority}.${group.key}`, index);
      }
    },
  );

  // Filtrando por propietario nunca se dice «todo bien»: solo que ahí no hay nada.
  let verdict: string;
  if (items.length > 0) {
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
      <div className={styles['verdict']}>
        <p className={styles['headline']} role="status">
          {verdict}
        </p>
        {others > 0 && <p>{t('today.elsewhere', { count: others })}</p>}
        {items.length > 0 && postponed.length > 0 && (
          <p>{t('today.postponed', { count: postponed.length })}</p>
        )}
        {!report.postponedReadable && <p role="alert">{t('postpone.unreadable')}</p>}
        <LazyUndo />
        <DataNotice data={data} />
      </div>
      <div className={styles['board']}>
        <div className={styles['columns']}>
          <Ledger priorities={priorities} complete={data.complete} />
          <div className={styles['sections']}>
            {found.map((section) => (
              <PrioritySection key={section.priority} section={section} selection={selection} />
            ))}
            {postponed.length > 0 && <LazyPostponed entries={postponed} />}
          </div>
        </div>
      </div>
      <TodayDetail
        found={all.find((each) => each.key === selection.selected)}
        selection={selection}
      />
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
