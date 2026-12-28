import { useTranslation } from 'react-i18next';
import type { InboxItem } from '../../bindings/InboxItem';
import { Age } from '../../components/Age';
import { OpenLink } from '../../components/OpenLink';
import { Row } from '../../components/Row';
import styles from './Today.module.css';

function useDetail(item: InboxItem): string {
  const { t } = useTranslation();
  switch (item.kind) {
    case 'leakedSecret':
      return item.secretType;
    case 'dependencyAlert':
      return item.summary;
    case 'brokenDefaultBranch':
      return t('today.broken', { workflow: item.workflow, branch: item.branch });
    case 'failedDeployment':
      return t('today.deployment', { environment: item.environment });
    case 'greenPullRequest':
      return `#${item.number} ${item.title}`;
    case 'token':
      return t(`token.${item.issue.kind}`);
  }
}

/** `repo` solo si la fila no va ya bajo el nombre de su repositorio. */
export function ItemRow({ item, repo }: { item: InboxItem; repo?: string }) {
  const detail = useDetail(item);
  const owner = item.kind === 'token' ? item.owner : `${item.repo.owner}/${item.repo.name}`;
  return (
    <Row
      aside={
        <>
          {'createdAt' in item && <Age at={item.createdAt} />}
          {item.kind === 'token' && item.issue.kind === 'expiring' && (
            <Age at={item.issue.expiresAt} />
          )}
          <OpenLink url={item.url} subject={`${owner} ${detail}`} />
        </>
      }
    >
      {repo && <span className={styles['repo']}>{repo}</span>}
      <span>{detail}</span>
    </Row>
  );
}
