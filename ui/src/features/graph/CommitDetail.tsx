/** Un commit: qué se guardó, quién, en qué ramas, qué cambió y, si su CI falla, por qué. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { GraphCommit } from '../../bindings/GraphCommit';
import type { RepoRef } from '../../bindings/RepoRef';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { Button } from '../../components/Button';
import { OpenLink } from '../../components/OpenLink';
import { ErrorState, Loading } from '../../components/States';
import { errorCode, useTransport } from '../../transport/transport';
import { FileDiffs } from '../diff/FileDiffs';
import { ChangesViewer } from '../diff/viewer';
import { useLiveRun } from '../ci/useLiveRun';
import { describeOutcome, stillReading } from '../ci/outcome';
import { FailureCause } from '../ci/Why';
import { DetailPanel } from '../detail/DetailPanel';
import { Facts, Folded, Plain, Section, Status, Todo } from '../detail/parts';
import type { Selection } from '../detail/selection';
import { CI_TONES } from './CiState';
import styles from './Graph.module.css';
import { commitLoad, useCommit } from './useCommit';

function Failure({ repoId, runId }: { repoId: string; runId: string }) {
  const { t } = useTranslation();
  const { update, failure } = useLiveRun(repoId, runId);
  if (failure) {
    return <ErrorState code={failure} />;
  }
  if (!update) {
    return <Loading />;
  }
  if (update.kind === 'failed') {
    return <ErrorState code={update.error} />;
  }
  const { detail } = update;
  const { what, todo } = describeOutcome(detail, t);
  const name = `${detail.repo.owner}/${detail.repo.name}`;
  return (
    <>
      <p>
        <strong>{what}</strong>
      </p>
      {todo && <Todo steps={[todo]} />}
      {detail.info === null ? (
        <p role="status">{t(stillReading(detail) ? 'ci.reading' : 'ci.unread')}</p>
      ) : (
        <FailureCause
          diagnosis={detail.diagnosis}
          annotations={detail.annotations}
          available={detail.annotationsAvailable}
          failed
          jobs={new Map(detail.jobs.map((job) => [job.id, job.name]))}
        />
      )}
      <div>
        <OpenLink url={detail.run.url} label={t('ci.graph.openRun')} subject={name} />
      </div>
    </>
  );
}

/** Lo que solo se sabe pidiéndolo: el mensaje entero, la firma y los archivos. */
function Content({ repoId, sha }: { repoId: string; sha: string }) {
  const { t } = useTranslation();
  const query = useCommit(repoId, sha);
  if (query.isError) {
    const code = errorCode(query.error);
    return <ErrorState code={code} onRetry={() => void query.refetch()} />;
  }
  const data = query.data;
  if (!data) {
    return <Loading />;
  }
  return (
    <>
      {data.body && (
        <Section title={t('ci.graph.message')}>
          <Folded>
            <Plain text={data.body} />
          </Folded>
          {data.bodyTruncated && <p>{t('detail.truncated')}</p>}
        </Section>
      )}
      {data.verified !== null && (
        <p>
          <Badge tone={data.verified ? 'ok' : 'neutral'}>
            {t(data.verified ? 'ci.graph.verified' : 'ci.graph.unverified')}
          </Badge>
        </p>
      )}
      <Section title={t('detail.pull.changed')} count={data.files.length}>
        <p className={styles['totals']}>
          {t('detail.pull.linesAdded', { count: data.additions })},{' '}
          {t('detail.pull.linesRemoved', { count: data.deletions })}
        </p>
        <FileDiffs
          id={`commit.${repoId}.${sha}`}
          label={t('detail.pull.changed')}
          files={data.files}
        />
        {data.moreFiles && <p>{t('detail.pull.moreFiles')}</p>}
      </Section>
    </>
  );
}

function Viewer({ repoId, sha }: { repoId: string; sha: string }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const [open, setOpen] = useState(false);
  return (
    <div>
      <Button variant="primary" onClick={() => setOpen(true)}>
        {t('viewer.open')}
      </Button>
      {open && (
        <ChangesViewer load={commitLoad(transport, repoId, sha)} onClose={() => setOpen(false)} />
      )}
    </div>
  );
}

export function CommitDetail({
  commit,
  repo,
  branch,
  parents,
  selection,
  onParent,
}: {
  commit: GraphCommit;
  repo: RepoRef;
  /** La rama a la que se atribuye, si ninguna apunta a él. */
  branch: string | null;
  /** Los padres que están en el grafo: a esos se puede ir. */
  parents: readonly GraphCommit[];
  selection: Selection;
  onParent: (sha: string) => void;
}) {
  const { t } = useTranslation();
  const name = `${repo.owner}/${repo.name}`;
  const branches = commit.branches.length > 0 ? commit.branches : branch ? [branch] : [];
  return (
    <DetailPanel
      selection={selection}
      title={commit.message}
      context={name}
      link={{ url: commit.url, subject: `${name} ${commit.sha.slice(0, 7)}` }}
    >
      <Status
        tone={commit.ci ? CI_TONES[commit.ci.status] : 'neutral'}
        title={t(`ci.graph.state.${commit.ci?.status ?? 'noRuns'}`)}
        figures={[
          [t('ci.graph.when'), <Age key="age" at={commit.date} variant="full" />],
          [t('ci.graph.author'), commit.author ?? t('detail.unknown')],
          [t('detail.ci.commit'), <code key="sha">{commit.sha.slice(0, 7)}</code>],
        ]}
      >
        {!commit.ci && <p>{t('ci.graph.noChecks')}</p>}
      </Status>
      <Viewer key={commit.sha} repoId={repo.id} sha={commit.sha} />
      {commit.ci?.status === 'failing' && (
        <Section title={t('ci.graph.checks')}>
          <Failure key={commit.ci.runId} repoId={repo.id} runId={commit.ci.runId} />
        </Section>
      )}
      <Facts
        items={[
          [
            t('ci.graph.branches'),
            branches.length > 0 ? (
              <code key="branches">{branches.join(', ')}</code>
            ) : (
              t('detail.unknown')
            ),
          ],
          ...(commit.tags.length > 0
            ? ([[t('ci.graph.tags'), <code key="tags">{commit.tags.join(', ')}</code>]] as const)
            : []),
          ...(commit.parents.length > 0
            ? ([
                [
                  t('ci.graph.parents', { count: commit.parents.length }),
                  <ul key="parents" className={styles['parents']}>
                    {commit.parents.map((sha) => {
                      const parent = parents.find((each) => each.sha === sha);
                      return (
                        <li key={sha}>
                          {parent ? (
                            <Button onClick={() => onParent(sha)}>
                              <code>{sha.slice(0, 7)}</code>
                              <span className={styles['parentMessage']}>{parent.message}</span>
                            </Button>
                          ) : (
                            <code>{sha.slice(0, 7)}</code>
                          )}
                        </li>
                      );
                    })}
                  </ul>,
                ],
              ] as const)
            : []),
        ]}
      />
      {commit.pullRequest && (
        <div>
          <OpenLink
            url={commit.pullRequest.url}
            label={t('ci.graph.openPull', { number: commit.pullRequest.number })}
            subject={name}
          />
        </div>
      )}
      <Content key={commit.sha} repoId={repo.id} sha={commit.sha} />
    </DetailPanel>
  );
}
