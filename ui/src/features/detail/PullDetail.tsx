import { useTranslation } from 'react-i18next';
import type { CommitCi } from '../../bindings/CommitCi';
import type { InboxItem } from '../../bindings/InboxItem';
import type { PullRequestDetail } from '../../bindings/PullRequestDetail';
import { Age } from '../../components/Age';
import { Badge, type Tone } from '../../components/Badge';
import { List } from '../../components/List';
import { useTransport } from '../../transport/transport';
import styles from './Detail.module.css';
import { Facts, Loaded, Prose, Section } from './parts';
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

function Content({ data }: { data: PullRequestDetail }) {
  const { t } = useTranslation();
  const merge = verdict(data);
  return (
    <>
      <Section title={t('detail.pull.merge')}>
        <p>
          <Badge tone={merge.tone}>{t(`detail.pull.verdict.${merge.key}`)}</Badge>
        </p>
        <p>{t(`detail.pull.why.${merge.key}`, { base: data.baseBranch })}</p>
      </Section>
      <Section title={t('detail.pull.ci')}>
        <p>
          <Badge tone={CI_TONES[data.ci]}>{t(`detail.pull.ciState.${data.ci}`)}</Badge>
        </p>
        <p className={styles['muted']}>{t('detail.pull.onlyActions')}</p>
      </Section>
      <Facts
        items={[
          [t('detail.pull.author'), data.author],
          [t('detail.pull.branches'), `${data.headBranch} → ${data.baseBranch}`],
          [
            t('detail.pull.changes'),
            `${t('detail.pull.files', { count: data.changedFiles })}, +${data.additions} −${data.deletions}`,
          ],
        ]}
      />
      {data.files.length > 0 && (
        <Section title={t('detail.pull.changed')}>
          <List
            id={`files.${data.repo.id}.${data.number}`}
            label={t('detail.pull.changed')}
            items={data.files}
            itemKey={(file) => file.path}
            bare
          >
            {(file) => (
              <div className={styles['file']}>
                <code className={styles['path']}>
                  {file.previousPath ? `${file.previousPath} → ${file.path}` : file.path}
                </code>
                <span className={styles['muted']}>
                  {t(`detail.pull.fileStatus.${file.status}`)}
                  {`, +${file.additions} −${file.deletions}`}
                </span>
              </div>
            )}
          </List>
          {data.moreFiles && <p>{t('detail.pull.moreFiles')}</p>}
        </Section>
      )}
      <Section title={t('detail.description')}>
        {data.description ? (
          <Prose text={data.description} />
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
      <p className={styles['dated']}>
        {item.createdAt !== null && (
          <>
            {t('today.opened')} <Age at={item.createdAt} />.{' '}
          </>
        )}
        {t('detail.pull.readOnly')}
      </p>
      <Loaded query={query} kind="pullRequest">
        {(data) => <Content data={data} />}
      </Loaded>
    </>
  );
}
