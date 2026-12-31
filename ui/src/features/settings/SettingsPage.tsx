import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAccounts, useDataStatus, useSettings, useStoreSettings } from '../../app/queries';
import { useSession } from '../../app/session';
import type { AccessState } from '../../bindings/AccessState';
import type { Account } from '../../bindings/Account';
import { Age } from '../../components/Age';
import { Badge, type Tone } from '../../components/Badge';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import { List } from '../../components/List';
import { OpenLink } from '../../components/OpenLink';
import { QueryView } from '../../components/QueryView';
import { Row } from '../../components/Row';
import { Empty, ErrorState } from '../../components/States';
import { Explain, Why } from '../help/Help';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { ConnectDialog } from '../accounts/ConnectDialog';
import { AssistantSettings } from '../assistant/AssistantSettings';
import { useJump } from '../assistant/jump';
import { GitHubSession } from '../github/GitHubSession';
import { NoteSection } from '../note/NoteSection';
import { NEW_TOKEN_URL } from '../accounts/permissions';
import { RemoteHistory } from '../remote/RemoteHistory';
import { OWNER_KEY, useOwner } from '../owner/scope';
import { DisconnectDialog } from './DisconnectDialog';
import { Notices } from './Notices';
import { Preferences } from './Preferences';
import { Rules } from './Rules';
import { Updates } from './Updates';
import { useCurrentSection } from './currentSection';
import styles from './Settings.module.css';
import { Sources } from './Sources';

const ACCESS_TONES: Record<AccessState, Tone> = {
  granted: 'ok',
  pendingApproval: 'warning',
  unauthorized: 'danger',
  keyringLocked: 'warning',
};

function AccountRow({
  account,
  onDisconnect,
}: {
  account: Account;
  onDisconnect: (account: Account) => void;
}) {
  const { t } = useTranslation();
  return (
    <Row
      aside={
        <>
          <Hide account={account} />
          {account.hidden && <Badge tone="neutral">{t('owner.hiddenBadge')}</Badge>}
          <Badge tone={ACCESS_TONES[account.access]}>{t(`access.${account.access}`)}</Badge>
          {account.expiresAt !== null && (
            <span className={`${styles['muted']} ${styles['expiry']}`}>
              {t('accounts.expires')} <Age at={account.expiresAt} />
            </span>
          )}
          {(account.access === 'pendingApproval' || account.access === 'unauthorized') && (
            <OpenLink
              url={NEW_TOKEN_URL}
              label={t('accounts.createToken')}
              subject={account.owner}
            />
          )}
          <span className={styles['end']}>
            <Button
              variant="danger"
              aria-label={t('accounts.disconnectOf', { owner: account.owner })}
              onClick={() => onDisconnect(account)}
            >
              {t('accounts.disconnect')}
            </Button>
          </span>
        </>
      }
    >
      <span className={styles['name']}>{account.owner}</span>
      <span className={styles['muted']}>{t(`ownerType.${account.ownerType}`)}</span>
      {account.access !== 'granted' && <span>{t(`accessAdvice.${account.access}`)}</span>}
    </Row>
  );
}

/** Oculta o vuelve a enseñar un propietario. La preferencia es la lista completa. */
function Hide({ account }: { account: Account }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const session = useSession();
  const chosen = useOwner().selected;
  const store = useStoreSettings();
  const settings = useSettings().data;
  const [sending, setSending] = useState(false);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);

  if (!settings) {
    return null;
  }
  const change = (hide: boolean) => {
    // GitHub no distingue mayúsculas en los propietarios.
    const others = settings.preferences.hiddenOwners.filter(
      (owner) => owner.toLowerCase() !== account.owner.toLowerCase(),
    );
    setSending(true);
    setFailure(null);
    transport
      .setPreference({ key: 'hiddenOwners', value: hide ? [...others, account.owner] : others })
      .then(
        (next) => {
          store(next);
          // Oculto deja de estar elegido, también si después se vuelve a mostrar.
          if (hide && chosen === account.owner) {
            session.set(OWNER_KEY, '');
          }
          session.forget('detail.');
        },
        (error: unknown) => setFailure(errorCode(error)),
      )
      .finally(() => setSending(false));
  };

  return (
    <>
      <Checkbox
        label={
          <span>
            {t('owner.hideShort')}
            <span className="visually-hidden"> {account.owner}</span>
          </span>
        }
        checked={account.hidden}
        disabled={sending}
        onChange={change}
      />
      {failure && <ErrorState code={failure} />}
    </>
  );
}

