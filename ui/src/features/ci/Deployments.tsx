import { useTranslation } from 'react-i18next';
import { useSession, useSessionState } from '../../app/session';
import type { Deployment } from '../../bindings/Deployment';
import type { RepoDeployments } from '../../bindings/RepoDeployments';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { DisclosureButton } from '../../components/Disclosure';
import type { Selection } from '../detail/selection';
import { List } from '../../components/List';
import { SearchableNames } from '../../components/NameList';
import { useInterface } from '../../app/remember';
import { showIndex } from '../../components/pages';
import { RepoName } from '../../components/RepoName';
import { RowButton } from '../../components/RowButton';
import { Explain, Why } from '../help/Help';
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

export const deploymentKey = (id: string) => `dep:${id}`;

function Environments({ item, selection }: { item: RepoDeployments; selection: Selection }) {
  const { t } = useTranslation();
  return (
    <div className={styles['deployment']}>
      <p className={`${styles['line']} ${styles['repoLine']}`}>
        <span className={styles['title']}>
          <RepoName owner={item.repo.owner} name={item.repo.name} />
        </span>
        <Age at={item.updatedAt} />
      </p>
      <ul className={styles['where']}>
        {environmentsOf(item).map((deployment) => (
          <li
            key={deployment.id}
            className={`${styles['line']} ${styles['environment']}`}
            data-clickable=""
            data-selected={selection.selected === deploymentKey(deployment.id) ? '' : undefined}
          >
            <RowButton
              rowKey={deploymentKey(deployment.id)}
              selected={selection.selected === deploymentKey(deployment.id)}
              onOpen={() => selection.open(deploymentKey(deployment.id))}
            >
              <Badge tone={DEPLOYMENT_TONES[deployment.state]}>
                {deployment.environment}: {t(`deployment.${deployment.state}`)}
              </Badge>
            </RowButton>
            <span className={styles['mono']}>{deployment.version}</span>
            <span className={styles['muted']}>{deployment.actor}</span>
            <span className={styles['when']}>
              <Age at={deployment.createdAt} />
            </span>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** Los repositorios con despliegues, con los fallidos delante. */
export function deployedRepos(deployments: readonly RepoDeployments[]): RepoDeployments[] {
  return deployments
    .filter((item) => reason(item) === null)
    .sort((a, b) => Number(failed(b)) - Number(failed(a)));
}

const failing = ({ state }: Deployment) => DEPLOYMENT_TONES[state] === 'danger';

/** Dentro de un repositorio, también lo que falla primero. */
export function environmentsOf(item: RepoDeployments): Deployment[] {
  return item.environments.state === 'known'
    ? [...item.environments.value].sort((a, b) => Number(failing(b)) - Number(failing(a)))
    : [];
}

/** El orden de los despliegues en pantalla y cómo llevar la lista a uno. */
export function useDeploymentRows(deployments: readonly RepoDeployments[]) {
  const session = useSession();
  const { pageSize } = useInterface();
  const rows = deployedRepos(deployments).flatMap((item, index) =>
    environmentsOf(item).map((deployment) => ({
      key: deploymentKey(deployment.id),
      deployment,
      name: fullName(item),
      index,
    })),
  );
  return {
    rows,
    reveal: (key: string) => {
      const found = rows.find((row) => row.key === key);
      if (found) {
        showIndex(session, 'deployments', found.index, pageSize);
      }
    },
  };
}

export function Deployments({
  deployments,
  selection,
}: {
  deployments: readonly RepoDeployments[];
  selection: Selection;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useSessionState('ci.withoutDeployments', false);
  const deployed = deployedRepos(deployments);
  const rest = REASONS.map((each) => ({
    reason: each,
    repos: deployments.filter((item) => reason(item) === each),
  })).filter(({ repos }) => repos.length > 0);

  return (
    <section className={styles['section']} aria-labelledby="deployments">
      <div className={styles['heading']}>
        <h2 id="deployments">{t('ci.deployments')}</h2>
        <Explain term="deployment" />
      </div>
      <Why>{t('why.deployments')}</Why>
      {deployed.length === 0 ? (
        <Empty>{t('ci.noDeploymentsAtAll')}</Empty>
      ) : (
        <List
          id="deployments"
          label={t('ci.deployments')}
          items={deployed}
          itemKey={({ repo }) => repo.id}
        >
          {(item) => <Environments item={item} selection={selection} />}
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
                  <dd>
                    <p>{t(`ci.reasonWhy.${each}`)}</p>
                    <SearchableNames
                      id={`ci.without.${each}`}
                      label={t(`ci.reason.${each}`)}
                      items={repos}
                      itemKey={({ repo }) => repo.id}
                      name={fullName}
                    >
                      {fullName}
                    </SearchableNames>
                  </dd>
                </div>
              ))}
            </dl>
          )}
        </div>
      )}
    </section>
  );
}
