/**
 * Validación en el borde. Cada esquema tiene que coincidir en los dos sentidos con su tipo generado desde Rust: si el
 * DTO cambia, `tsc` falla aquí.
 */
import { z } from 'zod';
import type { DownloadProgress } from '../bindings/DownloadProgress';
import type { SyncActivity } from '../bindings/SyncActivity';
import type { SyncRequest } from '../bindings/SyncRequest';
import type { UpdateInstall } from '../bindings/UpdateInstall';
import type { AccountsReport } from '../bindings/AccountsReport';
import type { AppInfo } from '../bindings/AppInfo';
import type { AppStatus } from '../bindings/AppStatus';
import type { CiReport } from '../bindings/CiReport';
import type { CommandError } from '../bindings/CommandError';
import type { CommitDetail } from '../bindings/CommitDetail';
import type { ConnectedAccount } from '../bindings/ConnectedAccount';
import type { DataStatus } from '../bindings/DataStatus';
import type { DependencyAlertDetail } from '../bindings/DependencyAlertDetail';
import type { Fonts } from '../bindings/Fonts';
import type { PullRequestDetail } from '../bindings/PullRequestDetail';
import type { PullsReport } from '../bindings/PullsReport';
import type { RepoOverview } from '../bindings/RepoOverview';
import type { RemovedAccount } from '../bindings/RemovedAccount';
import type { ReposReport } from '../bindings/ReposReport';
import type { BranchGraph } from '../bindings/BranchGraph';
import type { RunHistory } from '../bindings/RunHistory';
import type { WorkflowFile } from '../bindings/WorkflowFile';
import type { RunUpdate } from '../bindings/RunUpdate';
import type { SecretAlertDetail } from '../bindings/SecretAlertDetail';
import type { SecretCode } from '../bindings/SecretCode';
import type { Settings } from '../bindings/Settings';
import type { StepLog } from '../bindings/StepLog';
import type { TodayReport } from '../bindings/TodayReport';
import type { UpdateStatus } from '../bindings/UpdateStatus';

// La CSP no permite `eval`: que zod no intente compilar validadores.
z.config({ jitless: true });

type Exact<T, U> = [T] extends [U] ? ([U] extends [T] ? unknown : never) : never;

export function contract<T>() {
  return <S extends z.ZodType<T>>(schema: S & Exact<T, z.output<S>>): z.ZodType<T> => schema;
}

const time = z.number().nullable();

export const errorCodeSchema = z.enum([
  'cacheUnavailable',
  'cacheInUse',
  'startupFailed',
  'keyringLocked',
  'keyringUnavailable',
  'data',
  'config',
  'network',
  'rateLimited',
  'unauthorized',
  'forbidden',
  'server',
  'invalidResponse',
  'sourceUnavailable',
  'notFound',
  'ownerExcluded',
  'missingToken',
  'invalidOwner',
  'invalidToken',
  'invalidId',
  'invalidLink',
  'linkExcluded',
  'openLinkFailed',
  'configNotSaved',
  'autostartFailed',
  'coveredByOwner',
  'secretNeedsDate',
  'stateNotSaved',
  'updateUnsupported',
  'updateUnavailable',
  'updateUnverified',
  'updateNotSaved',
  'cancelled',
  'entryInvalid',
  'entryCredential',
  'entryFull',
  'exportPath',
  'exportFailed',
  'internal',
]);

const resource = z.enum([
  'repos',
  'dependabotAlerts',
  'secretAlerts',
  'pullRequests',
  'runs',
  'deployments',
]);

const syncError = z.enum([
  'network',
  'slow',
  'rateLimited',
  'unauthorized',
  'forbidden',
  'server',
  'invalidResponse',
  'keyring',
]);

const dataStatus = z.object({
  generatedAt: z.number(),
  updatedAt: time,
  complete: z.boolean(),
  pendingRepos: z.number(),
  gaps: z.array(
    z.object({
      resource,
      reason: z.enum(['notSynced', 'noPermission', 'unavailable']),
      repos: z.number(),
    }),
  ),
  hiddenOwners: z.number(),
  sources: z.array(
    z.object({
      accountId: z.string(),
      resource,
      lastOk: time,
      lastError: z.object({ error: syncError, at: z.number() }).nullable(),
    }),
  ),
});

const repoRef = z.object({ id: z.string(), owner: z.string(), name: z.string() });

