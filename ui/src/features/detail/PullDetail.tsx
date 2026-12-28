import { useTranslation } from 'react-i18next';
import type { InboxItem } from '../../bindings/InboxItem';
import { Badge } from '../../components/Badge';
import { runLabel, runTone } from '../ci/status';
import { Facts, Loaded, Prose, Section } from './parts';
import { useDetailQuery } from './source';
import styles from './Detail.module.css';
import type { DetailSource, PullRequestDetail } from './types';

type Item = Extract<InboxItem, { kind: 'greenPullRequest' }>;

function Content({ data }: { data: PullRequestDetail }) {
  const { t } = useTranslation();
  return (
    <>
      <Facts
        items={[
          [t('detail.pull.author'), data.author],
          [t('detail.pull.branches'), `${data.headBranch} → ${data.baseBranch}`],
          [t('detail.pull.state'), t(data.draft ? 'detail.pull.draft' : 'detail.pull.ready')],
          [
            t('detail.pull.changes'),
            `${t('detail.pull.files', { count: data.changedFiles })}, +${data.additions} −${data.deletions}`,
          ],
        ]}
      />
      <Section title={t('detail.pull.checks')}>
        {data.checks.length === 0 ? (
          <p>{t('detail.pull.noChecks')}</p>
        ) : (
          <ul className={styles['list']}>
            {data.checks.map((check) => (
              <li key={check.name}>
                <Badge tone={runTone(check.status)}>{t(runLabel(check.status))}</Badge>
                <span>{check.name}</span>
              </li>
            ))}
          </ul>
        )}
      </Section>
      {data.files.length > 0 && (
        <Section title={t('detail.pull.changed')}>
          <ul className={styles['list']}>
            {data.files.map((file) => (
              <li key={file.path}>
                <code className={styles['path']}>{file.path}</code>
                <span className={styles['muted']}>{`+${file.additions} −${file.deletions}`}</span>
              </li>
            ))}
          </ul>
        </Section>
      )}
      <Section title={t('detail.description')}>
        {data.description ? (
          <Prose text={data.description} />
        ) : (
          <p>{t('detail.pull.noDescription')}</p>
        )}
      </Section>
    </>
  );
}

function Remote({ item, source }: { item: Item; source: DetailSource }) {
  const query = useDetailQuery(['pullRequest', item.repo.id, item.number], () =>
    source.pullRequest({ repo: item.repo, number: item.number }),
  );
  return <Loaded query={query}>{(data) => <Content data={data} />}</Loaded>;
}

export function PullDetail({ item, source }: { item: Item; source: DetailSource | null }) {
  const { t } = useTranslation();
  return (
    <>
      <p>{t('detail.pull.green', { number: item.number })}</p>
      {source ? <Remote item={item} source={source} /> : <p>{t('detail.notYet')}</p>}
    </>
  );
}
