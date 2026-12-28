import { lazy, Suspense, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { DataNotice } from '../../app/DataNotice';
import { useToday } from '../../app/queries';
import { QueryView } from '../../components/QueryView';
import { Loading } from '../../components/States';
import { PrioritySection } from './PrioritySection';
import { sections } from './sections';
import { Ledger } from './Ledger';
import styles from './Today.module.css';

// Solo hacen falta en el primer uso: no van en la carga inicial.
const Onboarding = lazy(async () => ({
  default: (await import('../accounts/Onboarding')).Onboarding,
}));
const ConnectDialog = lazy(async () => ({
  default: (await import('../accounts/ConnectDialog')).ConnectDialog,
}));

export function TodayPage() {
  const { t } = useTranslation();
  // El diálogo vive fuera de la guía de primer uso: al conectar, la guía desaparece y el resultado tiene que verse.
  const [connecting, setConnecting] = useState(false);
  return (
    <>
      <QueryView query={useToday()}>
        {({ items, priorities, allGood, data }) => {
          if (data.sources.length === 0) {
            return (
              <Suspense fallback={<Loading />}>
                <Onboarding onConnect={() => setConnecting(true)} />
              </Suspense>
            );
          }
          const found = sections(items, priorities);
          return (
            <>
              <div className={styles['verdict']}>
                <p className={styles['headline']} role="status">
                  {items.length > 0
                    ? t('today.pending', { count: items.length })
                    : t(allGood ? 'today.allGood' : 'today.unknown')}
                </p>
                <DataNotice data={data} />
              </div>
              <div className={styles['board']}>
                <div className={styles['columns']}>
                  <Ledger priorities={priorities} complete={data.complete} />
                  <div className={styles['sections']}>
                    {found.map((section) => (
                      <PrioritySection key={section.priority} section={section} />
                    ))}
                  </div>
                </div>
              </div>
            </>
          );
        }}
      </QueryView>
      {connecting && (
        <Suspense>
          <ConnectDialog onClose={() => setConnecting(false)} />
        </Suspense>
      )}
    </>
  );
}