const conclusion = z.enum([
  'success',
  'failure',
  'cancelled',
  'skipped',
  'neutral',
  'timedOut',
  'actionRequired',
  'startupFailure',
  'stale',
]);

const runStatus = z.discriminatedUnion('state', [
  z.object({ state: z.literal('queued') }),
  z.object({ state: z.literal('waiting') }),
  z.object({ state: z.literal('inProgress') }),
  z.object({ state: z.literal('completed'), conclusion }),
]);

const run = z.object({
  id: z.string(),
  repoId: z.string(),
  workflow: z.string(),
  title: z.string(),
  branch: z.string(),
  sha: z.string(),
  event: z.string(),
  actor: z.string(),
  status: runStatus,
  startedAt: time,
  endedAt: time,
  url: z.string(),
  elapsedSecs: time,
  estimatedSecs: time,
  longRunning: z.boolean(),
  longRunningAfter: time,
  updatedAt: time,
});

const job = z.object({
  id: z.string(),
  runId: z.string(),
  name: z.string(),
  origin: z.enum(['gitHubHosted', 'selfHosted']),
  runner: z.string().nullable(),
  status: runStatus,
  startedAt: time,
  endedAt: time,
  currentStep: z.number().nullable(),
  steps: z.array(
    z.object({
      number: z.number(),
      name: z.string(),
      status: runStatus,
      startedAt: time,
      endedAt: time,
    }),
  ),
  durationSecs: time,
  needs: z.array(z.string()),
});

const pullRequestRef = z.object({ number: z.number(), url: z.string() });
const codeLine = z.object({ number: z.number(), text: z.string(), flagged: z.boolean() });
const noCode = z.enum(['notACommit', 'binary', 'tooLarge', 'noPermission', 'gone', 'mismatch']);

function availability<T extends z.ZodType>(value: T) {
  return z.discriminatedUnion('state', [
    z.object({ state: z.literal('known'), value }),
    z.object({ state: z.literal('noPermission') }),
    z.object({ state: z.literal('unavailable') }),
    z.object({ state: z.literal('notSynced') }),
  ]);
}

const tokenIssue = z.discriminatedUnion('kind', [
  z.object({ kind: z.literal('pendingApproval') }),
  z.object({ kind: z.literal('expiring'), expiresAt: z.number() }),
  z.object({ kind: z.literal('rejected') }),
]);

const severity = z.enum(['low', 'medium', 'high', 'critical']);

const inboxItem = z.discriminatedUnion('kind', [
  z.object({
    kind: z.literal('leakedSecret'),
    key: z.string(),
    repo: repoRef,
    number: z.number(),
    secretType: z.string(),
    path: z.string().nullable(),
    line: z.number().nullable(),
    url: z.string(),
    createdAt: z.number(),
  }),
  z.object({
    kind: z.literal('dependencyAlert'),
    key: z.string(),
    repo: repoRef,
    number: z.number(),
    severity,
    summary: z.string(),
    package: z.string(),
    url: z.string(),
    createdAt: z.number(),
  }),
  z.object({
    kind: z.literal('brokenDefaultBranch'),
    key: z.string(),
    repo: repoRef,
    runId: z.string(),
    workflow: z.string(),
    branch: z.string(),
    url: z.string(),
    brokenSince: time,
    lastFailedAt: time,
  }),
  z.object({
    kind: z.literal('failedDeployment'),
    key: z.string(),
    repo: repoRef,
    deploymentId: z.string(),
    environment: z.string(),
    url: z.string(),
    createdAt: z.number(),
  }),
  z.object({
    kind: z.literal('greenPullRequest'),
    key: z.string(),
    repo: repoRef,
    number: z.number(),
    title: z.string(),
    url: z.string(),
    createdAt: time,
  }),
  z.object({
    kind: z.literal('token'),
    key: z.string(),
    accountId: z.string(),
    owner: z.string(),
    issue: tokenIssue,
    url: z.string(),
  }),
  z.object({
    kind: z.literal('expiration'),
    key: z.string(),
    id: z.number(),
    name: z.string(),
    renewAt: z.string(),
    date: z.string(),
    daysLeft: z.number(),
  }),
]);

const priority = z.enum([
  'leakedSecret',
  'criticalAlert',
  'brokenDefaultBranch',
  'failedDeployment',
  'highAlert',
  'greenPullRequest',
  'token',
]);

