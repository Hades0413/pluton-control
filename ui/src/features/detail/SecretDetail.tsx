import { useTranslation } from 'react-i18next';
import type { InboxItem } from '../../bindings/InboxItem';
import { Age } from '../../components/Age';
import { Loaded, Section } from './parts';
import { useDetailQuery } from './source';
import styles from './Detail.module.css';
import type { DetailSource, SecretDetail as Data } from './types';

type Item = Extract<InboxItem, { kind: 'leakedSecret' }>;

const STEPS = ['rotate', 'revoke', 'review', 'close'] as const;

function Locations({ data }: { data: Data }) {
  const { t } = useTranslation();
  return (
    <Section title={t('detail.secret.locations')}>
      {data.locations.length === 0 ? (
        <p>{t('detail.secret.noLocations')}</p>
      ) : (
        <ul className={styles['list']}>
          {data.locations.map(({ path, line, commit }) => (
            <li key={`${commit} ${path} ${line}`}>
              <code className={styles['path']}>{line === null ? path : `${path}:${line}`}</code>
              {commit && (
                <span className={styles['muted']}>
                  {t('detail.secret.commit', { sha: commit.slice(0, 7) })}
                </span>
              )}
            </li>
          ))}
        </ul>
      )}
      {data.moreLocations && <p>{t('detail.secret.more')}</p>}
    </Section>
  );
}

function Remote({ item, source }: { item: Item; source: DetailSource }) {
  const query = useDetailQuery(['secret', item.repo.id, item.number], () =>
    source.secret({ repo: item.repo, number: item.number }),
  );
  return <Loaded query={query}>{(data) => <Locations data={data} />}</Loaded>;
}

export function SecretDetail({ item, source }: { item: Item; source: DetailSource | null }) {
  const { t } = useTranslation();
  return (
    <>
      <p>
        {t('detail.detected')} <Age at={item.createdAt} />
      </p>
      <p className={styles['note']}>{t('detail.secret.hidden')}</p>
      {source ? <Remote item={item} source={source} /> : <p>{t('detail.notYet')}</p>}
      <Section title={t('detail.todo')}>
        {/* Numerados porque el orden importa: primero deja de valer, después se cierra. */}
        <ol className={styles['steps']}>
          {STEPS.map((step) => (
            <li key={step}>{t(`detail.secret.step.${step}`)}</li>
          ))}
        </ol>
      </Section>
    </>
  );
}
