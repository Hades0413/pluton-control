/** «Repos» y sus tres vistas: cómo está cada uno, qué cumple del estándar y cuáles sobran. */
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
import { ReposPage } from '../repos/ReposPage';
import { AuditView } from './AuditView';
import styles from './Audit.module.css';
import { CleanupView } from './CleanupView';

export const REPOS_VIEW_KEY = 'repos.view';
const VIEWS = ['health', 'audit', 'cleanup'] as const;
export type ReposView = (typeof VIEWS)[number];

export function ReposHub() {
  const { t } = useTranslation();
  const [view, setView] = useSessionState<ReposView>(REPOS_VIEW_KEY, 'health');
  return (
    <>
      <div className={styles['views']} role="group" aria-label={t('audit.views.label')}>
        {VIEWS.map((each) => (
          <button
            key={each}
            type="button"
            className={styles['view']}
            aria-pressed={each === view}
            onClick={() => setView(each)}
          >
            {t(`audit.views.${each}`)}
          </button>
        ))}
      </div>
      {view === 'health' && <ReposPage />}
      {view === 'audit' && <AuditView />}
      {view === 'cleanup' && <CleanupView />}
    </>
  );
}