const account = z.object({
  id: z.string(),
  owner: z.string(),
  ownerType: z.enum(['user', 'organization']),
  expiresAt: time,
  access: z.enum(['granted', 'pendingApproval', 'unauthorized', 'keyringLocked']),
  hidden: z.boolean(),
});

export const commandErrorSchema = contract<CommandError>()(z.object({ code: errorCodeSchema }));

export const appInfoSchema = contract<AppInfo>()(
  z.object({ name: z.string(), version: z.string() }),
);

export const appStatusSchema = contract<AppStatus>()(
  z.object({ startupError: errorCodeSchema.nullable(), cacheRecreated: z.boolean() }),
);

export const dataStatusSchema = contract<DataStatus>()(dataStatus);

export const todayReportSchema = contract<TodayReport>()(
  z.object({
    items: z.array(inboxItem),
    priorities: z.array(z.object({ priority, count: z.number() })),
    allGood: z.boolean(),
    icon: z.enum(['red', 'yellow', 'green']),
    data: dataStatus,
    postponed: z.array(z.object({ item: inboxItem, until: time })),
    postponedCount: z.number(),
    postponedReadable: z.boolean(),
  }),
);

export const reposReportSchema = contract<ReposReport>()(
  z.object({
    repos: z.array(
      z.object({
        repo: z.object({
          id: z.string(),
          accountId: z.string(),
          owner: z.string(),
          name: z.string(),
          visibility: z.enum(['public', 'private', 'internal']),
          defaultBranch: z.string(),
          archived: z.boolean(),
          lastActivity: time,
          labels: z.array(z.enum(['work', 'client'])),
          policy: z.object({
            readOnly: z.boolean(),
            aiExcluded: z.boolean(),
            writesNeedOptIn: z.boolean(),
          }),
          url: z.string().nullable(),
        }),
        health: z.object({
          repoId: z.string(),
          dependabot: availability(
            z.object({
              low: z.number(),
              medium: z.number(),
              high: z.number(),
              critical: z.number(),
            }),
          ),
          secrets: availability(z.number()),
          openPullRequests: availability(z.number()),
          defaultBranchCi: availability(z.enum(['passing', 'broken', 'noRuns'])),
          updated: z.object({
            repo: time,
            dependabot: time,
            secrets: time,
            pullRequests: time,
            runs: time,
            deployments: time,
          }),
        }),
      }),
    ),
    data: dataStatus,
  }),
);

export const ciReportSchema = contract<CiReport>()(
  z.object({
    runs: z.array(z.object({ repo: repoRef, run, jobs: z.array(job), jobsUpdatedAt: time })),
    deployments: z.array(
      z.object({
        repo: repoRef,
        environments: availability(
          z.array(
            z.object({
              id: z.string(),
              repoId: z.string(),
              environment: z.string(),
              version: z.string(),
              state: z.enum([
                'pending',
                'queued',
                'inProgress',
                'success',
                'failure',
                'error',
                'inactive',
              ]),
              createdAt: z.number(),
              actor: z.string(),
              url: z.string(),
            }),
          ),
        ),
        updatedAt: time,
      }),
    ),
    data: dataStatus,
  }),
);

export const accountsReportSchema = contract<AccountsReport>()(
  z.object({ accounts: z.array(account) }),
);

export const connectedAccountSchema = contract<ConnectedAccount>()(
  z.object({ account, readable: z.array(resource) }),
);

export const removedAccountSchema = contract<RemovedAccount>()(z.object({ owner: z.string() }));

export const stepLogSchema = contract<StepLog>()(
  z.discriminatedUnion('state', [
    z.object({
      state: z.literal('available'),
      text: z.string(),
      truncated: z.boolean(),
      wholeJob: z.boolean(),
    }),
    z.object({ state: z.literal('notYet') }),
    z.object({ state: z.literal('noPermission') }),
    z.object({ state: z.literal('unavailable') }),
  ]),
);

