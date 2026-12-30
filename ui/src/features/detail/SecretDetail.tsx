import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import type { InboxItem } from '../../bindings/InboxItem';
import type { SecretAlertDetail } from '../../bindings/SecretAlertDetail';
import type { SecretLocation } from '../../bindings/SecretLocation';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { Button } from '../../components/Button';
import { CopyButton } from '../../components/CopyButton';
import { OpenLink } from '../../components/OpenLink';
import { useTransport } from '../../transport/transport';
import { isAppKey } from './appKey';
import { Detected } from './Detected';
import styles from './Detail.module.css';
import { Facts, Loaded, Section, Status, Todo } from './parts';
import { useDetailQuery } from './remote';
import { SecretCodeView } from './SecretCodeView';

type Item = Extract<InboxItem, { kind: 'leakedSecret' }>;

const STEPS = ['rotate', 'revoke', 'review', 'close'] as const;
const APP_KEY_STEPS = ['check', 'limit', 'replace', 'rules', 'close'] as const;

/** Lo que decide la prisa: si sigue valiendo y si se ha visto fuera. */
function Urgency({
  data,
  appKey,
  detectedAt,
}: {
  data: SecretAlertDetail;
  appKey: boolean;
  detectedAt: number | null;
}) {
  const { t } = useTranslation();
  const detected = [t('detail.detected'), <Age key="age" at={detectedAt} />] as const;
  if (data.state !== 'open') {
    return <Status tone="neutral" title={t(`detail.state.${data.state}`)} figures={[detected]} />;
  }
  // Sin respuesta de GitHub se trata como activa: nunca se presenta como inofensiva.
  const validity = data.validity ?? 'unknown';
  const tone =
    validity === 'inactive' ? 'neutral' : validity === 'active' && !appKey ? 'danger' : 'warning';
  return (
    <Status
      tone={tone}
      title={t(
        `detail.secret.validity.${validity === 'active' && appKey ? 'activeAppKey' : validity}`,
      )}
      figures={[
        detected,
        ...(data.publiclyLeaked === null
          ? []
          : ([
              [
                t('detail.secret.exposure'),
                data.publiclyLeaked ? (
                  <Badge key="leaked" tone="danger">
                    {t('detail.secret.leaked')}
                  </Badge>
                ) : (
                  t('detail.secret.notLeaked')
                ),
              ],
            ] as const)),
      ]}
    />
  );
}

/** Lo que GitHub dice y no está ya arriba. Sin nada que añadir, el bloque no sale. */
function AlertFacts({ data }: { data: SecretAlertDetail }) {
  const { t } = useTranslation();
  const facts: [string, ReactNode][] = [];
  const add = (name: string, value: ReactNode) => facts.push([name, value]);
  if (data.state !== 'open') {
    add(t('detail.secret.alert.state'), t(`detail.state.${data.state}`));
  }
  // El tipo suele nombrar ya al proveedor.
  if (data.provider && !data.secretType.toLowerCase().includes(data.provider.toLowerCase())) {
    add(t('detail.secret.alert.provider'), data.provider);
  }
  const places = data.locations.length;
  if (places > 1 || data.moreLocations) {
    add(
      t('detail.secret.alert.places'),
      data.moreLocations ? t('detail.secret.alert.placesMore', { count: places }) : places,
    );
  }
  if (data.resolution) {
    add(t('detail.secret.alert.resolution'), t(`detail.secret.resolution.${data.resolution}`));
  }
  if (data.resolvedAt !== null) {
    add(t('detail.secret.alert.resolved'), <Age at={data.resolvedAt} variant="full" />);
  }
  if (data.pushProtectionBypassed) {
    add(
      t('detail.secret.alert.protection'),
      <>
        {t('detail.secret.alert.bypassed')}{' '}
        {data.pushProtectionBypassedAt !== null && (
          <Age at={data.pushProtectionBypassedAt} variant="full" />
        )}
      </>,
    );
  }
  if (data.multiRepo) {
    add(t('detail.secret.alert.multiRepo'), t('detail.secret.alert.inSeveral'));
  }
  return facts.length === 0 ? null : (
    <Section title={t('detail.secret.alert.title')}>
      <Facts items={facts} />
    </Section>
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
    <li className={`${styles['location']} ${styles['card']}`}>
      <div className={styles['locationHead']}>
        <span className={styles['muted']}>
          {kind} {location.commit && <code>{location.commit.slice(0, 7)}</code>}
        </span>
        {where && <code className={styles['path']}>{where}</code>}
        {location.path && <CopyButton text={location.path} label={t('detail.copy.path')} />}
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
  const appKey = isAppKey(item.secretType, item.path);
  return (
    <>
      {!query.data && <Detected at={item.createdAt} />}
      <Loaded query={query} kind="secretAlert">
        {(data) => <Urgency data={data} appKey={appKey} detectedAt={item.createdAt} />}
      </Loaded>
      {/* Numerados porque el orden importa. */}
      <Todo
        steps={
          appKey
            ? APP_KEY_STEPS.map((step) => t(`detail.secret.appKey.step.${step}`))
            : STEPS.map((step) => t(`detail.secret.step.${step}`))
        }
        before={
          appKey && (
            <>
              <p>
                <strong>{t('detail.secret.appKey.check')}</strong>
              </p>
              <p>{t('detail.secret.appKey.about')}</p>
            </>
          )
        }
      />
      {query.data && <Locations item={item} data={query.data} />}
      {query.data && <AlertFacts data={query.data} />}
      <p className={styles['note']}>{t('detail.secret.hidden')}</p>
    </>
  );
}
