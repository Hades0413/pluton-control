/**
 * Revisión de seguridad: lo que conviene arreglar antes de subir. Primero el resumen y luego cada hallazgo con dónde
 * está, por qué importa y qué hacer. Nunca se enseña la credencial, y que no salga nada no se presenta como seguro.
 */
import { useQuery } from '@tanstack/react-query';
import { useEffect, useId, useRef, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { useInterface, useRemember } from '../../../app/remember';
import { useSessionState } from '../../../app/session';
import type { GitDependencyReport } from '../../../bindings/GitDependencyReport';
import type { GitFinding } from '../../../bindings/GitFinding';
import type { GitReviewScope } from '../../../bindings/GitReviewScope';
import type { GitReview } from '../../../bindings/GitReview';
import type { Severity } from '../../../bindings/Severity';
import { Badge, type Tone } from '../../../components/Badge';
import { Button } from '../../../components/Button';
import { Checkbox } from '../../../components/Checkbox';
import { Select } from '../../../components/Select';
import { CopyButton } from '../../../components/CopyButton';
import { OpenLink } from '../../../components/OpenLink';
import { Loading } from '../../../components/States';
import { errorCode, useTransport } from '../../../transport/transport';
import { ActionButton } from '../Action';
import { useGit } from '../context';
import { GitIcon } from '../GitIcon';
import { GitError } from '../Problem';
import type { Held } from '../tools/useActions';
import { dependenciesKey, stopsPush } from './gate';
import {
  areaOf,
  byPackage,
  cards,
  isBlocker,
  updates,
  type Affected,
  type Area,
  type Card,
} from './model';
import styles from './ReviewView.module.css';

const SCOPES: readonly GitReviewScope[] = ['outgoing', 'all', 'history'];

const TONES: Record<Severity, Tone> = {
  critical: 'danger',
  high: 'danger',
  medium: 'warning',
  low: 'neutral',
};

function SeverityBadge({ severity }: { severity: Severity | null }) {
  const { t } = useTranslation();
  return severity ? (
    <Badge tone={TONES[severity]}>{t(`git.review.severity.${severity}`)}</Badge>
  ) : (
    <Badge tone="neutral">{t('git.review.severity.unknown')}</Badge>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  const id = useId();
  return (
    <section className={styles['group']} aria-labelledby={id}>
      <h3 id={id}>{title}</h3>
      {children}
    </section>
  );
}

function Place({ finding }: { finding: GitFinding }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const { state, running, openFile, openCommit, openRebase } = useGit();
  const [noParent, setNoParent] = useState(false);
  const { path, line, commit, detail } = finding;

  const rebase = async (sha: string) => {
    setNoParent(false);
    const base = await transport.localCommit(state.repo.id, sha).then(
      ({ parents }) => parents[0],
      () => undefined,
    );
    if (base) {
      openRebase(base);
    } else {
      setNoParent(true);
    }
  };

  return (
    <li className={styles['place']}>
      <button
        type="button"
        className={styles['path']}
        onClick={() =>
          // Sin commit es de la carpeta: «quién escribió» enseña el archivo entero.
          commit
            ? openFile({ path, source: { sha: commit } })
            : openFile({ path, source: 'unstaged' }, 'blame')
        }
      >
        {line === null ? path : t('git.review.at', { path, line })}
      </button>
      {detail && <code>{detail}</code>}
      {commit && (
        <Button onClick={() => openCommit(commit)}>
          {t('git.review.commit', { sha: commit.slice(0, 7) })}
        </Button>
      )}
      {commit && isBlocker(finding) && (
        <ActionButton
          blocked={running !== null || state.operation !== null}
          onClick={() => void rebase(commit)}
        >
          {t('git.review.rebase')}
        </ActionButton>
      )}
      {noParent && (
        <span className={styles['muted']} role="alert">
          {t('git.review.noParent')}
        </span>
      )}
    </li>
  );
}

function FindingCard({ card }: { card: Card }) {
  const { t } = useTranslation();
  const name = card.onlyHistory && card.kind === 'secret' ? 'secretHistory' : card.kind;
  const steps = t(`git.review.kind.${name}.steps`, { returnObjects: true }) as string[];
  return (
    <article className={styles['card']} tabIndex={-1} data-finding="file">
      <div className={styles['cardHead']}>
        <h4>{t(`git.review.kind.${name}.title`)}</h4>
        <SeverityBadge severity={card.severity} />
      </div>
      <p>{t(`git.review.kind.${name}.why`)}</p>
      {card.onlyHistory && <p className={styles['strong']}>{t('git.review.onlyHistory')}</p>}
      <ul className={styles['places']} aria-label={t('git.review.where')}>
        {card.places.map((finding, at) => (
          <Place key={at} finding={finding} />
        ))}
      </ul>
      <p className={styles['strong']}>{t('git.review.todo')}</p>
      <ol className={styles['steps']}>
        {steps.map((step) => (
          <li key={step}>{step}</li>
        ))}
      </ol>
    </article>
  );
}

function Package({ affected }: { affected: Affected }) {
  const { t } = useTranslation();
  const { package: name, version, fixed, malware, advisories } = affected;
  const paths = [...new Set(advisories.flatMap(({ paths }) => paths))];
  const orders = updates(affected);
  // Actualizar lo instalado no cambia el archivo.
  const pinned = orders.length > 0 ? paths.filter((path) => path.endsWith('.txt')) : [];
  return (
    <article className={styles['card']} tabIndex={-1} data-finding="package">
      <div className={styles['cardHead']}>
        <h4>
          <code>{name}</code>
        </h4>
        <span>{!malware && fixed ? t('git.review.upgrade', { version, fixed }) : version}</span>
      </div>
      {malware && (
        <div className={styles['malware']}>
          <p className={styles['strong']}>{t('git.review.malware.title')}</p>
          <p>{t('git.review.malware.todo')}</p>
        </div>
      )}
      {!malware && !fixed && <p>{t('git.review.noFix')}</p>}
      <p className={styles['muted']}>{t('git.review.inFiles', { files: paths.join(', ') })}</p>
      <ul className={styles['advisories']}>
        {advisories.map((each) => (
          <li key={each.ghsa}>
            <SeverityBadge severity={each.severity} />
            <span className={styles['summaryText']}>{each.summary}</span>
            <OpenLink url={each.url} subject={each.ghsa} label={t('git.review.advisory')} />
          </li>
        ))}
      </ul>
      {orders.map(({ command, folder }) => (
        <div key={`${folder} ${command}`} className={styles['order']}>
          <code>{command}</code>
          <CopyButton text={command} label={t('git.review.copy')} />
          {folder && <span className={styles['muted']}>{t('git.review.folder', { folder })}</span>}
        </div>
      ))}
      {pinned.length > 0 && (
        <p>{t('git.review.requirements', { file: pinned.join(', '), pin: `${name}==${fixed}` })}</p>
      )}
      {orders.length > 0 && <p className={styles['muted']}>{t('git.review.run')}</p>}
    </article>
  );
}

function Dependencies({
  review,
  report,
  checking,
  error,
  onCheck,
}: {
  review: GitReview;
  report: GitDependencyReport | undefined;
  checking: boolean;
  error: unknown;
  onCheck: () => void;
}) {
  const { t } = useTranslation();
  const always = useInterface().reviewDependencies;
  const remember = useRemember();
  const [unsaved, setUnsaved] = useState(false);
  const spelled = review.lockfiles.some(
    ({ ecosystem }) => ecosystem === 'pip' || ecosystem === 'nuget',
  );
  const count = review.lockfiles.reduce((sum, each) => sum + each.packages, 0);

  return (
    <Section title={t('git.review.dependencies.title')}>
      {review.lockfiles.length === 0 ? (
        <p>{t('git.review.dependencies.none')}</p>
      ) : (
        <div className={styles['ask']}>
          <ActionButton
            variant={report ? 'secondary' : 'primary'}
            busy={checking}
            onClick={onCheck}
          >
            {checking
              ? t('git.busy.check')
              : t(report ? 'git.review.dependencies.again' : 'git.review.dependencies.check', {
                  count,
                })}
          </ActionButton>
          <p className={styles['muted']}>{t('git.review.dependencies.sent')}</p>
        </div>
      )}
      {review.unread.length > 0 && (
        <p className={styles['muted']}>
          {t('git.review.dependencies.unread', { files: review.unread.join(', ') })}
        </p>
      )}
      <Checkbox
        label={t('git.review.dependencies.always')}
        checked={always}
        onChange={(value) => {
          setUnsaved(false);
          remember({ key: 'reviewDependencies', value }).catch(() => setUnsaved(true));
        }}
      />
      {unsaved && <p role="alert">{t('git.review.dependencies.unsaved')}</p>}
      {error != null && !checking && (
        <>
          <p className={styles['strong']}>{t('git.review.dependencies.failed')}</p>
          <GitError code={errorCode(error)} />
        </>
      )}
      {report && (
        <>
          <p role="status">
            {report.packages === 0
              ? t('git.review.dependencies.nobody')
              : t(
                  report.vulnerabilities.length > 0
                    ? 'git.review.dependencies.asked'
                    : 'git.review.dependencies.clean',
                  { count: report.packages },
                )}
          </p>
          {report.skipped > 0 && (
            <p className={styles['muted']}>
              {t('git.review.dependencies.skipped', { count: report.skipped })}
            </p>
          )}
          {spelled && <p className={styles['muted']}>{t('git.review.dependencies.spelling')}</p>}
          {!report.complete && (
            <p className={styles['strong']}>{t('git.review.dependencies.incomplete')}</p>
          )}
          {byPackage(report.vulnerabilities).map((each) => (
            <Package key={each.key} affected={each} />
          ))}
        </>
      )}
    </Section>
  );
}

function Summary({
  review,
  scope,
  report,
  held,
}: {
  review: GitReview;
  scope: GitReviewScope;
  report: GitDependencyReport | undefined;
  held: Held | undefined;
}) {
  const { t } = useTranslation();
  const found = review.findings.filter(isBlocker).length;
  const packages = byPackage(report?.vulnerabilities.filter(stopsPush) ?? []).length;
  const blockers = found + packages;
  const notices = review.findings.length - found;
  const whole =
    review.complete &&
    review.more === 0 &&
    (report?.complete ?? true) &&
    held?.reason !== 'partial';
  // Parada por una clave que aquí no se ve: no se puede decir que no haya nada.
  const unseen = held?.reason === 'secrets' && found === 0;
  // Nada impide subir, pero hay algo grave que mirar: no se pinta de verde.
  const grave = review.findings.some(
    ({ severity }) => severity === 'critical' || severity === 'high',
  );
  const tone: Tone = blockers > 0 || unseen ? 'danger' : whole && !grave ? 'ok' : 'warning';
  return (
    <div className={styles['summary']} data-tone={tone} role="status">
      <p className={styles['verdict']}>
        <Badge tone={tone}>
          {unseen
            ? t('git.review.summary.unseen')
            : blockers > 0
              ? t('git.review.summary.blockers', { count: blockers })
              : t(whole ? 'git.review.summary.none' : 'git.review.summary.partial')}
        </Badge>
      </p>
      {unseen && held.output && <pre className={styles['output']}>{held.output}</pre>}
      <p>
        {t(scope === 'history' ? 'git.review.summary.history' : 'git.review.summary.commits', {
          count: review.commits,
        })}
      </p>
      {notices > 0 && <p>{t('git.review.summary.notices', { count: notices })}</p>}
      {review.more > 0 && <p>{t('git.review.summary.more', { count: review.more })}</p>}
      {!review.complete && <p>{t('git.review.summary.incomplete')}</p>}
      {review.unread.length > 0 && <p>{t('git.review.summary.unread')}</p>}
      {!report && review.lockfiles.length > 0 && <p>{t('git.review.summary.unasked')}</p>}
      <p className={styles['muted']}>{t('git.review.summary.limits')}</p>
    </div>
  );
}

export function ReviewView({ held, onClose }: { held?: Held | undefined; onClose: () => void }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const { state, running, act, ask } = useGit();
  const { id } = state.repo;
  const title = useRef<HTMLHeadingElement>(null);
  const root = useRef<HTMLElement>(null);
  const [chosen, setChosen] = useSessionState<GitReviewScope>(`git.review.scope.${id}`, 'outgoing');
  // Con la subida parada se enseña justo lo que iba a subir.
  const scope = held ? 'outgoing' : chosen;
  const query = useQuery({
    queryKey: ['git', 'review', id, scope, state.head],
    queryFn: () => transport.reviewRepo(id, scope),
    gcTime: 0,
  });
  // Nada sale del equipo hasta que se pide: aquí solo se lee lo ya pedido.
  const dependencies = useQuery({
    queryKey: dependenciesKey(id, state.head),
    queryFn: () => transport.checkDependencies(id),
    enabled: false,
  });
  useEffect(() => {
    title.current?.focus();
  }, [held]);
  const review = query.data;
  const report = dependencies.data;
  const found = (area: Area) =>
    cards(review?.findings.filter((each) => areaOf(each) === area) ?? []).map((card) => (
      <FindingCard key={`${card.kind} ${card.onlyHistory}`} card={card} />
    ));
  const before = found('before');
  const published = found('published');
  const code = found('code');
  const workflows = found('workflows');

  const serious = report?.vulnerabilities.some(stopsPush) ?? false;
  // Adónde lleva «Arreglarlo»; sin nada que enseñar, no se ofrece.
  const target =
    held?.reason === 'dependencies' && serious
      ? '[data-finding="package"]'
      : before.length > 0
        ? '[data-finding="file"]'
        : null;
  const fix = (target: string) => {
    const first = root.current?.querySelector<HTMLElement>(target);
    first?.scrollIntoView?.({ block: 'start' });
    first?.focus();
  };
  const pushAnyway = ({ action, reason }: Held) =>
    ask({
      kind: 'confirm',
      title: t('git.review.anyway.title'),
      body: t(`git.review.anyway.${reason}`),
      go: t('git.review.anyway.go'),
      run: () => {
        onClose();
        void act(reason === 'dependencies' ? action : { ...action, allowSecrets: true }, true);
      },
    });

  return (
    <section ref={root} className={styles['view']} aria-label={t('git.review.title')}>
      <div className={styles['row']}>
        <Button onClick={onClose}>
          <GitIcon name="back" />
          {t('git.file.back')}
        </Button>
        <h2 ref={title} tabIndex={-1} className={styles['heading']}>
          {t('git.review.title')}
        </h2>
        {!held && (
          <Select
            label={t('git.review.scope.label')}
            hideLabel
            value={chosen}
            options={SCOPES.map((each) => [each, t(`git.review.scope.${each}`)] as const)}
            onChange={setChosen}
          />
        )}
        <ActionButton busy={query.isFetching} onClick={() => void query.refetch()}>
          {t('git.review.again')}
        </ActionButton>
      </div>
      {held && (
        <div className={styles['held']}>
          <p className={styles['strong']}>{t(`git.review.held.${held.reason}`)}</p>
          <div className={styles['row']}>
            {target && (
              <Button variant="primary" onClick={() => fix(target)}>
                {t('git.review.fix')}
              </Button>
            )}
            <ActionButton
              variant="danger"
              blocked={running !== null}
              onClick={() => pushAnyway(held)}
            >
              {t('git.review.anyway.go')}
            </ActionButton>
          </div>
        </div>
      )}
      {query.isError ? (
        <GitError code={errorCode(query.error)} onRetry={() => void query.refetch()} />
      ) : !review ? (
        <Loading />
      ) : (
        <>
          <Summary review={review} scope={scope} report={report} held={held} />
          <Section title={t('git.review.before')}>
            {before.length === 0 && <p>{t('git.review.nothingBefore')}</p>}
            {before}
          </Section>
          {scope === 'history' && (
            <Section title={t('git.review.published')}>
              {published.length === 0 && <p>{t('git.review.nothingPublished')}</p>}
              {published}
            </Section>
          )}
          <Section title={t('git.review.code')}>
            <p className={styles['muted']}>{t('git.review.codeAbout')}</p>
            {code.length === 0 && <p>{t('git.review.noCode')}</p>}
            {code}
          </Section>
          <Dependencies
            review={review}
            report={report}
            checking={dependencies.isFetching}
            error={dependencies.error}
            onCheck={() => void dependencies.refetch()}
          />
          <Section title={t('git.review.workflows')}>
            {workflows.length === 0 && (
              <p>
                {t(scope === 'outgoing' ? 'git.review.noWorkflowsNew' : 'git.review.noWorkflows')}
              </p>
            )}
            {workflows}
          </Section>
        </>
      )}
    </section>
  );
}