export const runUpdateSchema = contract<RunUpdate>()(
  z.discriminatedUnion('kind', [
    z.object({
      kind: z.literal('detail'),
      detail: z.object({
        repo: repoRef,
        run,
        jobs: z.array(job),
        jobsUpdatedAt: time,
        error: syncError.nullable(),
        finished: z.boolean(),
        info: z
          .object({
            title: z.string(),
            number: z.number(),
            attempt: z.number(),
            workflowPath: z.string().nullable(),
            commitMessage: z.string().nullable(),
            author: z.string().nullable(),
            commitUrl: z.string(),
            pullRequest: pullRequestRef.nullable(),
          })
          .nullable(),
        annotations: z.array(
          z.object({
            jobId: z.string(),
            level: z.enum(['failure', 'warning', 'notice']),
            path: z.string().nullable(),
            line: z.number().nullable(),
            message: z.string(),
          }),
        ),
        annotationsAvailable: z.boolean(),
        diagnosis: z
          .discriminatedUnion('kind', [
            z.object({
              kind: z.literal('invalidWorkflow'),
              path: z.string(),
              line: z.number().nullable(),
              message: z.string(),
            }),
            z.object({ kind: z.literal('neverStarted'), path: z.string() }),
          ])
          .nullable(),
        graphAvailable: z.boolean(),
      }),
    }),
    z.object({ kind: z.literal('failed'), error: errorCodeSchema, finished: z.boolean() }),
  ]),
);

const configProblem = z.object({
  file: z.enum(['preferences', 'labels']),
  kind: z.enum(['unreadable', 'disappeared', 'syntax', 'unknownKey', 'invalidValue']),
  line: z.number().nullable(),
  key: z.string().nullable(),
});

const noticeClass = z.enum([
  'leakedSecret',
  'criticalAlert',
  'brokenCi',
  'failedDeployment',
  'token',
]);

const scope = z.object({ owner: z.string(), repo: z.string().nullable() });

const moduleId = z.enum([
  'today',
  'repos',
  'ci',
  'pulls',
  'calendar',
  'trends',
  'git',
  'assistant',
  'pc',
  'guide',
  'settings',
]);

export const settingsSchema = contract<Settings>()(
  z.object({
    preferences: z.object({
      theme: z.enum(['hades', 'light', 'dark', 'system']),
      language: z.enum(['es', 'en']),
      density: z.enum(['comfortable', 'compact']),
      fontSize: z.number(),
      fontUi: z.string().nullable(),
      fontMono: z.string().nullable(),
      hiddenOwners: z.array(z.string()),
      customTheme: z.string().nullable(),
      myPc: z.boolean(),
      checkUpdates: z.boolean(),
      notices: z.object({
        enabled: z.boolean(),
        muted: z.array(noticeClass),
        repoNames: z.boolean(),
        quiet: z.object({ from: z.number(), to: z.number() }).nullable(),
      }),
      interface: z.object({
        selectedOwner: z.string(),
        pageSize: z.number(),
        showHelp: z.boolean(),
        reviewDependencies: z.boolean(),
        startScreen: moduleId,
        moduleOrder: z.array(moduleId),
        hiddenModules: z.array(moduleId),
        views: z.array(
          z.object({
            name: z.string(),
            screen: z.enum(['today', 'repos']),
            filters: z.record(z.string(), z.string()),
          }),
        ),
      }),
    }),
    systemScheme: z.enum(['light', 'dark']).nullable(),
    warnings: z.array(configProblem),
    labelsProblem: configProblem.nullable(),
    autostart: z.object({
      available: z.boolean(),
      mode: z.enum(['off', 'window', 'hidden']),
      otherExecutable: z.boolean(),
    }),
    trayAvailable: z.boolean(),
    configDir: z.string().nullable(),
    labelRules: z
      .object({
        excluded: z.array(scope),
        labels: z.array(z.object({ scope, label: z.enum(['work', 'client']) })),
      })
      .nullable(),
  }),
);

export const fontsSchema = contract<Fonts>()(
  z.object({ all: z.array(z.string()), monospace: z.array(z.string()) }),
);

const alertState = z.enum(['open', 'dismissed', 'fixed']);
const optionalText = z.string().nullable();

export const dependencyAlertSchema = contract<DependencyAlertDetail>()(
  z.object({
    repo: repoRef,
    number: z.number(),
    state: alertState,
    severity,
    package: z.string(),
    ecosystem: z.string(),
    manifestPath: z.string(),
    scope: z.enum(['runtime', 'development']).nullable(),
    relationship: z.enum(['direct', 'transitive']).nullable(),
    vulnerableRange: optionalText,
    patchedVersion: optionalText,
    cveId: optionalText,
    ghsaId: optionalText,
    cvssScore: z.number().nullable(),
    cvssVector: optionalText,
    summary: z.string(),
    description: z.string(),
    descriptionTruncated: z.boolean(),
    publishedAt: time,
    updatedAt: time,
    createdAt: z.number(),
    fixedAt: time,
    dismissedAt: time,
    dismissedReason: z
      .enum(['fixStarted', 'inaccurate', 'noBandwidth', 'notUsed', 'tolerableRisk', 'other'])
      .nullable(),
    url: z.string(),
  }),
);

