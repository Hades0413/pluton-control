import { useTranslation } from 'react-i18next';
import type { InboxItem } from '../../bindings/InboxItem';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { Facts, Loaded, Prose, Section } from './parts';
import { useDetailQuery } from './source';
import type { DependencyAlertDetail, DetailSource } from './types';

type Item = Extract<InboxItem, { kind: 'dependencyAlert' }>;

function Content({ data }: { data: DependencyAlertDetail }) {
  const { t, i18n } = useTranslation();
  const none = t('detail.unknown');
  return (
    <>
      <Section title={t('detail.todo')}>
        <p>
          {data.patchedVersion === null
            ? t('detail.alert.noPatch', { name: data.packageName })
            : t('detail.alert.update', {
                name: data.packageName,
                version: data.patchedVersion,
                manifest: data.manifestPath,
              })}
        </p>
      </Section>
      <Facts
        items={[
          [t('detail.alert.package'), `${data.packageName} (${data.ecosystem})`],
          [t('detail.alert.affected'), data.vulnerableRange],
          [t('detail.alert.patched'), data.patchedVersion ?? t('detail.alert.none')],
          [t('detail.alert.manifest'), data.manifestPath],
          [t('detail.alert.cve'), [data.cve, data.ghsa].filter(Boolean).join(', ') || none],
          [
            t('detail.alert.cvss'),
            data.cvss === null
              ? none
              : new Intl.NumberFormat(i18n.language, { minimumFractionDigits: 1 }).format(
                  data.cvss,
                ),
          ],
        ]}
      />
      <Section title={t('detail.description')}>
        <Prose text={data.description} />
      </Section>
    </>
  );
}

function Remote({ item, source }: { item: Item; source: DetailSource }) {
  const query = useDetailQuery(['dependencyAlert', item.repo.id, item.number], () =>
    source.dependencyAlert({ repo: item.repo, number: item.number }),
  );
  return <Loaded query={query}>{(data) => <Content data={data} />}</Loaded>;
}

export function AlertDetail({ item, source }: { item: Item; source: DetailSource | null }) {
  const { t } = useTranslation();
  return (
    <>
      <p>
        <Badge tone={item.severity === 'critical' ? 'danger' : 'warning'}>
          {t(`detail.alert.severity.${item.severity}`)}
        </Badge>{' '}
        {t('detail.detected')} <Age at={item.createdAt} />
      </p>
      {source ? (
        <Remote item={item} source={source} />
      ) : (
        <>
          <Prose text={item.summary} />
          <p>{t('detail.notYet')}</p>
        </>
      )}
    </>
  );
}
