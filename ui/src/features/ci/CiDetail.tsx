import { useTranslation } from 'react-i18next';
import type { CiRun } from '../../bindings/CiRun';
import type { Deployment } from '../../bindings/Deployment';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { DetailPanel } from '../detail/DetailPanel';
import { Facts, Section } from '../detail/parts';
import type { Selection } from '../detail/selection';
import { describeEvent, describeRun, isDependabot, parseUpdate } from './jargon';
import { RunPanel } from './RunPanel';
import { DEPLOYMENT_TONES, runLabel, runTone } from './status';

/** Por qué importa una ejecución según cómo está. */
function runWhy({ run }: CiRun) {
  if (run.status.state === 'queued') {
    return 'why.runQueued';
  }
  if (runTone(run.status) !== 'danger') {
    return null;
  }
  if (parseUpdate(run.workflow)) {
    return 'why.ciUpdates';
  }
  return isDependabot(run) ? 'why.ciPull' : 'why.ciFailing';
}

export function RunDetail({ item, selection }: { item: CiRun; selection: Selection }) {
  const { t } = useTranslation();
  const { run, repo } = item;
  const name = `${repo.owner}/${repo.name}`;
  const title = describeRun(run.workflow, t);
  const why = runWhy(item);
  return (
    <DetailPanel
      selection={selection}
      title={title}
      context={name}
      link={{ url: run.url, subject: `${name} ${title}` }}
      why={why ? t(why) : undefined}
    >
      <p>
        <Badge tone={runTone(run.status)}>{t(runLabel(run.status))}</Badge>{' '}
        {t('ci.by', { actor: run.actor, event: describeEvent(run.event, t) })}
      </p>
      <RunPanel key={run.id} repoId={repo.id} runId={run.id} />
      <Section title={t('detail.technical')}>
        <Facts
          items={[
            [t('detail.ci.workflow'), run.workflow],
            [t('detail.ci.event'), run.event],
            [t('detail.ci.branch'), run.branch],
            [t('detail.ci.commit'), run.sha.slice(0, 7)],
            [t('detail.ci.started'), <Age key="age" at={run.startedAt} />],
          ]}
        />
      </Section>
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
      why={DEPLOYMENT_TONES[deployment.state] === 'danger' ? t('why.failedDeployment') : undefined}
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
