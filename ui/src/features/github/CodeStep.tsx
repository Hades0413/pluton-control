/** El código que se escribe en GitHub, en grande, con el tiempo que le queda. */
import { useEffect, useEffectEvent, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { DeviceCode } from '../../bindings/DeviceCode';
import { Button } from '../../components/Button';
import { CopyButton } from '../../components/CopyButton';
import { OpenLink } from '../../components/OpenLink';
import styles from './GitHub.module.css';

const left = (deadline: number) => Math.max(0, Math.ceil((deadline - Date.now()) / 1000));
const clock = (seconds: number) =>
  `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;

export function CodeStep({
  code,
  deadline,
  onExpire,
  onCancel,
}: {
  code: DeviceCode;
  deadline: number;
  onExpire: () => void;
  onCancel: () => void;
}) {
  const { t } = useTranslation();
  const [seconds, setSeconds] = useState(() => left(deadline));
  const tick = useEffectEvent(() => {
    const next = left(deadline);
    setSeconds(next);
    if (next === 0) {
      onExpire();
    }
  });
  useEffect(() => {
    const timer = setInterval(() => tick(), 1000);
    return () => clearInterval(timer);
  }, []);
  const address = code.verificationUri.replace(/^https:\/\//, '');

  return (
    <>
      <ol className={styles['steps']}>
        <li>
          <p>{t('github.code.open', { address })}</p>
          <OpenLink
            url={code.verificationUri}
            subject={address}
            label={t('github.code.openAction')}
            primary
          />
        </li>
        <li>
          <p id="device-code">{t('github.code.type')}</p>
          {/* Para un lector de pantalla, letra a letra. */}
          <p className="visually-hidden">{[...code.userCode].join(' ')}</p>
          <p className={styles['code']} aria-hidden="true">
            {code.userCode}
          </p>
          <CopyButton text={code.userCode} label={t('github.code.copy')} />
        </li>
      </ol>
      <p role="status">{t('github.code.waiting')}</p>
      <p className={styles['muted']}>{t('github.code.left', { time: clock(seconds) })}</p>
      <div>
        <Button onClick={onCancel}>{t('actions.cancel')}</Button>
      </div>
    </>
  );
}
