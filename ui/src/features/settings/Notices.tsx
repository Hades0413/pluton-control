/** Qué avisa el escritorio y cuándo calla. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useSettings, useStoreSettings } from '../../app/queries';
import type { NoticeClass } from '../../bindings/NoticeClass';
import type { PreferenceChange } from '../../bindings/PreferenceChange';
import { Checkbox } from '../../components/Checkbox';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import styles from './Settings.module.css';

const CLASSES: NoticeClass[] = [
  'leakedSecret',
  'criticalAlert',
  'brokenCi',
  'failedDeployment',
  'token',
];
/** De 22:00 a 8:00. */
const NIGHT = { from: 22 * 60, to: 8 * 60 };

const clock = (minutes: number) =>
  `${String(Math.floor(minutes / 60)).padStart(2, '0')}:${String(minutes % 60).padStart(2, '0')}`;

function minutes(value: string): number | null {
  const found = /^(\d{2}):(\d{2})/.exec(value);
  return found ? Number(found[1]) * 60 + Number(found[2]) : null;
}

function TimeField({
  label,
  value,
  onChange,
}: {
  label: string;
  value: number;
  onChange: (value: number) => void;
}) {
  return (
    <label className={styles['time']}>
      {label}
      <input
        type="time"
        value={clock(value)}
        onChange={(event) => {
          const chosen = minutes(event.target.value);
          if (chosen !== null) {
            onChange(chosen);
          }
        }}
      />
    </label>
  );
}

export function Notices() {
  const { t } = useTranslation();
  const transport = useTransport();
  const store = useStoreSettings();
  const settings = useSettings().data;
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  if (!settings) {
    return null;
  }
  const { enabled, muted, repoNames, quiet } = settings.preferences.notices;
  const change = (next: PreferenceChange) => {
    setFailure(null);
    transport.setPreference(next).then(store, (error: unknown) => setFailure(errorCode(error)));
  };
  const hours = (next: { from: number; to: number } | null) =>
    change({ key: 'quietHours', value: next });
  return (
    <section className={styles['section']} aria-labelledby="notices">
      <h2 id="notices">{t('noticeSettings.title')}</h2>
      <p className={styles['muted']}>{t('noticeSettings.help')}</p>
      <Checkbox
        label={t('noticeSettings.enabled')}
        checked={enabled}
        onChange={(value) => change({ key: 'notices', value })}
      />
      {enabled && (
        <>
          <fieldset className={styles['group']}>
            <legend>{t('noticeSettings.classes')}</legend>
            {CLASSES.map((each) => (
              <Checkbox
                key={each}
                label={t(`noticeSettings.${each}`)}
                checked={!muted.includes(each)}
                onChange={(checked) =>
                  change({
                    key: 'mutedNotices',
                    value: checked ? muted.filter((other) => other !== each) : [...muted, each],
                  })
                }
              />
            ))}
          </fieldset>
          <Checkbox
            label={t('noticeSettings.repoNames')}
            checked={repoNames}
            onChange={(value) => change({ key: 'noticeRepoNames', value })}
          />
          <Checkbox
            label={t('noticeSettings.quiet')}
            checked={quiet !== null}
            onChange={(checked) => hours(checked ? NIGHT : null)}
          />
          {quiet && (
            <>
              <div className={styles['actions']}>
                <TimeField
                  label={t('noticeSettings.from')}
                  value={quiet.from}
                  onChange={(from) => hours({ ...quiet, from })}
                />
                <TimeField
                  label={t('noticeSettings.to')}
                  value={quiet.to}
                  onChange={(to) => hours({ ...quiet, to })}
                />
              </div>
              <p className={styles['muted']}>{t('noticeSettings.quietHelp')}</p>
            </>
          )}
        </>
      )}
      {failure && <ErrorState code={failure} />}
    </section>
  );
}
