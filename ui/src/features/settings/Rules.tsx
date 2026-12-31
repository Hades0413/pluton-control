/** Etiquetas y exclusiones de cada propietario, y todo lo excluido para poder volver atrás. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAccounts, useSettings, useStoreSettings } from '../../app/queries';
import { useInterface, useRemember } from '../../app/remember';
import type { Scope } from '../../bindings/Scope';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import { List } from '../../components/List';
import { Row } from '../../components/Row';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { ScopeRules } from '../rules/ScopeRules';
import { sameScope, scopeName } from '../rules/scopes';
import styles from './Settings.module.css';

function Excluded({ excluded }: { excluded: Scope[] }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const store = useStoreSettings();
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const include = (target: Scope) => {
    setFailure(null);
    transport.setExclusion(target, false).then(store, (error: unknown) => {
      setFailure(errorCode(error));
    });
  };
  const name = (scope: Scope) =>
    scope.repo === null ? t('rules.wholeOwner', { owner: scope.owner }) : scopeName(scope);
  return (
    <>
      <h3>{t('rules.excluded')}</h3>
      {excluded.length === 0 ? (
        <p className={styles['muted']}>{t('rules.none')}</p>
      ) : (
        <List id="excluded" label={t('rules.excluded')} items={excluded} itemKey={scopeName}>
          {(scope) => (
            <Row
              aside={
                <Button
                  aria-label={t('rules.includeOf', { name: scopeName(scope) })}
                  onClick={() => include(scope)}
                >
                  {t('rules.include')}
                </Button>
              }
            >
              <span>{name(scope)}</span>
            </Row>
          )}
        </List>
      )}
      {failure && <ErrorState code={failure} />}
    </>
  );
}

export function Rules() {
  const { t } = useTranslation();
  const rules = useSettings().data?.labelRules;
  const accounts = useAccounts().data?.accounts ?? [];
  const { actOnLabeled } = useInterface();
  const remember = useRemember();
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  if (!rules) {
    return null;
  }
  const owners = [...new Set(accounts.map(({ owner }) => owner))].filter(
    (owner) => !rules.excluded.some((each) => sameScope(each, { owner, repo: null })),
  );
  return (
    <section className={styles['section']} aria-labelledby="rules">
      <h2 id="rules">{t('rules.title')}</h2>
      <p className={styles['muted']}>{t('rules.help')}</p>
      {owners.length > 0 && (
        <List
          id="rules.owners"
          label={t('rules.ownersLabel')}
          items={owners}
          itemKey={(owner) => owner}
        >
          {(owner) => (
            <Row aside={<ScopeRules target={{ owner, repo: null }} />}>
              <span className={styles['name']}>{owner}</span>
            </Row>
          )}
        </List>
      )}
      <Checkbox
        label={t('rules.act')}
        checked={actOnLabeled}
        onChange={(value) => {
          setFailure(null);
          remember({ key: 'actOnLabeled', value }).catch((error: unknown) =>
            setFailure(errorCode(error)),
          );
        }}
      />
      <p className={styles['muted']}>{t('rules.actWhy')}</p>
      {failure && <ErrorState code={failure} />}
      <Excluded excluded={rules.excluded} />
    </section>
  );
}
