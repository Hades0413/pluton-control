import { useTranslation } from 'react-i18next';
import type { CiRun } from '../../bindings/CiRun';
import type { Deployment } from '../../bindings/Deployment';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { DetailPanel } from '../detail/DetailPanel';
import { Facts } from '../detail/parts';
import type { Selection } from '../detail/selection';
import { RunPanel } from './RunPanel';
import { DEPLOYMENT_TONES, runLabel, runTone } from './status';

export function RunDetail({ item, selection }: { item: CiRun; selection: Selection }) {
  const { t } = useTranslation();
  const { run, repo } = item;
  const name = `${repo.owner}/${repo.name}`;
  return (
    <DetailPanel
      selection={selection}
      title={run.workflow}
      context={name}
      link={{ url: run.url, subject: `${name} ${run.workflow}` }}
    >
      <p>
        <Badge tone={runTone(run.status)}>{t(runLabel(run.status))}</Badge>{' '}
        {t('ci.by', { actor: run.actor, event: run.event })}
      </p>
      <Facts
        items={[
          [t('detail.ci.branch'), run.branch],
          [t('detail.ci.commit'), run.sha.slice(0, 7)],
          [t('detail.ci.started'), <Age key="age" at={run.startedAt} />],
        ]}
      />
      <RunPanel key={run.id} repoId={repo.id} runId={run.id} />
    </DetailPanel>
  );
}

export function DeploymentDetail({
  deployment,
  name,
  selection,
}: {
  deployment: Deployment;
  name: string;
  selection: Selection;
}) {
  const { t } = useTranslation();
  return (
    <DetailPanel
      selection={selection}
      title={t('today.deployment', { environment: deployment.environment })}
      context={name}
      link={{ url: deployment.url, subject: `${name} ${deployment.environment}` }}
    >
      <p>
        <Badge tone={DEPLOYMENT_TONES[deployment.state]}>
          {t(`deployment.${deployment.state}`)}
        </Badge>
      </p>
      <Facts
        items={[
          [t('detail.deployment.version'), deployment.version],
          [t('detail.deployment.actor'), deployment.actor],
          [t('detail.deployment.when'), <Age key="age" at={deployment.createdAt} />],
        ]}
      />
    </DetailPanel>
  );
}