/** Las secciones, en el orden de la página; cada una es el `id` de su título. */
const SECTIONS = [
  // GitHub: con qué cuentas, qué se ha hecho, qué se mira y cómo va.
  ['accounts', 'accounts.title'],
  ['actions', 'remote.history.title'],
  ['rules', 'rules.title'],
  ['sync', 'sync.title'],
  // La aplicación.
  ['appearance', 'preferences.title'],
  ['menu', 'menu.title'],
  ['mypc', 'pc.title'],
  ['startup', 'startup.title'],
  ['files', 'config.title'],
  // Lo que avisa o ayuda.
  ['notices', 'noticeSettings.title'],
  ['note', 'note.title'],
  ['assistant', 'assistant.title'],
  ['version', 'update.title'],
] as const;

function Index() {
  const { t } = useTranslation();
  const [current, jumped] = useCurrentSection(SECTIONS.map(([id]) => id));
  const list = useRef<HTMLUListElement>(null);
  // En la tira estrecha, la sección actual no puede quedar fuera; scrollIntoView movería la página.
  useEffect(() => {
    const strip = list.current;
    const item = strip?.querySelector('[aria-current]')?.parentElement;
    if (strip && item) {
      strip.scrollLeft = item.offsetLeft - (strip.clientWidth - item.offsetWidth) / 2;
    }
  }, [current]);
  return (
    <nav className={styles['index']} aria-label={t('settings.index')}>
      <ul ref={list}>
        {SECTIONS.map(([id, title]) => (
          <li key={id}>
            <button
              type="button"
              aria-current={id === current ? 'true' : undefined}
              onClick={() => {
                const heading = document.getElementById(id);
                jumped(id);
                heading?.setAttribute('tabindex', '-1');
                heading?.focus();
                heading?.scrollIntoView?.({ block: 'start' });
              }}
            >
              {t(title)}
            </button>
          </li>
        ))}
      </ul>
    </nav>
  );
}

export function SettingsPage() {
  const { t } = useTranslation();
  const [connecting, setConnecting] = useState(false);
  const [disconnecting, setDisconnecting] = useState<Account | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const accounts = useAccounts();
  const status = useDataStatus();
  useJump();

  return (
    <div className={styles['page']}>
      <div className={styles['layout']}>
        <Index />
        <div className={styles['sections']}>
          <section className={styles['section']} aria-labelledby="accounts">
            <h2 id="accounts" ref={heading} tabIndex={-1}>
              {t('accounts.title')}
            </h2>
            <Why>{t('why.accounts')}</Why>
            <Explain term="token" />
            <QueryView query={accounts}>
              {({ accounts: all }) =>
                all.length === 0 ? (
                  <Empty>{t('accounts.none')}</Empty>
                ) : (
                  <List
                    id="accounts"
                    label={t('accounts.title')}
                    items={all}
                    itemKey={(account) => account.id}
                  >
                    {(account) => <AccountRow account={account} onDisconnect={setDisconnecting} />}
                  </List>
                )
              }
            </QueryView>
            <p className={styles['muted']}>{t('owner.hideHelp')}</p>
            <div className={styles['actions']}>
              <Button variant="primary" onClick={() => setConnecting(true)}>
                {t('accounts.connect')}
              </Button>
            </div>
            <GitHubSession onSignIn={() => setConnecting(true)} />
          </section>
          <section className={styles['section']} aria-labelledby="actions">
            <h2 id="actions">{t('remote.history.title')}</h2>
            <Why>{t('remote.history.why')}</Why>
            <RemoteHistory />
          </section>
          <Rules />
          <section className={styles['section']} aria-labelledby="sync">
            <h2 id="sync">{t('sync.title')}</h2>
            <Why>{t('why.sync')}</Why>
            <QueryView query={status}>
              {(data) => <Sources data={data} accounts={accounts.data?.accounts ?? []} />}
            </QueryView>
          </section>
          <Preferences />
          <Notices />
          <section className={styles['section']} aria-labelledby="note">
            <h2 id="note">{t('note.title')}</h2>
            <Why>{t('why.note')}</Why>
            <NoteSection />
          </section>
          <section className={styles['section']} aria-labelledby="assistant">
            <h2 id="assistant">{t('assistant.title')}</h2>
            <AssistantSettings />
          </section>
          <Updates />
        </div>
      </div>
      {connecting && <ConnectDialog onClose={() => setConnecting(false)} />}
      {disconnecting && (
        <DisconnectDialog
          account={disconnecting}
          onClose={(removed) => {
            setDisconnecting(null);
            // La fila de la cuenta desaparece: el foco va al título de la sección.
            if (removed) {
              requestAnimationFrame(() => heading.current?.focus());
            }
          }}
        />
      )}
    </div>
  );
}
