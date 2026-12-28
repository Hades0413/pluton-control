import { useTranslation } from 'react-i18next';
import type { ConfigProblem } from '../bindings/ConfigProblem';
import { ProblemText } from '../components/ProblemText';
import styles from './App.module.css';
import { href } from './router';

/** Lo que se ve en vez de los datos mientras `labels.toml` no se pueda usar. */
export function ConfigBlocked({ problem, dir }: { problem: ConfigProblem; dir: string | null }) {
  const { t } = useTranslation();
  return (
    <div className={styles['notice']} role="alert">
      <p>
        <ProblemText problem={problem} />
      </p>
      <p>{t('config.blocked')}</p>
      {dir !== null && <p>{t('config.folder', { dir })}</p>}
      <a href={href('settings')}>{t('accounts.goToSettings')}</a>
    </div>
  );
}
