/** «Repos» y sus tres vistas: cómo está cada uno, qué cumple del estándar y cuáles sobran. */
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
import { Tabs } from '../../components/Tabs';
import { ReposPage } from '../repos/ReposPage';
import { AuditView } from './AuditView';
import { CleanupView } from './CleanupView';

export const REPOS_VIEW_KEY = 'repos.view';
const VIEWS = ['health', 'audit', 'cleanup'] as const;
export type ReposView = (typeof VIEWS)[number];

export function ReposHub() {
  const { t } = useTranslation();
  const [view, setView] = useSessionState<ReposView>(REPOS_VIEW_KEY, 'health');
  return (
    <>
      <Tabs
        label={t('audit.views.label')}
        value={view}
        options={VIEWS.map((each) => [each, t(`audit.views.${each}`)] as const)}
        onChange={setView}
      />
      {view === 'health' && <ReposPage />}
      {view === 'audit' && <AuditView />}
      {view === 'cleanup' && <CleanupView />}
    </>
  );
}
