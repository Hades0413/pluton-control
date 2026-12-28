import { useTranslation } from 'react-i18next';
import type { InboxItem } from '../../bindings/InboxItem';
import type { SecretAlertDetail } from '../../bindings/SecretAlertDetail';
import type { SecretLocation } from '../../bindings/SecretLocation';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { OpenLink } from '../../components/OpenLink';
import { useTransport } from '../../transport/transport';
import styles from './Detail.module.css';
import { Loaded, Section } from './parts';
import { useDetailQuery } from './remote';

type Item = Extract<InboxItem, { kind: 'leakedSecret' }>;

const STEPS = ['rotate', 'revoke', 'review', 'close'] as const;

/** Lo que decide la prisa: si sigue valiendo y si se ha visto fuera. */
function Urgency({ data }: { data: SecretAlertDetail }) {
  const { t } = useTranslation();
  if (data.state !== 'open') {
    return (
      <p className={styles['note']}>
        {t(`detail.state.${data.state}`)}
        {data.resolution && `: ${t(`detail.secret.resolution.${data.resolution}`)}`}
      </p>
    );
  }
  // Sin respuesta de GitHub se trata como activa: nunca se presenta como inofensiva.
  const validity = data.validity ?? 'unknown';
  return (
    <ul className={styles['tags']}>
      <li>
        <Badge
          tone={validity === 'active' ? 'danger' : validity === 'inactive' ? 'neutral' : 'warning'}
        >
          {t(`detail.secret.validity.${validity}`)}
        </Badge>
      </li>
      {data.publiclyLeaked !== null && (
        <li>
          {data.publiclyLeaked ? (
            <Badge tone="danger">{t('detail.secret.leaked')}</Badge>
          ) : (
            t('detail.secret.notLeaked')
          )}
        </li>
      )}
    </ul>
  );
}

function lines({ path, startLine, endLine }: SecretLocation): string | null {
  if (path === null) {
    return null;
  }
  if (startLine === null) {
    return path;
  }
  return endLine === null || endLine === startLine
    ? `${path}:${startLine}`
    : `${path}:${startLine}-${endLine}`;
}

function Locations({ data }: { data: SecretAlertDetail }) {
  const { t } = useTranslation();
  return (
    <Section title={t('detail.secret.locations')}>
      {data.locations.length === 0 ? (
        <p>{t('detail.secret.noLocations')}</p>
      ) : (
        <ul className={styles['list']}>
          {data.locations.map((location, index) => {
            const where = lines(location);
            const kind = t(`detail.secret.kind.${location.kind}`);
            return (
              // Las ubicaciones no traen identificador y la lista no se reordena.
              <li key={`${index} ${where}`}>
                <span className={styles['muted']}>{kind}</span>
                {where && <code className={styles['path']}>{where}</code>}
                {location.commit && (
                  <span className={styles['muted']}>
                    {t('detail.secret.commit', { sha: location.commit.slice(0, 7) })}
                  </span>
                )}
                {location.url && <OpenLink url={location.url} subject={where ?? kind} />}
              </li>
            );
          })}
        </ul>
      )}
      {data.moreLocations && <p>{t('detail.secret.more')}</p>}
    </Section>
  );
}

export function SecretDetail({ item }: { item: Item }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const query = useDetailQuery('secretAlert', item.repo.id, item.number, () =>
    transport.secretAlert(item.repo.id, item.number),
  );
  return (
    <>
      <p>
        {t('detail.detected')} <Age at={item.createdAt} />
      </p>
      <Loaded query={query} kind="secretAlert">
        {(data) => <Urgency data={data} />}
      </Loaded>
      <Section title={t('detail.todo')}>
        {/* Numerados porque el orden importa: primero deja de valer, después se cierra. */}
        <ol className={styles['steps']}>
          {STEPS.map((step) => (
            <li key={step}>{t(`detail.secret.step.${step}`)}</li>
          ))}
        </ol>
      </Section>
      {query.data && <Locations data={query.data} />}
      <p className={styles['note']}>{t('detail.secret.hidden')}</p>
    </>
  );
}
