/** El contenido del panel para cada clase de elemento de «Hoy». */
import { useTranslation } from 'react-i18next';
import { href } from '../../app/router';
import type { InboxItem } from '../../bindings/InboxItem';
import { Age } from '../../components/Age';
import { OpenLink } from '../../components/OpenLink';
import { AskSlot } from '../assistant/AskSlot';
import calendarStyles from '../calendar/Calendar.module.css';
import { formatDay } from '../calendar/dates';
import { RunPanel } from '../ci/RunPanel';
import { NEW_TOKEN_URL } from '../accounts/permissions';
import { ItemDate } from '../today/ItemDate';
import { AlertDetail } from './AlertDetail';
import { describeRun } from '../ci/jargon';
import styles from './Detail.module.css';
import { Facts, Section } from './parts';
import { PullDetail } from './PullDetail';
import { SecretDetail } from './SecretDetail';

export function ItemBody({ item }: { item: InboxItem }) {
  const { t, i18n } = useTranslation();
  const ask = (kind: 'dependencyAlert' | 'secret' | 'pullRequest', number: number) =>
    'repo' in item && <AskSlot subject={{ kind, repoId: item.repo.id, number }} />;
  switch (item.kind) {
    case 'dependencyAlert':
      return (
        <>
          {ask('dependencyAlert', item.number)}
          <AlertDetail item={item} />
        </>
      );
    case 'leakedSecret':
      return (
        <>
          {ask('secret', item.number)}
          <SecretDetail item={item} />
        </>
      );
    case 'greenPullRequest':
      return (
        <>
          {ask('pullRequest', item.number)}
          <PullDetail item={item} />
        </>
      );
    case 'brokenDefaultBranch':
      return (
        <>
          <p className={styles['dated']}>
            <ItemDate item={item} />
          </p>
          <Facts
            items={[
              [t('detail.ci.workflow'), describeRun(item.workflow, t)],
              [t('detail.ci.branch'), item.branch],
            ]}
          />
          <RunPanel key={item.runId} repoId={item.repo.id} runId={item.runId} />
        </>
      );
    case 'failedDeployment':
      return (
        <>
          <Facts
            items={[
              [t('detail.deployment.environment'), item.environment],
              [t('detail.deployment.failed'), <Age key="age" at={item.createdAt} />],
            ]}
          />
          <Section title={t('detail.todo')}>
            <p>{t('detail.deployment.advice')}</p>
          </Section>
        </>
      );
    case 'expiration':
      return (
        <>
          <Facts
            items={[
              [t('calendar.date'), formatDay(item.date, i18n.language)],
              ...(item.renewAt ? [[t('calendar.renewAt'), item.renewAt] as const] : []),
            ]}
          />
          <Section title={t('detail.todo')}>
            <p>{t('calendar.advice')}</p>
            <a className={calendarStyles['link']} href={href('calendar')}>
              {t('calendar.open')}
            </a>
          </Section>
        </>
      );
    case 'token':
      return (
        <>
          <p>
            {t(`token.${item.issue.kind}`)}
            {item.issue.kind === 'expiring' && (
              <>
                {' '}
                <Age at={item.issue.expiresAt} />
              </>
            )}
          </p>
          <Section title={t('detail.todo')}>
            <p>{t(`detail.token.${item.issue.kind}`)}</p>
            <div>
              <OpenLink
                url={NEW_TOKEN_URL}
                label={t('accounts.createToken')}
                subject={item.owner}
              />
            </div>
          </Section>
        </>
      );
  }
}
