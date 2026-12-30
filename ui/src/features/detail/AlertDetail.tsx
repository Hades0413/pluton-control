import { useTranslation } from 'react-i18next';
import type { DependencyAlertDetail } from '../../bindings/DependencyAlertDetail';
import type { InboxItem } from '../../bindings/InboxItem';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { useTransport } from '../../transport/transport';
import styles from './Detail.module.css';
import { Facts, Loaded, Prose, Section } from './parts';
import { useDetailQuery } from './remote';

type Item = Extract<InboxItem, { kind: 'dependencyAlert' }>;

/** Lo primero: qué la arregla. */
function Advice({ data }: { data: DependencyAlertDetail }) {
  const { t } = useTranslation();
  const names = { name: data.package, manifest: data.manifestPath };
  return (
    <Section title={t('detail.todo')}>
      <p>
        {data.patchedVersion === null
          ? t('detail.alert.noPatch', names)
          : t('detail.alert.update', { ...names, version: data.patchedVersion })}
      </p>
      {data.relationship === 'transitive' && <p>{t('detail.alert.transitiveAdvice')}</p>}
    </Section>
  );
}

function Content({ data }: { data: DependencyAlertDetail }) {
  const { t, i18n } = useTranslation();
  const none = t('detail.unknown');
  return (
    <>
      {data.state !== 'open' && (
        <p className={styles['note']}>
          {t(`detail.state.${data.state}`)}
          {data.dismissedReason && `: ${t(`detail.alert.dismissed.${data.dismissedReason}`)}`}
        </p>
      )}
      <ul className={styles['tags']}>
        <li>
          <Badge tone={data.severity === 'critical' ? 'danger' : 'warning'}>
            {t(`detail.alert.severity.${data.severity}`)}
          </Badge>
        </li>
        {data.relationship && <li>{t(`detail.alert.relationship.${data.relationship}`)}</li>}
        {data.scope && <li>{t(`detail.alert.scope.${data.scope}`)}</li>}
      </ul>
      <Advice data={data} />
      <Facts
        items={[
          [t('detail.alert.package'), `${data.package} (${data.ecosystem})`],
          [t('detail.alert.affected'), data.vulnerableRange ?? none],
          [t('detail.alert.patched'), data.patchedVersion ?? t('detail.alert.none')],
          [t('detail.alert.manifest'), data.manifestPath],
        ]}
      />
      {data.description && (
        <Section title={t('detail.description')}>
          <Prose text={data.description} />
          {data.descriptionTruncated && <p>{t('detail.truncated')}</p>}
        </Section>
      )}
      <Section title={t('detail.technical')}>
        <Facts
          items={[
            [t('detail.alert.cve'), [data.cveId, data.ghsaId].filter(Boolean).join(', ') || none],
            [
              t('detail.alert.cvss'),
              data.cvssScore === null
                ? none
                : new Intl.NumberFormat(i18n.language, { minimumFractionDigits: 1 }).format(
                    data.cvssScore,
                  ),
            ],
          ]}
        />
      </Section>
    </>
  );
}

export function AlertDetail({ item }: { item: Item }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const query = useDetailQuery('dependencyAlert', item.repo.id, item.number, () =>
    transport.dependencyAlert(item.repo.id, item.number),
  );
  return (
    <>
      <p>
        {t('detail.detected')} <Age at={item.createdAt} />
      </p>
      <Loaded query={query} kind="dependencyAlert">
        {(data) => <Content data={data} />}
      </Loaded>
    </>
  );
}
