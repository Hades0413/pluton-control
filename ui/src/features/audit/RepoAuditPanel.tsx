import { useTranslation } from 'react-i18next';
import type { Check } from '../../bindings/Check';
import type { RepoAudit } from '../../bindings/RepoAudit';
import { CopyButton } from '../../components/CopyButton';
import { OpenLink } from '../../components/OpenLink';
import { DetailPanel, GonePanel } from '../detail/DetailPanel';
import { Section } from '../detail/parts';
import type { Selection } from '../detail/selection';
import { SETTINGS_PAGE, snippetOf } from './audit';
import styles from './Audit.module.css';
import { LevelBadge, StateBadge } from './AuditView';

function Failed({ check, audit }: { check: Check; audit: RepoAudit }) {
  const { t } = useTranslation();
  const { rule, detail } = check;
  const page = SETTINGS_PAGE[rule];
  const snippet = snippetOf(rule);
  const file =
    rule === 'dependabotConfig' ? audit.dependabotYml : snippet && t(`audit.snippet.${snippet}`);
  const name = `${audit.repo.owner}/${audit.repo.name}`;
  const title = t(`audit.rule.${rule}.title`);
  return (
    <li className={styles['check']}>
      <div className={styles['ruleHead']}>
        <h4>{title}</h4>
        <LevelBadge level={check.level} />
      </div>
      <p>{t(`audit.rule.${rule}.why`)}</p>
      <p>
        <strong>{t('audit.howTo')}</strong> {t(`audit.rule.${rule}.fix`)}
      </p>
      {detail.length > 0 && (
        <ul className={styles['detail']} aria-label={t('audit.detail')}>
          {detail.map((each) => (
            <li key={each}>
              <code>{each}</code>
            </li>
          ))}
        </ul>
      )}
      {page && (
        <div>
          <OpenLink
            url={`${audit.url}/${page}`}
            label={t('audit.openSetting')}
            subject={`${title}, ${name}`}
          />
        </div>
      )}
      {file && (
        <>
          <pre className={styles['file']} tabIndex={0} aria-label={t('audit.file', { title })}>
            {file}
          </pre>
          <div>
            <CopyButton text={file} label={t('audit.copy')} />
          </div>
        </>
      )}
    </li>
  );
}

export function RepoAuditPanel({
  audit,
  selection,
}: {
  audit: RepoAudit | undefined;
  selection: Selection;
}) {
  const { t } = useTranslation();
  if (!audit) {
    return <GonePanel selection={selection} />;
  }
  const name = `${audit.repo.owner}/${audit.repo.name}`;
  const of = (state: Check['outcome']['state']) =>
    audit.checks.filter((check) => check.outcome.state === state);
  const failed = of('fail');
  const unknown = of('unknown');
  const passed = of('pass');
  const skipped = of('notApplicable');
  return (
    <DetailPanel
      selection={selection}
      title={name}
      context={<StateBadge audit={audit} />}
      link={{ url: audit.url, subject: name }}
    >
      {failed.length > 0 && (
        <Section title={t('audit.outcome.fail')}>
          <ul className={styles['checks']}>
            {failed.map((check) => (
              <Failed key={check.rule} check={check} audit={audit} />
            ))}
          </ul>
        </Section>
      )}
      {unknown.length > 0 && (
        <Section title={t('audit.outcome.unknown')}>
          <ul className={styles['plain']}>
            {unknown.map(({ rule, outcome }) => (
              <li key={rule}>
                <strong>{t(`audit.rule.${rule}.title`)}</strong>
                {outcome.state === 'unknown' && ` — ${t(`audit.unknown.${outcome.reason}`)}`}
              </li>
            ))}
          </ul>
        </Section>
      )}
      {passed.length > 0 && (
        <Section title={t('audit.outcome.pass')}>
          <ul className={styles['plain']}>
            {passed.map(({ rule }) => (
              <li key={rule}>{t(`audit.rule.${rule}.title`)}</li>
            ))}
          </ul>
        </Section>
      )}
      {skipped.length > 0 && (
        <Section title={t('audit.outcome.notApplicable')}>
          <ul className={styles['plain']}>
            {skipped.map(({ rule, outcome }) => (
              <li key={rule}>
                {t(`audit.rule.${rule}.title`)}
                {outcome.state === 'notApplicable' && ` — ${t(`audit.na.${outcome.reason}`)}`}
              </li>
            ))}
          </ul>
        </Section>
      )}
    </DetailPanel>
  );
}