export const secretAlertSchema = contract<SecretAlertDetail>()(
  z.object({
    repo: repoRef,
    number: z.number(),
    secretType: z.string(),
    state: alertState,
    resolution: z
      .enum([
        'falsePositive',
        'wontFix',
        'revoked',
        'usedInTests',
        'patternEdited',
        'patternDeleted',
        'hiddenByConfig',
        'other',
      ])
      .nullable(),
    validity: z.enum(['active', 'inactive', 'unknown']).nullable(),
    publiclyLeaked: z.boolean().nullable(),
    provider: optionalText,
    pushProtectionBypassed: z.boolean().nullable(),
    pushProtectionBypassedAt: time,
    multiRepo: z.boolean().nullable(),
    createdAt: z.number(),
    updatedAt: time,
    resolvedAt: time,
    locations: z.array(
      z.object({
        kind: z.enum([
          'commit',
          'wikiCommit',
          'issue',
          'discussion',
          'pullRequest',
          'actionsLog',
          'other',
        ]),
        path: optionalText,
        startLine: z.number().nullable(),
        endLine: z.number().nullable(),
        commit: optionalText,
        url: optionalText,
      }),
    ),
    moreLocations: z.boolean(),
    url: z.string(),
  }),
);

const ci = z.enum(['passing', 'failing', 'running', 'inconclusive', 'noRuns']);

const diffLine = z.object({
  kind: z.enum(['added', 'removed', 'context']),
  old: z.number().nullable(),
  new: z.number().nullable(),
  text: z.string(),
});

const diff = z.discriminatedUnion('kind', [
  z.object({
    kind: z.literal('lines'),
    hunks: z.array(z.object({ header: z.string(), lines: z.array(diffLine) })),
    truncated: z.boolean(),
  }),
  z.object({
    kind: z.literal('withheld'),
    reason: z.enum(['secretsFile', 'binary', 'tooLarge', 'notSent']),
  }),
]);

export const changedFile = z.object({
  path: z.string(),
  previousPath: z.string().nullable(),
  status: z.enum(['added', 'removed', 'modified', 'renamed', 'copied', 'changed', 'unchanged']),
  additions: z.number(),
  deletions: z.number(),
  diff,
});

export const pullRequestSchema = contract<PullRequestDetail>()(
  z.object({
    repo: repoRef,
    number: z.number(),
    title: z.string(),
    author: z.string(),
    state: z.enum(['open', 'closed', 'merged']),
    draft: z.boolean(),
    baseBranch: z.string(),
    headBranch: z.string(),
    description: z.string(),
    descriptionTruncated: z.boolean(),
    additions: z.number(),
    deletions: z.number(),
    changedFiles: z.number(),
    files: z.array(changedFile),
    moreFiles: z.boolean(),
    ci: z.enum(['passing', 'failing', 'running', 'inconclusive', 'noRuns']),
    mergeable: z.enum(['yes', 'no', 'unknown']),
    mergeState: z.enum([
      'clean',
      'dirty',
      'blocked',
      'behind',
      'unstable',
      'draft',
      'hasHooks',
      'unknown',
    ]),
    createdAt: time,
    updatedAt: time,
    url: z.string(),
  }),
);

export const updateStatusSchema = contract<UpdateStatus>()(
  z.object({
    currentVersion: z.string(),
    automatic: z.boolean(),
    checkedAt: time,
    result: z.discriminatedUnion('state', [
      z.object({ state: z.literal('notChecked') }),
      z.object({ state: z.literal('noReleases') }),
      z.object({ state: z.literal('upToDate') }),
      z.object({
        state: z.literal('available'),
        version: z.string(),
        publishedAt: time,
        notes: z.string(),
        notesTruncated: z.boolean(),
        url: z.string(),
      }),
    ]),
  }),
);

export const secretCodeSchema = contract<SecretCode>()(
  z.discriminatedUnion('state', [
    z.object({
      state: z.literal('shown'),
      path: z.string(),
      commit: z.string(),
      title: optionalText,
      author: optionalText,
      committedAt: time,
      lines: z.array(codeLine),
      moreLines: z.boolean(),
    }),
    z.object({
      state: z.literal('withheld'),
      reason: noCode,
    }),
  ]),
);

