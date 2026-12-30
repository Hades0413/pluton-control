/** Lo que caduca: los tokens conectados y lo que la persona apunta. Nunca el valor de una clave. */
import { useState, type SubmitEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { useCalendar } from '../../app/queries';
import { href } from '../../app/router';
import type { Calendar } from '../../bindings/Calendar';
import type { CalendarExport } from '../../bindings/CalendarExport';
import type { Expiration } from '../../bindings/Expiration';
import { Badge } from '../../components/Badge';
import { Button } from '../../components/Button';
import { Dialog, DialogActions } from '../../components/Dialog';
import { Field } from '../../components/Field';
import { List } from '../../components/List';
import { QueryView } from '../../components/QueryView';
import { Row } from '../../components/Row';
import { Empty, ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { Why } from '../help/Help';
import styles from './Calendar.module.css';
import { dueKey, formatDay } from './dates';
import { ExpirationForm } from './ExpirationForm';

const TONES = { expired: 'danger', soon: 'warning', later: 'neutral' } as const;
const keyOf = (entry: Expiration) =>
  entry.id === null ? `token-${entry.accountId}` : `entry-${entry.id}`;

/** A partir de estos días la barra de tiempo está vacía. */
const HORIZON_DAYS = 90;
const GROUPS = ['expired', 'soon', 'later'] as const;

/** El día en grande, para recorrer la lista de un vistazo. */
function DateBlock({ date, language }: { date: string; language: string }) {
  const at = new Date(`${date}T00:00:00Z`);
  const part = (options: Intl.DateTimeFormatOptions) =>
    new Intl.DateTimeFormat(language, { ...options, timeZone: 'UTC' }).format(at);
  return (
    <time className={styles['date']} dateTime={date} title={formatDay(date, language)}>
      {!Number.isNaN(at.getTime()) && (
        <>
          <span className={styles['day']}>{part({ day: 'numeric' })}</span>
          <span>{part({ month: 'short' })}</span>
          <span className={styles['muted']}>{part({ year: 'numeric' })}</span>
        </>
      )}
    </time>
  );
}

function Entry({
  entry,
  onEdit,
  onRemove,
}: {
  entry: Expiration;
  onEdit: () => void;
  onRemove: () => void;
}) {
  const { t, i18n } = useTranslation();
  const name = entry.id === null ? t('calendar.tokenOf', { owner: entry.name }) : entry.name;
  const { key, count } = dueKey(entry.daysLeft);
  return (
    <Row
      aside={
        <span className={styles['actions']}>
          {entry.id === null ? (
            <a className={styles['link']} href={href('settings')}>
              {t('calendar.renewToken')}
            </a>
          ) : (
            <>
              <Button
                aria-label={t('link.of', { action: t('calendar.editShort'), subject: name })}
                onClick={onEdit}
              >
                {t('calendar.editShort')}
              </Button>
              <Button
                aria-label={t('link.of', { action: t('calendar.remove'), subject: name })}
                onClick={onRemove}
              >
                {t('calendar.remove')}
              </Button>
            </>
          )}
        </span>
      }
    >
      <div className={styles['entry']}>
        <DateBlock date={entry.date} language={i18n.language} />
        <div className={styles['about']}>
          <span className={styles['name']}>{name}</span>
          {entry.purpose && <span>{entry.purpose}</span>}
          {entry.renewAt && (
            <span className={styles['muted']}>
              {t('calendar.renewsAt', { where: entry.renewAt })}
            </span>
          )}
        </div>
        <div className={`${styles['left']} ${styles[entry.status]}`}>
          <Badge tone={TONES[entry.status]}>{t(key, { count })}</Badge>
          {/* Cuanto más llena, más cerca: repite lo que ya dice el texto. */}
          {entry.daysLeft < HORIZON_DAYS && (
            <progress
              aria-hidden="true"
              max={HORIZON_DAYS}
              value={HORIZON_DAYS - Math.max(0, entry.daysLeft)}
            />
          )}
        </div>
      </div>
    </Row>
  );
}

function Export() {
  const { t } = useTranslation();
  const transport = useTransport();
  const [path, setPath] = useState(() => t('calendar.defaultPath'));
  const [done, setDone] = useState<CalendarExport | null>(null);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const save = (event: SubmitEvent) => {
    event.preventDefault();
    setDone(null);
    setFailure(null);
    transport.exportCalendar(path).then(setDone, (error: unknown) => setFailure(errorCode(error)));
  };
  return (
    <section className={styles['export']} aria-labelledby="export">
      <h2 id="export">{t('calendar.export.title')}</h2>
      <p className={styles['muted']}>{t('calendar.export.note')}</p>
      <form className={styles['exportForm']} onSubmit={save}>
        <Field
          label={t('calendar.export.path')}
          hint={t('calendar.export.hint')}
          value={path}
          onChange={(event) => setPath(event.target.value)}
          required
          spellCheck={false}
          autoComplete="off"
        />
        <div>
          <Button type="submit">{t('calendar.export.button')}</Button>
        </div>
      </form>
      <p role="status">
        {done && t('calendar.export.done', { count: done.count, path: done.path })}
      </p>
      {failure && <ErrorState code={failure} />}
    </section>
  );
}

function Entries({ calendar }: { calendar: Calendar }) {
  const { t } = useTranslation();
  const transport = useTransport();
  // `undefined`: el formulario está cerrado; `null`: es una nueva.
  const [editing, setEditing] = useState<Expiration | null | undefined>(undefined);
  const [removing, setRemoving] = useState<Expiration | null>(null);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const remove = (id: number) => {
    setRemoving(null);
    setFailure(null);
    transport.deleteExpiration(id).catch((error: unknown) => setFailure(errorCode(error)));
  };
  const add = (
    <Button variant="primary" onClick={() => setEditing(null)}>
      {t('calendar.add')}
    </Button>
  );
  // Lo más próximo primero.
  const sorted = [...calendar.entries].sort((x, y) => x.date.localeCompare(y.date));
  return (
    <>
      <div className={styles['top']}>
        <Why>{t('calendar.intro')}</Why>
        {calendar.entries.length > 0 && <div>{add}</div>}
      </div>
      {failure && <ErrorState code={failure} />}
      {calendar.entries.length === 0 ? (
        <Empty glyph="calendar" action={add}>
          {t('calendar.empty')}
        </Empty>
      ) : (
        GROUPS.map((group) => {
          const items = sorted.filter((entry) => entry.status === group);
          if (items.length === 0) {
            return null;
          }
          const title = t(`calendar.group.${group}`);
          return (
            <section key={group} className={styles['group']} aria-labelledby={`due-${group}`}>
              <h2 id={`due-${group}`}>{title}</h2>
              <List id={`calendar.${group}`} label={title} items={items} itemKey={keyOf}>
                {(entry) => (
                  <Entry
                    entry={entry}
                    onEdit={() => setEditing(entry)}
                    onRemove={() => setRemoving(entry)}
                  />
                )}
              </List>
            </section>
          );
        })
      )}
      {calendar.entries.length > 0 && <Export />}
      {editing !== undefined && (
        <ExpirationForm entry={editing} onClose={() => setEditing(undefined)} />
      )}
      {removing !== null && removing.id !== null && (
        <Dialog
          title={t('calendar.removeTitle', { name: removing.name })}
          onClose={() => setRemoving(null)}
        >
          <p>{t('calendar.removeNote')}</p>
          <DialogActions>
            <Button data-autofocus="" onClick={() => setRemoving(null)}>
              {t('calendar.keep')}
            </Button>
            <Button variant="danger" onClick={() => remove(removing.id ?? 0)}>
              {t('calendar.removeConfirm')}
            </Button>
          </DialogActions>
        </Dialog>
      )}
    </>
  );
}

export function CalendarPage() {
  return (
    <QueryView query={useCalendar()}>{(calendar) => <Entries calendar={calendar} />}</QueryView>
  );
}
