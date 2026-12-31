import { useTranslation } from 'react-i18next';
import type { CiRun } from '../../bindings/CiRun';
import type { Deployment } from '../../bindings/Deployment';
import { Age } from '../../components/Age';
import { DetailPanel } from '../detail/DetailPanel';
import { Status } from '../detail/parts';
import type { Selection } from '../detail/selection';
import { describeRun, isDependabot, parseUpdate } from './jargon';
import { RunPanel } from './RunPanel';
import { DEPLOYMENT_TONES, runTone } from './status';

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
      link={{ url: run.url, subject: `${name} ${title}`, quiet: true }}
      why={why ? t(why) : undefined}
    >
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
      why={DEPLOYMENT_TONES[deployment.state] === 'danger' ? t('why.failedDeployment') : undefined}
    >
      <Status
        tone={DEPLOYMENT_TONES[deployment.state]}
        title={t(`deployment.${deployment.state}`)}
        figures={[
          [t('detail.deployment.version'), <code key="version">{deployment.version}</code>],
          [t('detail.deployment.actor'), deployment.actor],
          [t('detail.deployment.when'), <Age key="age" at={deployment.createdAt} variant="full" />],
        ]}
      />
    </DetailPanel>
  );
}
