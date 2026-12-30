/**
 * «Mi PC»: solo para mirar. Se pide mientras la pantalla está a la vista, y nada más: al salir no queda nada guardado.
 */
import { useQuery } from '@tanstack/react-query';
import { useId, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { useSettings } from '../../app/queries';
import type { PcStatus } from '../../bindings/PcStatus';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { QueryView } from '../../components/QueryView';
import { Loading } from '../../components/States';
import { useTransport } from '../../transport/transport';
import { bytes, isLow, uptime } from './format';
import { PcSwitch } from './PcSwitch';
import styles from './Pc.module.css';

const EVERY_MS = 10_000;

function Card({ title, children }: { title: string; children: ReactNode }) {
  const id = useId();
  return (
    <section className={styles['card']} aria-labelledby={id}>
      <h2 id={id}>{title}</h2>
      {children}
    </section>
  );
}

/** Cuánto está ocupado, bien a la vista, y cuánto queda. */
function Room({ name, available, total }: { name: string; available: number; total: number }) {
  const { t, i18n } = useTranslation();
  const low = isLow(available, total);
  const share = new Intl.NumberFormat(i18n.language, {
    style: 'percent',
    maximumFractionDigits: 0,
  }).format(total > 0 ? (total - available) / total : 0);
  return (
    <div className={styles['room']} data-low={low ? '' : undefined}>
      <span className={styles['name']}>{name}</span>
      {low && <Badge tone="warning">{t('pc.low')}</Badge>}
      <span className={styles['share']}>{t('pc.share', { share })}</span>
      {/* La barra es lo ocupado. */}
      <progress max={total} value={total - available} aria-label={t('pc.used', { name })} />
      <span className={styles['muted']}>
        {t('pc.free', {
          free: bytes(available, i18n.language),
          total: bytes(total, i18n.language),
        })}
      </span>
    </div>
  );
}

function Status({ status }: { status: PcStatus }) {
  const { t, i18n } = useTranslation();
  const { disks, memory, uptimeSecs, rebootRequired, updates } = status;
  const unknown = <p className={styles['muted']}>{t('pc.unknown')}</p>;
  return (
    <div className={styles['cards']}>
      <Card title={t('pc.disks')}>
        {disks.length === 0
          ? unknown
          : disks.map((disk) => (
              <Room
                key={disk.mount}
                name={disk.mount}
                available={disk.available}
                total={disk.total}
              />
            ))}
      </Card>
      <Card title={t('pc.memory')}>
        {memory ? (
          <Room name={t('pc.ram')} available={memory.available} total={memory.total} />
        ) : (
          unknown
        )}
      </Card>
      <Card title={t('pc.reboot')}>
        {rebootRequired === null ? (
          unknown
        ) : (
          <p>
            <Badge tone={rebootRequired ? 'warning' : 'ok'}>
              {t(rebootRequired ? 'pc.rebootYes' : 'pc.rebootNo')}
            </Badge>
          </p>
        )}
        {uptimeSecs !== null && (
          <p className={styles['muted']}>
            {t('pc.uptime', { time: uptime(uptimeSecs, i18n.language) })}
          </p>
        )}
      </Card>
      <Card title={t('pc.updates')}>
        {updates ? (
          <>
            <p className={styles['muted']}>{t('pc.updatesSays')}</p>
            {/* Texto del sistema, tal cual y como texto. */}
            <ul className={styles['notice']}>
              {updates.lines.map((line, index) => (
                <li key={index}>{line}</li>
              ))}
            </ul>
            {updates.writtenAt !== null && (
              <p className={styles['muted']}>
                {t('pc.writtenAt')} <Age at={updates.writtenAt} />
              </p>
            )}
          </>
        ) : (
          <p className={styles['muted']}>{t('pc.updatesUnknown')}</p>
        )}
      </Card>
    </div>
  );
}

function Readings() {
  const transport = useTransport();
  const query = useQuery({
    queryKey: ['pc'],
    queryFn: () => transport.pc(),
    refetchInterval: EVERY_MS,
    // Con la ventana tapada no se sondea; el núcleo, además, no lee con ella oculta.
    refetchIntervalInBackground: false,
    refetchOnWindowFocus: true,
    staleTime: 0,
    gcTime: 0,
  });
  return (
    <QueryView query={query}>
      {({ status }) => (status ? <Status status={status} /> : <Loading />)}
    </QueryView>
  );
}

export function PcPage() {
  return (
    <QueryView query={useSettings()}>
      {(settings) => (
        <>
          {settings.preferences.myPc && <Readings />}
          <PcSwitch settings={settings} />
        </>
      )}
    </QueryView>
  );
}
