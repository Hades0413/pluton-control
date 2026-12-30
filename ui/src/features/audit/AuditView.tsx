import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAudit } from '../../app/queries';
import { useInterface } from '../../app/remember';
import { useSession } from '../../app/session';
import type { AuditReport } from '../../bindings/AuditReport';
import type { RepoAudit } from '../../bindings/RepoAudit';
import type { RuleLevel } from '../../bindings/RuleLevel';
import type { RuleSummary } from '../../bindings/RuleSummary';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { Button } from '../../components/Button';
import { DisclosureButton } from '../../components/Disclosure';
import { List } from '../../components/List';
import { FoldedNames } from '../../components/NameList';
import { showIndex } from '../../components/pages';
import { QueryView } from '../../components/QueryView';
import { RepoName } from '../../components/RepoName';
import { Row } from '../../components/Row';
import { RowButton } from '../../components/RowButton';
import { Select } from '../../components/Select';
import { Empty, ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { useSelection, type Selection } from '../detail/selection';
import { Why } from '../help/Help';
import { useOwner } from '../owner/scope';
import { failingRepos, missingRules, repoState } from './audit';
import styles from './Audit.module.css';
import { RepoAuditPanel } from './RepoAuditPanel';

const LEVELS = ['important', 'recommended', 'off'] as const;

export function LevelBadge({ level }: { level: RuleLevel }) {
  const { t } = useTranslation();
  return (
    <Badge tone={level === 'important' ? 'danger' : 'warning'}>{t(`audit.level.${level}`)}</Badge>
  );
}

/** Cuántos cumplen, en palabras y en una barra. */
function Proportion({ text, passing, total }: { text: string; passing: number; total: number }) {
  return (
    <span className={styles['proportion']}>
      <span>{text}</span>
      <progress max={total} value={passing} aria-label={text} />
    </span>
  );
}

function Missing({
  summary,
  repos,
  onOpen,
}: {
  summary: RuleSummary;
  repos: readonly RepoAudit[];
  onOpen: (key: string) => void;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const { rule, failing, passing, unknown } = summary;
  return (
    <li className={styles['rule']}>
      <div className={styles['ruleHead']}>
        <DisclosureButton open={open} onClick={() => setOpen(!open)}>
          {t(`audit.rule.${rule}.title`)}
        </DisclosureButton>
        <span>
          <LevelBadge level={summary.level} />
        </span>
        <Proportion
          text={t('audit.passingIn', { passing, count: failing + passing })}
          passing={passing}
          total={failing + passing}
        />
        <span className={styles['muted']}>
          {unknown > 0 && t('audit.unknownIn', { count: unknown })}
        </span>
      </div>
      {open && (
        <div className={styles['ruleBody']}>
          <p>{t(`audit.rule.${rule}.why`)}</p>
          <p>
            <strong>{t('audit.howTo')}</strong> {t(`audit.rule.${rule}.fix`)}
          </p>
          <FoldedNames
            id={`audit.${rule}`}
            label={t('audit.where')}
            items={failingRepos(rule, repos)}
            itemKey={({ repo }) => repo.id}
            name={({ repo }) => `${repo.owner}/${repo.name}`}
          >
            {({ repo }) => (
              <Button onClick={() => onOpen(repo.id)}>
                <RepoName owner={repo.owner} name={repo.name} />
              </Button>
            )}
          </FoldedNames>
        </div>
      )}
    </li>
  );
}

export function StateBadge({ audit }: { audit: RepoAudit }) {
  const { t } = useTranslation();
  const state = repoState(audit);
  switch (state.kind) {
    case 'unread':
      return <Badge tone="neutral">{t('audit.state.unread')}</Badge>;
    case 'skipped':
      return <Badge tone="neutral">{t(`audit.na.${state.reason}`)}</Badge>;
    case 'failing':
      return state.important > 0 ? (
        <Badge tone="danger">{t('audit.state.important', { count: state.important })}</Badge>
      ) : (
        <Badge tone="warning">{t('audit.state.recommended', { count: state.recommended })}</Badge>
      );
    case 'fine':
      // Con algo sin saber no se dice que cumple todo.
      return state.unknown > 0 ? (
        <Badge tone="neutral">{t('audit.state.nothingMissing')}</Badge>
      ) : (
        <Badge tone="ok">{t('audit.state.fine')}</Badge>
      );
  }
}

function AuditRow({ audit, selection }: { audit: RepoAudit; selection: Selection }) {
  const { t } = useTranslation();
  const state = repoState(audit);
  const unknown = 'unknown' in state ? state.unknown : 0;
  const selected = selection.selected === audit.repo.id;
  const passing = audit.checks.filter(({ outcome }) => outcome.state === 'pass').length;
  const judged = passing + audit.checks.filter(({ outcome }) => outcome.state === 'fail').length;
  return (
    <Row
      clickable
      selected={selected}
      aside={
        <>
          <span className={`${styles['muted']} ${styles['unknownCell']}`}>
            {unknown > 0 && t('audit.state.unknown', { count: unknown })}
          </span>
          <span className={styles['stateCell']}>
            <StateBadge audit={audit} />
          </span>
          <span className={styles['shareCell']}>
            {judged > 0 && (
              <Proportion
                text={t('audit.passingRules', { passing, count: judged })}
                passing={passing}
                total={judged}
              />
            )}
          </span>
        </>
      }
    >
      <RowButton
        rowKey={audit.repo.id}
        selected={selected}
        onOpen={() => selection.open(audit.repo.id)}
      >
        <RepoName owner={audit.repo.owner} name={audit.repo.name} />
      </RowButton>
    </Row>
  );
}

function Rules({
  rules,
  onChange,
}: {
  rules: readonly RuleSummary[];
  onChange: (rule: RuleSummary['rule'], level: RuleLevel) => void;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  // En un orden fijo: que no salten de sitio al cambiar el nivel de una.
  const ordered = [...rules].sort((a, b) =>
    t(`audit.rule.${a.rule}.title`).localeCompare(t(`audit.rule.${b.rule}.title`)),
  );
  return (
    <section>
      <DisclosureButton open={open} onClick={() => setOpen(!open)}>
        {t('audit.choose')}
      </DisclosureButton>
      {open && (
        <div className={styles['settings']}>
          {ordered.map(({ rule, level }) => (
            <Select
              key={rule}
              label={t(`audit.rule.${rule}.title`)}
              value={level}
              options={LEVELS.map((each) => [each, t(`audit.level.${each}`)] as const)}
              onChange={(next) => onChange(rule, next)}
            />
          ))}
        </div>
      )}
    </section>
  );
}

function Audit({ report }: { report: AuditReport }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const session = useSession();
  const { shows } = useOwner();
  const { pageSize } = useInterface();
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const repos = report.repos.filter(({ repo }) => shows(repo.owner));
  const missing = missingRules(report.rules, repos);
  const selection = useSelection(
    'audit',
    repos.map(({ repo }) => repo.id),
    (key) =>
      showIndex(
        session,
        'audit',
        repos.findIndex(({ repo }) => repo.id === key),
        pageSize,
      ),
  );
  const attempt = (work: Promise<void>) => {
    setFailure(null);
    work.catch((error: unknown) => setFailure(errorCode(error)));
  };
  const selected = repos.find(({ repo }) => repo.id === selection.selected);
  return (
    <>
      <Why>{t('audit.intro')}</Why>
      <div className={styles['toolbar']}>
        <p role="status">
          {report.running ? (
            t('audit.running', { count: report.pending })
          ) : report.checkedAt === null ? (
            t('audit.never')
          ) : (
            <>
              {t('audit.checked')} <Age at={report.checkedAt} />
              {report.pending > 0 && ` ${t('audit.pending', { count: report.pending })}`}
            </>
          )}
        </p>
        <Button disabled={report.running} onClick={() => attempt(transport.runAudit())}>
          {t('audit.run')}
        </Button>
      </div>
      {report.error && (
        <p className={styles['warning']} role="alert">
          {t('audit.failed', { reason: t(`syncError.${report.error}`) })}
        </p>
      )}
      {failure && <ErrorState code={failure} />}
      {repos.length === 0 ? (
        <Empty glyph="repos">{t('audit.empty')}</Empty>
      ) : (
        <>
          <h2>{t('audit.missing')}</h2>
          {missing.length === 0 ? (
            <Empty glyph="ok">{t('audit.nothingMissing')}</Empty>
          ) : (
            <ul className={styles['rules']}>
              {missing.map((summary) => (
                <Missing
                  key={summary.rule}
                  summary={summary}
                  repos={repos}
                  onOpen={selection.open}
                />
              ))}
            </ul>
          )}
          <h2>{t('audit.byRepo')}</h2>
          <div className={styles['byRepo']}>
            <List
              id="audit"
              label={t('audit.byRepo')}
              items={repos}
              itemKey={({ repo }) => repo.id}
            >
              {(audit) => <AuditRow audit={audit} selection={selection} />}
            </List>
          </div>
        </>
      )}
      <Rules
        rules={report.rules}
        onChange={(rule, level) => attempt(transport.setAuditRule(rule, level))}
      />
      {selection.selected !== null && <RepoAuditPanel audit={selected} selection={selection} />}
    </>
  );
}

export function AuditView() {
  return <QueryView query={useAudit()}>{(report) => <Audit report={report} />}</QueryView>;
}
