import { useTranslation } from 'react-i18next';
import type { DependencyAlertDetail } from '../../bindings/DependencyAlertDetail';
import type { InboxItem } from '../../bindings/InboxItem';
import { Age } from '../../components/Age';
import type { Tone } from '../../components/Badge';
import { useTransport } from '../../transport/transport';
import styles from './Detail.module.css';
import { Facts, Folded, Loaded, Prose, Section, Status, Todo } from './parts';
import { useDetailQuery } from './remote';
import { Detected } from './Detected';

type Item = Extract<InboxItem, { kind: 'dependencyAlert' }>;

const TONES: Record<DependencyAlertDetail['severity'], Tone> = {
  critical: 'danger',
  high: 'warning',
  medium: 'warning',
  low: 'neutral',
};

function Content({ data }: { data: DependencyAlertDetail }) {
  const { t, i18n } = useTranslation();
  const none = t('detail.unknown');
  const open = data.state === 'open';
  const names = { name: data.package, manifest: data.manifestPath };
  const severity = t(`detail.alert.severity.${data.severity}`);
  const dismissed = data.dismissedReason
    ? `: ${t(`detail.alert.dismissed.${data.dismissedReason}`)}`
    : '';
  return (
    <>
      <Status
        tone={open ? TONES[data.severity] : 'neutral'}
        title={open ? severity : `${t(`detail.state.${data.state}`)}${dismissed}`}
        figures={[
          [
            t('detail.alert.patched'),
            data.patchedVersion === null ? (
              t('detail.alert.none')
            ) : (
              <code key="patched">{data.patchedVersion}</code>
            ),
          ],
          [t('detail.alert.affected'), data.vulnerableRange ?? none],
          [
            t('detail.alert.cvss'),
            data.cvssScore === null
              ? none
              : new Intl.NumberFormat(i18n.language, { minimumFractionDigits: 1 }).format(
                  data.cvssScore,
                ),
          ],
          [t('detail.detected'), <Age key="age" at={data.createdAt} />],
        ]}
      >
        {!open && <p>{severity}</p>}
        {data.summary && <p>{data.summary}</p>}
      </Status>
      <Todo
        steps={[
          data.patchedVersion === null
            ? t('detail.alert.noPatch', names)
            : t('detail.alert.update', { ...names, version: data.patchedVersion }),
          ...(data.relationship === 'transitive' ? [t('detail.alert.transitiveAdvice')] : []),
        ]}
        copy={[
          ...(data.patchedVersion === null
            ? []
            : ([[t('detail.copy.version'), data.patchedVersion]] as const)),
          [t('detail.copy.path'), data.manifestPath],
        ]}
      />
      <Facts
        items={[
          [t('detail.alert.package'), `${data.package} (${data.ecosystem})`],
          [
            t('detail.alert.manifest'),
            <code key="manifest" className={styles['path']}>
              {data.manifestPath}
            </code>,
          ],
          ...(data.relationship
            ? ([
                [
                  t('detail.alert.relationshipLabel'),
                  t(`detail.alert.relationship.${data.relationship}`),
                ],
              ] as const)
            : []),
          ...(data.scope
            ? ([[t('detail.alert.scopeLabel'), t(`detail.alert.scope.${data.scope}`)]] as const)
            : []),
          [t('detail.alert.cve'), [data.cveId, data.ghsaId].filter(Boolean).join(', ') || none],
          ...(data.publishedAt === null
            ? []
            : ([
                [
                  t('detail.alert.published'),
                  <Age key="age" at={data.publishedAt} variant="full" />,
                ],
              ] as const)),
        ]}
      />
      {data.description && (
        <Section title={t('detail.description')}>
          <Folded>
            <Prose text={data.description} />
          </Folded>
          {data.descriptionTruncated && <p>{t('detail.truncated')}</p>}
        </Section>
      )}
    </>
  );
}

export function AlertDetail({ item }: { item: Item }) {
  const transport = useTransport();
  const query = useDetailQuery('dependencyAlert', item.repo.id, item.number, () =>
    transport.dependencyAlert(item.repo.id, item.number),
  );
  return (
    <>
      {!query.data && <Detected at={item.createdAt} />}
      <Loaded query={query} kind="dependencyAlert">
        {(data) => <Content data={data} />}
      </Loaded>
    </>
  );
}