export const workflowFileSchema = contract<WorkflowFile>()(
  z.object({
    path: z.string(),
    commit: z.string(),
    url: z.string(),
    paths: z.array(z.string()),
    lines: z.array(codeLine),
    withheld: noCode.nullable(),
    diagnosisLine: z.number().nullable(),
  }),
);

const historyRun = z.object({
  runId: z.string(),
  status: runStatus,
  title: z.string(),
  sha: z.string(),
  startedAt: time,
  durationSecs: time,
  url: z.string(),
});

export const runHistorySchema = contract<RunHistory>()(
  z.object({
    runs: z.array(historyRun),
    lastGood: historyRun.nullable(),
    firstBad: historyRun.nullable(),
    compareUrl: z.string().nullable(),
  }),
);

export const branchGraphSchema = contract<BranchGraph>()(
  z.object({
    repo: repoRef,
    branches: z.array(
      z.object({
        name: z.string(),
        sha: z.string(),
        isDefault: z.boolean(),
        protected: z.boolean().nullable(),
        pullRequest: pullRequestRef.nullable(),
        ahead: z.number().nullable(),
        behind: z.number().nullable(),
      }),
    ),
    commits: z.array(
      z.object({
        sha: z.string(),
        parents: z.array(z.string()),
        message: z.string(),
        author: z.string().nullable(),
        date: time,
        branches: z.array(z.string()),
        tags: z.array(z.string()),
        pullRequest: pullRequestRef.nullable(),
        ci: z
          .object({
            status: z.enum(['passing', 'failing', 'running', 'inconclusive', 'noRuns']),
            runId: z.string(),
          })
          .nullable(),
        url: z.string(),
      }),
    ),
    truncated: z.boolean(),
    moreBranches: z.boolean(),
  }),
);

export const syncActivitySchema = contract<SyncActivity>()(
  z.object({ syncing: z.boolean(), refreshing: z.boolean() }),
);

export const syncRequestSchema = contract<SyncRequest>()(
  z.object({ accepted: z.boolean(), retryAfterSecs: z.number() }),
);

export const updateInstallSchema = contract<UpdateInstall>()(
  z.object({
    supported: z.boolean(),
    downloading: z.boolean(),
    ready: z.object({ version: z.string(), path: z.string(), sha256: z.string() }).nullable(),
  }),
);

export const downloadProgressSchema = contract<DownloadProgress>()(
  z.object({ received: z.number(), total: z.number() }),
);

export const commitDetailSchema = contract<CommitDetail>()(
  z.object({
    repo: repoRef,
    sha: z.string(),
    title: z.string(),
    body: z.string(),
    bodyTruncated: z.boolean(),
    author: z.string().nullable(),
    committedAt: time,
    additions: z.number(),
    deletions: z.number(),
    files: z.array(changedFile),
    moreFiles: z.boolean(),
    verified: z.boolean().nullable(),
    parents: z.array(z.string()),
    url: z.string(),
  }),
);

export const pullsReportSchema = contract<PullsReport>()(
  z.object({
    items: z.array(
      z.object({
        repo: repoRef,
        number: z.number(),
        title: z.string(),
        author: z.string(),
        bot: z.boolean(),
        draft: z.boolean(),
        branch: z.string(),
        ci,
        url: z.string(),
        createdAt: time,
      }),
    ),
    data: dataStatus,
  }),
);

export const repoOverviewSchema = contract<RepoOverview>()(
  z.object({
    repo: repoRef,
    description: z.string().nullable(),
    topics: z.array(z.string()),
    license: z.string().nullable(),
    languages: z.array(z.object({ name: z.string(), percent: z.number() })),
    stars: z.number(),
    forks: z.number(),
    watchers: z.number(),
    sizeKb: z.number(),
    createdAt: time,
    pushedAt: time,
    latestRelease: z
      .object({ tag: z.string(), name: z.string(), publishedAt: time, url: z.string() })
      .nullable(),
    recentCommits: z.array(
      z.object({
        sha: z.string(),
        title: z.string(),
        author: z.string().nullable(),
        date: time,
        url: z.string(),
      }),
    ),
    contributors: z.array(z.object({ login: z.string(), commits: z.number() })),
    partial: z.boolean(),
  }),
);
