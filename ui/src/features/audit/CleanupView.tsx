/** Repositorios que quizá convenga archivar. Solo propone: archivar se hace en GitHub. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useInventory } from '../../app/queries';
import type { ArchiveCandidate } from '../../bindings/ArchiveCandidate';
import type { ArchiveReason } from '../../bindings/ArchiveReason';
import type { Inventory } from '../../bindings/Inventory';
import { Button } from '../../components/Button';
import { List } from '../../components/List';
import { OpenLink } from '../../components/OpenLink';
import { QueryView } from '../../components/QueryView';
import { RepoName } from '../../components/RepoName';
import { Row } from '../../components/Row';
import { Select } from '../../components/Select';
import { Empty, ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { Why } from '../help/Help';
import { useOwner } from '../owner/scope';
import styles from './Audit.module.css';

function useReason() {
  const { t } = useTranslation();
  return (reason: ArchiveReason): string => {
    switch (reason.kind) {
      case 'inactive':
        return t('cleanup.reason.inactive', { count: reason.months });
      case 'openAlerts':
        return t('cleanup.reason.openAlerts', { count: reason.count });
      default:
        return t(`cleanup.reason.${reason.kind}`);
    }
  };
}

function Candidates({
  id,
  label,
  items,
  kept,
  onKeep,
}: {
  id: string;
  label: string;
  items: readonly ArchiveCandidate[];
  kept: boolean;
  onKeep: (repoId: string) => void;
}) {
  const { t } = useTranslation();
  const reason = useReason();
  return (
    <div className={styles['byRepo']}>
      <List id={id} label={label} items={items} itemKey={({ repo }) => repo.id}>
        {({ repo, url, reasons }) => {
          const name = `${repo.owner}/${repo.name}`;
          const action = t(kept ? 'cleanup.suggestAgain' : 'cleanup.keep');
          return (
            <Row
              aside={
                <>
                  <OpenLink url={url} subject={name} />
                  <Button
                    aria-label={t('link.of', { action, subject: name })}
                    onClick={() => onKeep(repo.id)}
                  >
                    {action}
                  </Button>
                </>
              }
            >
              <div className={styles['candidate']}>
                <span className={styles['name']}>
                  <RepoName owner={repo.owner} name={repo.name} />
                </span>
                <ul className={styles['reasons']}>
                  {reasons.map((each) => (
                    <li key={each.kind}>{reason(each)}</li>
                  ))}
                </ul>
              </div>
            </Row>
          );
        }}
      </List>
    </div>
  );
}

function Cleanup({ inventory }: { inventory: Inventory }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const { shows } = useOwner();
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const attempt = (work: Promise<void>) => {
    setFailure(null);
    work.catch((error: unknown) => setFailure(errorCode(error)));
  };
  const suggested = inventory.suggested.filter(({ repo }) => shows(repo.owner));
  const kept = inventory.kept.filter(({ repo }) => shows(repo.owner));
  return (
    <>
      <Why>{t('cleanup.intro')}</Why>
      <div className={styles['choose']}>
        <Select
          label={t('cleanup.months')}
          value={String(inventory.months)}
          options={inventory.choices.map(
            (months) => [String(months), t('cleanup.monthsOption', { count: months })] as const,
          )}
          onChange={(months) => attempt(transport.setInventoryMonths(Number(months)))}
        />
        <p role="status">{t('cleanup.count', { count: suggested.length })}</p>
      </div>
      {failure && <ErrorState code={failure} />}
      {suggested.length === 0 ? (
        <Empty glyph="ok">{t('cleanup.empty')}</Empty>
      ) : (
        <Candidates
          id="cleanup"
          label={t('cleanup.suggested')}
          items={suggested}
          kept={false}
          onKeep={(repo) => attempt(transport.setRepoKept(repo, true))}
        />
      )}
      {kept.length > 0 && (
        <>
          <h2>{t('cleanup.kept')}</h2>
          <Candidates
            id="kept"
            label={t('cleanup.kept')}
            items={kept}
            kept
            onKeep={(repo) => attempt(transport.setRepoKept(repo, false))}
          />
        </>
      )}
    </>
  );
}

export function CleanupView() {
  return (
    <QueryView query={useInventory()}>{(inventory) => <Cleanup inventory={inventory} />}</QueryView>
  );
}
