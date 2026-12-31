import { ready } from '../../app/ready';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { CommitCi } from '../../bindings/CommitCi';
import type { RepoRef } from '../../bindings/RepoRef';
import type { PullRequestDetail } from '../../bindings/PullRequestDetail';
import { Age } from '../../components/Age';
import { Badge, type Tone } from '../../components/Badge';
import { Button } from '../../components/Button';
import { FileDiffs } from '../diff/FileDiffs';
import { ChangesViewer } from '../diff/viewer';
import { useTransport } from '../../transport/transport';
import styles from './Detail.module.css';
import { Branches, Facts, Folded, Loaded, Prose, Section, Status } from './parts';
import { useDetailQuery } from './remote';

const PullActions = ready(async () => (await import('../remote/PullActions')).PullActions);
// Se pide a la vez que el pull request, no después.
void PullActions.preload();

/** Lo justo para pedirlo: sirve un aviso de Hoy y una fila de la lista de PR. */
type Item = { repo: RepoRef; number: number };

const CI_TONES: Record<CommitCi, Tone> = {
  passing: 'ok',
  failing: 'danger',
  running: 'running',
  inconclusive: 'warning',
  noRuns: 'neutral',
};

/** Si se puede fusionar y, si no, por qué. El orden va de lo definitivo a lo pasajero. */
export function verdict({ state, draft, mergeable, mergeState }: PullRequestDetail) {
  if (state !== 'open') {
    return { key: state, tone: 'neutral' } as const;
  }
  if (draft || mergeState === 'draft') {
    return { key: 'draft', tone: 'warning' } as const;
  }
  if (mergeable === 'no' || mergeState === 'dirty') {
    return { key: 'conflicts', tone: 'danger' } as const;
  }
  if (mergeState === 'blocked') {
    return { key: 'blocked', tone: 'warning' } as const;
  }
  if (mergeState === 'behind') {
    return { key: 'behind', tone: 'warning' } as const;
  }
  if (mergeState === 'unstable') {
    return { key: 'unstable', tone: 'warning' } as const;
  }
  if (mergeable === 'yes' && (mergeState === 'clean' || mergeState === 'hasHooks')) {
    return { key: 'clean', tone: 'ok' } as const;
  }
  return { key: 'unknown', tone: 'neutral' } as const;
}

/** Todos los archivos del PR seguidos, como en GitHub. */
function Viewer({ data }: { data: PullRequestDetail }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  return (
    <div className={styles['action']}>
      <Button onClick={() => setOpen(true)}>{t('viewer.open')}</Button>
      {open && (
        <ChangesViewer
          data={{
            title: data.title,
            body: data.description,
            bodyTruncated: data.descriptionTruncated,
            author: data.author,
            date: data.createdAt,
            sha: null,
            parents: [],
            files: data.files,
            additions: data.additions,
            deletions: data.deletions,
            changedFiles: data.changedFiles,
            verified: null,
            url: data.url,
            moreFiles: data.moreFiles,
          }}
          onClose={() => setOpen(false)}
        />
      )}
    </div>
  );
}

function Content({ data }: { data: PullRequestDetail }) {
  const { t } = useTranslation();
  const merge = verdict(data);
  return (
    <>
      <Status
        tone={merge.tone}
        title={t(`detail.pull.verdict.${merge.key}`)}
        figures={[
          [
            t('detail.pull.ci'),
            <Badge key="ci" tone={CI_TONES[data.ci]}>
              {t(`detail.pull.ciState.${data.ci}`)}
            </Badge>,
          ],
          [t('detail.pull.filesLabel'), data.changedFiles],
          [t('detail.pull.lines'), `+${data.additions} −${data.deletions}`],
          ...(data.createdAt === null
            ? []
            : ([[t('detail.pull.opened'), <Age key="age" at={data.createdAt} />]] as const)),
        ]}
      >
        <p>{t(`detail.pull.why.${merge.key}`, { base: data.baseBranch })}</p>
        <p className={styles['muted']}>{t('detail.pull.onlyActions')}</p>
      </Status>
      <PullActions data={data} ready={merge.key === 'clean'} />
      <Facts
        items={[
          [t('detail.pull.author'), data.author],
          [
            t('detail.pull.branches'),
            <Branches key="branches" head={data.headBranch} base={data.baseBranch} />,
          ],
          ...(data.updatedAt === null
            ? []
            : ([
                [t('detail.pull.updated'), <Age key="age" at={data.updatedAt} variant="full" />],
              ] as const)),
        ]}
      />
      {data.files.length > 0 && (
        <Section title={t('detail.pull.changed')} count={data.changedFiles}>
          <Viewer key={`${data.repo.id}#${data.number}`} data={data} />
          <FileDiffs
            key={`${data.repo.id}.${data.number}`}
            id={`files.${data.repo.id}.${data.number}`}
            label={t('detail.pull.changed')}
            files={data.files}
          />
          {data.moreFiles && <p>{t('detail.pull.moreFiles')}</p>}
        </Section>
      )}
      <Section title={t('detail.description')}>
        {data.description ? (
          <Folded>
            <Prose text={data.description} breaks />
          </Folded>
        ) : (
          <p>{t('detail.pull.noDescription')}</p>
        )}
        {data.descriptionTruncated && <p>{t('detail.truncated')}</p>}
      </Section>
    </>
  );
}

export function PullDetail({ item }: { item: Item }) {
  const transport = useTransport();
  const query = useDetailQuery('pullRequest', item.repo.id, item.number, () =>
    transport.pullRequest(item.repo.id, item.number),
  );
  return (
    <Loaded query={query} kind="pullRequest">
      {(data) => <Content key={`${data.repo.id}#${data.number}`} data={data} />}
    </Loaded>
  );
}
