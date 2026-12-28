import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import type { InboxItem } from '../../bindings/InboxItem';
import type { SecretAlertDetail } from '../../bindings/SecretAlertDetail';
import type { SecretLocation } from '../../bindings/SecretLocation';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { Button } from '../../components/Button';
import { OpenLink } from '../../components/OpenLink';
import { useTransport } from '../../transport/transport';
import styles from './Detail.module.css';
import { Facts, Loaded, Section } from './parts';
import { useDetailQuery } from './remote';
import { SecretCodeView } from './SecretCodeView';

type Item = Extract<InboxItem, { kind: 'leakedSecret' }>;

const STEPS = ['rotate', 'revoke', 'review', 'close'] as const;

/** Lo que decide la prisa: si sigue valiendo y si se ha visto fuera. */
function Urgency({ data }: { data: SecretAlertDetail }) {
  const { t } = useTranslation();
  if (data.state !== 'open') {
    return null;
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

/** La ficha de la alerta: solo lo que GitHub dice. */
function AlertFacts({ data }: { data: SecretAlertDetail }) {
  const { t } = useTranslation();
  const facts: [string, ReactNode][] = [
    [t('detail.secret.alert.number'), `#${data.number}`],
    [t('detail.secret.alert.state'), t(`detail.state.${data.state}`)],
  ];
  const add = (name: string, value: ReactNode) => facts.push([name, value]);
  if (data.secretType) {
    add(t('detail.secret.alert.type'), data.secretType);
  }
  if (data.provider) {
    add(t('detail.secret.alert.provider'), data.provider);
  }
  const places = data.locations.length;
  if (places > 0) {
    add(
      t('detail.secret.alert.places'),
      data.moreLocations ? t('detail.secret.alert.placesMore', { count: places }) : places,
    );
  }
  if (data.resolution) {
    add(t('detail.secret.alert.resolution'), t(`detail.secret.resolution.${data.resolution}`));
  }
  if (data.resolvedAt !== null) {
    add(t('detail.secret.alert.resolved'), <Age at={data.resolvedAt} />);
  }
  if (data.pushProtectionBypassed) {
    add(
      t('detail.secret.alert.protection'),
      <>
        {t('detail.secret.alert.bypassed')}{' '}
        {data.pushProtectionBypassedAt !== null && <Age at={data.pushProtectionBypassedAt} />}
      </>,
    );
  }
  if (data.multiRepo) {
    add(t('detail.secret.alert.multiRepo'), t('detail.secret.alert.inSeveral'));
  }
  return <Facts items={facts} />;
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

function Location({
  item,
  location,
  index,
}: {
  item: Item;
  location: SecretLocation;
  index: number;
}) {
  const { t } = useTranslation();
  // El código de la primera se pide solo; el de las demás, al pedirlo.
  const [open, setOpen] = useState(index === 0);
  const where = lines(location);
  const kind = t(`detail.secret.kind.${location.kind}`);
  const inFile = location.kind === 'commit';
  return (
    <li className={styles['location']}>
      <div className={styles['locationHead']}>
        <span className={styles['muted']}>
          {kind} {location.commit && <code>{location.commit.slice(0, 7)}</code>}
        </span>
        {where && <code className={styles['path']}>{where}</code>}
      </div>
      {location.url && (
        <OpenLink
          url={location.url}
          subject={where ?? kind}
          label={t(inFile ? 'detail.secret.file.open' : 'detail.secret.file.openOther')}
        />
      )}
      {!inFile ? (
        <p className={styles['muted']}>{t('detail.secret.code.why.notACommit')}</p>
      ) : open ? (
        <SecretCodeView repoId={item.repo.id} number={item.number} location={index} />
      ) : (
        <Button onClick={() => setOpen(true)}>{t('detail.secret.code.show')}</Button>
      )}
    </li>
  );
}

function Locations({ item, data }: { item: Item; data: SecretAlertDetail }) {
  const { t } = useTranslation();
  return (
    <Section title={t('detail.secret.locations')}>
      {data.locations.length === 0 ? (
        <p>{t('detail.secret.noLocations')}</p>
      ) : (
        <ul className={styles['places']}>
          {data.locations.map((location, index) => (
            // Las ubicaciones no traen identificador y la lista no se reordena.
            <Location
              key={`${index} ${location.path}`}
              item={item}
              location={location}
              index={index}
            />
          ))}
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
      <Section title={t('detail.secret.alert.title')}>
        <p>
          {t('detail.detected')} <Age at={item.createdAt} />
        </p>
        <Loaded query={query} kind="secretAlert">
          {(data) => (
            <>
              <Urgency data={data} />
              <AlertFacts data={data} />
            </>
          )}
        </Loaded>
        {/* Fuera de la carga: sirve aunque el detalle falle. */}
        <div>
          <OpenLink
            url={item.url}
            subject={`${item.repo.name} ${item.secretType}`}
            label={t('detail.secret.alert.open')}
          />
        </div>
      </Section>
      <Section title={t('detail.todo')}>
        {/* Numerados porque el orden importa: primero deja de valer, después se cierra. */}
        <ol className={styles['steps']}>
          {STEPS.map((step) => (
            <li key={step}>{t(`detail.secret.step.${step}`)}</li>
          ))}
        </ol>
      </Section>
      {query.data && <Locations item={item} data={query.data} />}
      <p className={styles['note']}>{t('detail.secret.hidden')}</p>
    </>
  );
}
