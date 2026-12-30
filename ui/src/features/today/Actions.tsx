/** Las tres cosas por las que empezar, unidas por una órbita: la luna marca la primera. */
import { useTranslation } from 'react-i18next';
import { useRepos } from '../../app/queries';
import { href } from '../../app/router';
import { useSession } from '../../app/session';
import type { InboxItem } from '../../bindings/InboxItem';
import { Button } from '../../components/Button';
import { RepoName } from '../../components/RepoName';
import { Why } from '../help/Help';
import { useOwner } from '../owner/scope';
import { NO_FILTERS } from '../repos/defaults';
import { itemKey } from './sections';
import { recommend, type Action } from './recommend';
import styles from './Actions.module.css';

const SHOWN = 3;
const NAMED = 2;

function Where({ action }: { action: Action }) {
  const { t } = useTranslation();
  // Sin Dependabot son decenas y ninguno pesa más que otro: con el número basta.
  if (action.kind === 'dependabot' || action.repos.length === 0) {
    return null;
  }
  const rest = action.repos.length - NAMED;
  return (
    <p className={styles['where']}>
      {action.repos.slice(0, NAMED).map(({ owner, name, count }) => (
        <span key={`${owner}/${name}`} className={styles['repo']}>
          <RepoName owner={owner} name={name} />
          {action.count > 1 && <span className={styles['tally']}> ({count})</span>}
        </span>
      ))}
      {rest > 0 && <span>{t('plan.more', { count: rest })}</span>}
    </p>
  );
}

/** Las tres por las que empezar, sobre lo que se ve del propietario elegido. */
export function useActions(items: readonly InboxItem[]): Action[] {
  const { shows } = useOwner();
  const repos = useRepos().data?.repos ?? [];
  return recommend(
    items,
    repos.filter(({ repo }) => shows(repo.owner)),
  ).slice(0, SHOWN);
}

export function Actions({
  actions,
  detailOpen,
  onOpen,
}: {
  actions: readonly Action[];
  /** Con un detalle abierto, el botón principal es el suyo. */
  detailOpen: boolean;
  onOpen: (key: string) => void;
}) {
  const { t } = useTranslation();
  const session = useSession();
  if (actions.length === 0) {
    return null;
  }
  const start = ({ first }: Action) => {
    if (first) {
      onOpen(itemKey(first));
      return;
    }
    session.set('repos.filters', { ...NO_FILTERS, quick: 'unwatched' });
    session.set('page.repos', 0);
    window.location.hash = href('repos');
  };
  return (
    <section className={styles['plan']} aria-labelledby="plan">
      <h2 id="plan">{t('plan.title')}</h2>
      <ol className={styles['steps']}>
        {actions.map((action, index) => {
          const text = action.appKeys ? 'appKeys' : action.kind;
          const title = t(`plan.${text}.title`, { count: action.count });
          const button = t(`plan.${action.kind}.button`, { count: action.count });
          return (
            <li key={action.kind} className={styles['step']}>
              <span className={styles['number']} aria-hidden="true">
                {index + 1}
              </span>
              <div className={styles['text']}>
                <h3>
                  {title}
                  {action.repos.length > 1 &&
                    action.kind !== 'dependabot' &&
                    ` ${t('plan.in', { count: action.repos.length })}`}
                </h3>
                <Why>{t(`plan.${text}.why`)}</Why>
                <Where action={action} />
              </div>
              <Button
                variant={index === 0 && !detailOpen ? 'primary' : 'secondary'}
                // Empieza por el texto visible, para quien maneja la pantalla con la voz.
                aria-label={`${button}: ${title}`}
                onClick={() => start(action)}
              >
                {button}
              </Button>
            </li>
          );
        })}
      </ol>
    </section>
  );
}
