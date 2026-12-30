import { useTranslation } from 'react-i18next';
import type { CommitCi } from '../../bindings/CommitCi';
import type { InboxItem } from '../../bindings/InboxItem';
import type { PullRequestDetail } from '../../bindings/PullRequestDetail';
import type { ChangedFile } from '../../bindings/ChangedFile';
import { Age } from '../../components/Age';
import { Badge, type Tone } from '../../components/Badge';
import { List } from '../../components/List';
import { useTransport } from '../../transport/transport';
import styles from './Detail.module.css';
import { Branches, Facts, Folded, Loaded, Prose, Section, Status } from './parts';
import { useDetailQuery } from './remote';

type Item = Extract<InboxItem, { kind: 'greenPullRequest' }>;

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

/** Lo que cambia un archivo: cifras en columnas y una barra con la proporción, a la escala del mayor. */
function FileRow({ file, largest }: { file: ChangedFile; largest: number }) {
  const { t } = useTranslation();
  const { additions, deletions } = file;
  const added = (additions / largest) * 100;
  return (
    <div className={styles['file']}>
      <code className={styles['path']}>
        {file.previousPath ? `${file.previousPath} → ${file.path}` : file.path}
      </code>
      <span className={styles['added']}>
        <span aria-hidden="true">+{additions}</span>
        <span className="visually-hidden">{t('detail.pull.linesAdded', { count: additions })}</span>
      </span>
      <span className={styles['removed']}>
        <span aria-hidden="true">−{deletions}</span>
        <span className="visually-hidden">
          {t('detail.pull.linesRemoved', { count: deletions })}
        </span>
      </span>
      <span className={styles['fileMeta']}>{t(`detail.pull.fileStatus.${file.status}`)}</span>
      <svg
        className={styles['ratio']}
        viewBox="0 0 100 4"
        preserveAspectRatio="none"
        aria-hidden="true"
        focusable="false"
      >
        <rect width={added} height="4" />
        <rect x={added} width={(deletions / largest) * 100} height="4" />
      </svg>
    </div>
  );
}

function Content({ data }: { data: PullRequestDetail }) {
  const { t } = useTranslation();
  const merge = verdict(data);
  const largest = Math.max(1, ...data.files.map((file) => file.additions + file.deletions));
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
          <List
            id={`files.${data.repo.id}.${data.number}`}
            label={t('detail.pull.changed')}
            items={data.files}
            itemKey={(file) => file.path}
            bare
          >
            {(file) => <FileRow file={file} largest={largest} />}
          </List>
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
  const { t } = useTranslation();
  const transport = useTransport();
  const query = useDetailQuery('pullRequest', item.repo.id, item.number, () =>
    transport.pullRequest(item.repo.id, item.number),
  );
  return (
    <>
      <Loaded query={query} kind="pullRequest">
        {(data) => <Content data={data} />}
      </Loaded>
      <p className={styles['muted']}>{t('detail.pull.readOnly')}</p>
    </>
  );
}
