/** Qué falta, de quién, desde cuándo y qué pasa ahora. Lo que pide actuar, delante. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Age } from '../components/Age';
import { DisclosureButton } from '../components/Disclosure';
import { joinList } from '../format/list';
import styles from './DataNotice.module.css';
import { ACTIONABLE, type MissingData } from './dataState';
import { useAccounts } from './queries';
import { href } from './router';

function useSentence() {
  const { t } = useTranslation();
  const accounts = useAccounts().data?.accounts ?? [];
  const and = t('data.and');
  return ({ accountIds, resources }: MissingData) => {
    const owners = accounts
      .filter((account) => accountIds.includes(account.id))
      .map((account) => account.owner);
    const what = joinList(
      resources.map((each) => t(`data.missingOf.${each}`)),
      and,
    );
    return owners.length === 0
      ? t('data.missing', { what })
      : t('data.missingFrom', { what, owners: joinList(owners, and) });
  };
}

/** Desde cuándo son los datos que se ven de eso. */
function Since({ at }: { at: number | null }) {
  const { t } = useTranslation();
  return at === null ? (
    <>{t('data.neverRead')}</>
  ) : (
    <>
      {t('data.readAt')} <Age at={at} variant="relative" />.
    </>
  );
}

function Advice({ line }: { line: MissingData }) {
  const { t } = useTranslation();
  return (
    <>
      {t(`syncAdvice.${line.error}`)}{' '}
      {(line.error === 'unauthorized' || line.error === 'forbidden') && (
        <a href={href('settings')}>{t('accounts.goToSettings')}</a>
      )}
    </>
  );
}

export function Failures({ lines, rest }: { lines: MissingData[]; rest: boolean }) {
  const { t } = useTranslation();
  const sentence = useSentence();
  const urgent = lines.some(({ error }) => ACTIONABLE.includes(error));
  // Lo que pide actuar empieza desplegado.
  const [chosen, setOpen] = useState<boolean | null>(null);
  const open = chosen ?? urgent;
  const [only] = lines;
  const others = rest && <span className={styles['detail']}>{t('data.rest')}</span>;
  if (lines.length === 1 && only) {
    return (
      <>
        <span className={styles['missing']}>{sentence(only)}</span>
        <span className={styles['detail']}>
          <Since at={only.lastOk} />
        </span>
        {others}
        <span className={styles['detail']} data-keep={urgent || undefined}>
          <Advice line={only} />
        </span>
      </>
    );
  }
  return (
    <>
      <span className={styles['missing']}>{t('data.missingMany', { count: lines.length })}</span>
      {others}
      <span className={styles['fold']}>
        <DisclosureButton open={open} onClick={() => setOpen(!open)}>
          {t('data.which')}
        </DisclosureButton>
      </span>
      {open && (
        <ul className={styles['list']}>
          {lines.map((line) => (
            <li key={`${line.error} ${line.resources.join()}`}>
              {sentence(line)} <Since at={line.lastOk} /> <Advice line={line} />
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
