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
import { AlertDetail } from './AlertDetail';
import { Status, Todo } from './parts';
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
      // La rama, desde cuándo falla y la fecha van en la banda de la ejecución.
      return <RunPanel key={item.runId} repoId={item.repo.id} runId={item.runId} />;
    case 'failedDeployment':
      return (
        <>
          <Status
            tone="danger"
            title={t('priority.failedDeployment', { count: 1 })}
            figures={[
              [t('detail.deployment.environment'), item.environment],
              [t('detail.deployment.failed'), <Age key="age" at={item.createdAt} variant="full" />],
            ]}
          />
          <Todo steps={[t('detail.deployment.advice')]} />
        </>
      );
    case 'expiration':
      return (
        <>
          <Status
            tone="warning"
            title={`${t('calendar.date')} ${formatDay(item.date, i18n.language)}`}
            figures={item.renewAt ? [[t('calendar.renewAt'), item.renewAt]] : []}
          />
          <Todo steps={[t('calendar.advice')]} />
          <a className={calendarStyles['link']} href={href('calendar')}>
            {t('calendar.open')}
          </a>
        </>
      );
    case 'token':
      return (
        <>
          <Status
            tone={item.issue.kind === 'rejected' ? 'danger' : 'warning'}
            title={t(`token.${item.issue.kind}`)}
            figures={
              item.issue.kind === 'expiring'
                ? [[t('calendar.date'), <Age key="age" at={item.issue.expiresAt} variant="full" />]]
                : []
            }
          />
          <Todo steps={[t(`detail.token.${item.issue.kind}`)]} />
          <div>
            <OpenLink url={NEW_TOKEN_URL} label={t('accounts.createToken')} subject={item.owner} />
          </div>
        </>
      );
  }
}
