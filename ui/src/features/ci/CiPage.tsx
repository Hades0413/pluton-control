import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useCi } from '../../app/queries';
import type { CiRun } from '../../bindings/CiRun';
import type { RepoDeployments } from '../../bindings/RepoDeployments';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { Button } from '../../components/Button';
import { List } from '../../components/List';
import { OpenLink } from '../../components/OpenLink';
import { QueryView } from '../../components/QueryView';
import { Row } from '../../components/Row';
import styles from '../../components/Row.module.css';
import { Available, DataNotice, Empty } from '../../components/States';
import { duration } from '../../format/format';
import { RunPanel } from './RunPanel';
import { DEPLOYMENT_TONES, runLabel, runTone } from './status';

function RunRow({ item }: { item: CiRun }) {
  const { t, i18n } = useTranslation();
  const [open, setOpen] = useState(false);
  const { run, repo, jobs } = item;
  const name = `${repo.owner}/${repo.name} ${run.workflow}`;
  const step = jobs
    .flatMap((job) => job.steps.filter((each) => each.number === job.currentStep))
    .map((each) => each.name)
    .join(', ');
  const times = [
    run.elapsedSecs === null
      ? null
      : t('ci.elapsed', { time: duration(run.elapsedSecs, i18n.language) }),
    run.estimatedSecs === null
      ? null
      : t('ci.estimated', { time: duration(run.estimatedSecs, i18n.language) }),
  ];
  return (
    <>
      <Row
        aside={
          <>
            {run.longRunning && <Badge tone="warning">{t('ci.longRunning')}</Badge>}
            <Badge tone={runTone(run.status)}>{t(runLabel(run.status))}</Badge>
            <Age at={run.startedAt} />
            <Button
              aria-expanded={open}
              aria-label={t('ci.detailOf', { name })}
              onClick={() => setOpen(!open)}
            >
              {t('ci.detail')}
            </Button>
            <OpenLink url={run.url} subject={name} />
          </>
        }
      >
        <span>
          {run.workflow} · {repo.owner}/{repo.name}
        </span>
        <span className={styles['mono']}>
          {run.branch} · {run.sha.slice(0, 7)} · {run.actor}
        </span>
        <span className={styles['muted']}>
          {[step && t('ci.step', { step }), ...times].filter(Boolean).join(' · ')}
        </span>
      </Row>
      {open && <RunPanel key={run.id} repoId={repo.id} runId={run.id} />}
    </>
  );
}

function DeploymentsRow({ item }: { item: RepoDeployments }) {
  const { t } = useTranslation();
  const name = `${item.repo.owner}/${item.repo.name}`;
  return (
    <Row
      aside={
        <>
          <Available value={item.environments}>
            {(environments) =>
              environments.length === 0 ? (
                <span className={styles['muted']}>{t('ci.noDeployments')}</span>
              ) : (
                environments.map((deployment) => (
                  <span key={deployment.id} className={styles['aside']}>
                    <Badge tone={DEPLOYMENT_TONES[deployment.state]}>
                      {deployment.environment}: {t(`deployment.${deployment.state}`)}
                    </Badge>
                    <span className={styles['mono']}>{deployment.version}</span>
                    <OpenLink url={deployment.url} subject={`${name} ${deployment.environment}`} />
                  </span>
                ))
              )
            }
          </Available>
          <Age at={item.updatedAt} />
        </>
      }
    >
      <span>{name}</span>
    </Row>
  );
}

export function CiPage() {
  const { t } = useTranslation();
  return (
    <QueryView query={useCi()}>
      {({ runs, deployments, data }) => (
        <>
          <DataNotice data={data} />
          <section className={styles['section']} aria-labelledby="runs">
            <h2 id="runs">{t('ci.runs')}</h2>
            {runs.length === 0 ? (
              <Empty>{t('ci.empty')}</Empty>
            ) : (
              <List label={t('ci.runs')} items={runs} itemKey={({ run }) => run.id}>
                {(item) => <RunRow item={item} />}
              </List>
            )}
          </section>
          <section className={styles['section']} aria-labelledby="deployments">
            <h2 id="deployments">{t('ci.deployments')}</h2>
            {deployments.length === 0 ? (
              <Empty>{t('ci.noDeployments')}</Empty>
            ) : (
              <List label={t('ci.deployments')} items={deployments} itemKey={({ repo }) => repo.id}>
                {(item) => <DeploymentsRow item={item} />}
              </List>
            )}
          </section>
        </>
      )}
    </QueryView>
  );
}
