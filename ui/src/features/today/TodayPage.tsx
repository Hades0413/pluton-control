import { useTranslation } from 'react-i18next';
import { useToday } from '../../app/queries';
import { href } from '../../app/router';
import type { InboxItem } from '../../bindings/InboxItem';
import { Age } from '../../components/Age';
import { Badge, type Tone } from '../../components/Badge';
import { List } from '../../components/List';
import { OpenLink } from '../../components/OpenLink';
import { QueryView } from '../../components/QueryView';
import { Row } from '../../components/Row';
import styles from '../../components/Row.module.css';
import { DataNotice, Empty } from '../../components/States';

const TONES: Record<InboxItem['kind'], Tone> = {
  leakedSecret: 'danger',
  dependencyAlert: 'warning',
  brokenDefaultBranch: 'danger',
  failedDeployment: 'danger',
  greenPullRequest: 'ok',
  token: 'warning',
};

const tone = (item: InboxItem): Tone =>
  item.kind === 'dependencyAlert' && item.severity === 'critical' ? 'danger' : TONES[item.kind];

function subject(item: InboxItem): string {
  return item.kind === 'token' ? item.owner : `${item.repo.owner}/${item.repo.name}`;
}

function useDetail(item: InboxItem): string {
  const { t } = useTranslation();
  switch (item.kind) {
    case 'leakedSecret':
      return item.secretType;
    case 'dependencyAlert':
      return `${t(`severity.${item.severity}`)}: ${item.summary}`;
    case 'brokenDefaultBranch':
      return `${item.workflow} · ${item.branch}`;
    case 'failedDeployment':
      return item.environment;
    case 'greenPullRequest':
      return `#${item.number} ${item.title}`;
    case 'token':
      return t(`token.${item.issue.kind}`);
  }
}

function Item({ item }: { item: InboxItem }) {
  const { t } = useTranslation();
  const detail = useDetail(item);
  return (
    <Row
      aside={
        <>
          {'createdAt' in item && <Age at={item.createdAt} />}
          <OpenLink url={item.url} subject={`${subject(item)} ${detail}`} />
        </>
      }
    >
      <Badge tone={tone(item)}>{t(`inbox.${item.kind}`)}</Badge>
      <span>{detail}</span>
      <span className={styles['muted']}>{subject(item)}</span>
    </Row>
  );
}

const itemKey = (item: InboxItem) => `${item.kind} ${item.url} ${subject(item)}`;

export function TodayPage() {
  const { t } = useTranslation();
  return (
    <QueryView query={useToday()}>
      {({ items, allGood, data }) => (
        <>
          <DataNotice data={data} />
          {data.sources.length === 0 ? (
            <Empty>
              {t('accounts.none')} <a href={href('settings')}>{t('accounts.goToSettings')}</a>
            </Empty>
          ) : items.length === 0 ? (
            <Empty>{allGood ? t('today.allGood') : t('today.unknown')}</Empty>
          ) : (
            <List label={t('nav.today')} items={items} itemKey={itemKey}>
              {(item) => <Item item={item} />}
            </List>
          )}
        </>
      )}
    </QueryView>
  );
}
