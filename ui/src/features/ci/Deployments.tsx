import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
import type { RepoDeployments } from '../../bindings/RepoDeployments';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { DisclosureButton } from '../../components/Disclosure';
import { List } from '../../components/List';
import { OpenLink } from '../../components/OpenLink';
import { Empty } from '../../components/States';
import styles from './Run.module.css';
import { DEPLOYMENT_TONES } from './status';

const fullName = ({ repo }: RepoDeployments) => `${repo.owner}/${repo.name}`;

/** Por qué no hay entornos que enseñar. Cada motivo es distinto. */
const REASONS = ['noPermission', 'unavailable', 'notSynced', 'none'] as const;

function reason({ environments }: RepoDeployments): (typeof REASONS)[number] | null {
  if (environments.state !== 'known') {
    return environments.state;
  }
  return environments.value.length === 0 ? 'none' : null;
}

const failed = ({ environments }: RepoDeployments) =>
  environments.state === 'known' &&
  environments.value.some(({ state }) => DEPLOYMENT_TONES[state] === 'danger');

function Environments({ item }: { item: RepoDeployments }) {
  const { t } = useTranslation();
  const name = fullName(item);
  return (
    <div className={styles['deployment']}>
      <p className={styles['line']}>
        <span className={styles['title']}>{name}</span>
        <Age at={item.updatedAt} />
      </p>
      <ul className={styles['where']}>
        {item.environments.state === 'known' &&
          item.environments.value.map((deployment) => (
            <li key={deployment.id} className={styles['line']}>
              <Badge tone={DEPLOYMENT_TONES[deployment.state]}>
                {deployment.environment}: {t(`deployment.${deployment.state}`)}
              </Badge>
              <span className={styles['mono']}>{deployment.version}</span>
              <span className={styles['muted']}>
                {deployment.actor}, <Age at={deployment.createdAt} />
              </span>
              <OpenLink url={deployment.url} subject={`${name} ${deployment.environment}`} />
            </li>
          ))}
      </ul>
    </div>
  );
}

export function Deployments({ deployments }: { deployments: readonly RepoDeployments[] }) {
  const { t } = useTranslation();
  const [open, setOpen] = useSessionState('ci.withoutDeployments', false);
  const deployed = deployments
    .filter((item) => reason(item) === null)
    .sort((a, b) => Number(failed(b)) - Number(failed(a)));
  const rest = REASONS.map((each) => ({
    reason: each,
    repos: deployments.filter((item) => reason(item) === each).map(fullName),
  })).filter(({ repos }) => repos.length > 0);

  return (
    <section className={styles['section']} aria-labelledby="deployments">
      <h2 id="deployments">{t('ci.deployments')}</h2>
      {deployed.length === 0 ? (
        <Empty>{t('ci.noDeploymentsAtAll')}</Empty>
      ) : (
        <List
          id="deployments"
          label={t('ci.deployments')}
          items={deployed}
          itemKey={({ repo }) => repo.id}
          pageSize={20}
        >
          {(item) => <Environments item={item} />}
        </List>
      )}
      {rest.length > 0 && (
        <div>
          <DisclosureButton open={open} onClick={() => setOpen(!open)}>
            {rest
              .map(({ reason: each, repos }) => t(`ci.without.${each}`, { count: repos.length }))
              .join(', ')}
          </DisclosureButton>
          {open && (
            <dl className={styles['without']}>
              {rest.map(({ reason: each, repos }) => (
                <div key={each}>
                  <dt>{t(`ci.reason.${each}`)}</dt>
                  <dd>{repos.join(', ')}</dd>
                </div>
              ))}
            </dl>
          )}
        </div>
      )}
    </section>
  );
}
