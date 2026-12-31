/**
 * Validación en el borde. Cada esquema tiene que coincidir en los dos sentidos con su tipo generado desde Rust: si el
 * DTO cambia, `tsc` falla aquí.
 */
import { z } from 'zod/mini';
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
  return <S extends z.ZodMiniType<T>>(schema: S & Exact<T, z.output<S>>): z.ZodMiniType<T> =>
    schema;
}

const time = z.nullable(z.number());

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
  'remoteInvalid',
  'remoteCredential',
  'remoteForbidden',
  'remoteNotReady',
  'remoteBusy',
  'remoteLabelLocked',
  'remoteHeadMoved',
  'remoteNotRecorded',
  'remoteUncertain',
  'remoteOwnPull',
  'remoteAlreadyExists',
  'remoteNothingToMerge',
  'remoteRunState',
  'remoteRejected',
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
      lastError: z.nullable(z.object({ error: syncError, at: z.number() })),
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
  runner: z.nullable(z.string()),
  status: runStatus,
  startedAt: time,
  endedAt: time,
  currentStep: z.nullable(z.number()),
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

function availability<T extends z.ZodMiniType>(value: T) {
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
    path: z.nullable(z.string()),
    line: z.nullable(z.number()),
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
  z.object({ startupError: z.nullable(errorCodeSchema), cacheRecreated: z.boolean() }),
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
          url: z.nullable(z.string()),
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
        error: z.nullable(syncError),
        finished: z.boolean(),
        info: z.nullable(
          z.object({
            title: z.string(),
            number: z.number(),
            attempt: z.number(),
            workflowPath: z.nullable(z.string()),
            commitMessage: z.nullable(z.string()),
            author: z.nullable(z.string()),
            commitUrl: z.string(),
            pullRequest: z.nullable(pullRequestRef),
          }),
        ),
        annotations: z.array(
          z.object({
            jobId: z.string(),
            level: z.enum(['failure', 'warning', 'notice']),
            path: z.nullable(z.string()),
            line: z.nullable(z.number()),
            message: z.string(),
          }),
        ),
        annotationsAvailable: z.boolean(),
        diagnosis: z.nullable(
          z.discriminatedUnion('kind', [
            z.object({
              kind: z.literal('invalidWorkflow'),
              path: z.string(),
              line: z.nullable(z.number()),
              message: z.string(),
            }),
            z.object({ kind: z.literal('neverStarted'), path: z.string() }),
          ]),
        ),
        graphAvailable: z.boolean(),
      }),
    }),
    z.object({ kind: z.literal('failed'), error: errorCodeSchema, finished: z.boolean() }),
  ]),
);

const configProblem = z.object({
  file: z.enum(['preferences', 'labels']),
  kind: z.enum(['unreadable', 'disappeared', 'syntax', 'unknownKey', 'invalidValue']),
  line: z.nullable(z.number()),
  key: z.nullable(z.string()),
});

const noticeClass = z.enum([
  'leakedSecret',
  'criticalAlert',
  'brokenCi',
  'failedDeployment',
  'token',
]);

const scope = z.object({ owner: z.string(), repo: z.nullable(z.string()) });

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
      fontUi: z.nullable(z.string()),
      fontMono: z.nullable(z.string()),
      hiddenOwners: z.array(z.string()),
      customTheme: z.nullable(z.string()),
      myPc: z.boolean(),
      checkUpdates: z.boolean(),
      notices: z.object({
        enabled: z.boolean(),
        muted: z.array(noticeClass),
        repoNames: z.boolean(),
        quiet: z.nullable(z.object({ from: z.number(), to: z.number() })),
      }),
      interface: z.object({
        selectedOwner: z.string(),
        pageSize: z.number(),
        showHelp: z.boolean(),
        reviewDependencies: z.boolean(),
        actOnLabeled: z.boolean(),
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
    systemScheme: z.nullable(z.enum(['light', 'dark'])),
    warnings: z.array(configProblem),
    labelsProblem: z.nullable(configProblem),
    autostart: z.object({
      available: z.boolean(),
      mode: z.enum(['off', 'window', 'hidden']),
      otherExecutable: z.boolean(),
    }),
    trayAvailable: z.boolean(),
    configDir: z.nullable(z.string()),
    labelRules: z.nullable(
      z.object({
        excluded: z.array(scope),
        labels: z.array(z.object({ scope, label: z.enum(['work', 'client']) })),
      }),
    ),
  }),
);

export const fontsSchema = contract<Fonts>()(
  z.object({ all: z.array(z.string()), monospace: z.array(z.string()) }),
);

const alertState = z.enum(['open', 'dismissed', 'fixed']);
const optionalText = z.nullable(z.string());

export const dependencyAlertSchema = contract<DependencyAlertDetail>()(
  z.object({
    repo: repoRef,
    number: z.number(),
    state: alertState,
    severity,
    package: z.string(),
    ecosystem: z.string(),
    manifestPath: z.string(),
    scope: z.nullable(z.enum(['runtime', 'development'])),
    relationship: z.nullable(z.enum(['direct', 'transitive'])),
    vulnerableRange: optionalText,
    patchedVersion: optionalText,
    cveId: optionalText,
    ghsaId: optionalText,
    cvssScore: z.nullable(z.number()),
    cvssVector: optionalText,
    summary: z.string(),
    description: z.string(),
    descriptionTruncated: z.boolean(),
    publishedAt: time,
    updatedAt: time,
    createdAt: z.number(),
    fixedAt: time,
    dismissedAt: time,
    dismissedReason: z.nullable(
      z.enum(['fixStarted', 'inaccurate', 'noBandwidth', 'notUsed', 'tolerableRisk', 'other']),
    ),
    url: z.string(),
  }),
);

export const secretAlertSchema = contract<SecretAlertDetail>()(
  z.object({
    repo: repoRef,
    number: z.number(),
    secretType: z.string(),
    state: alertState,
    resolution: z.nullable(
      z.enum([
        'falsePositive',
        'wontFix',
        'revoked',
        'usedInTests',
        'patternEdited',
        'patternDeleted',
        'hiddenByConfig',
        'other',
      ]),
    ),
    validity: z.nullable(z.enum(['active', 'inactive', 'unknown'])),
    publiclyLeaked: z.nullable(z.boolean()),
    provider: optionalText,
    pushProtectionBypassed: z.nullable(z.boolean()),
    pushProtectionBypassedAt: time,
    multiRepo: z.nullable(z.boolean()),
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
        startLine: z.nullable(z.number()),
        endLine: z.nullable(z.number()),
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
  old: z.nullable(z.number()),
  new: z.nullable(z.number()),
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
    reason: z.enum(['secretsFile', 'binary', 'tooLarge', 'notSent', 'onlySpaces']),
  }),
]);

export const changedFile = z.object({
  path: z.string(),
  previousPath: z.nullable(z.string()),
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
    headSha: z.string(),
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
    withheld: z.nullable(noCode),
    diagnosisLine: z.nullable(z.number()),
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
    lastGood: z.nullable(historyRun),
    firstBad: z.nullable(historyRun),
    compareUrl: z.nullable(z.string()),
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
        protected: z.nullable(z.boolean()),
        pullRequest: z.nullable(pullRequestRef),
        ahead: z.nullable(z.number()),
        behind: z.nullable(z.number()),
      }),
    ),
    commits: z.array(
      z.object({
        sha: z.string(),
        parents: z.array(z.string()),
        message: z.string(),
        author: z.nullable(z.string()),
        date: time,
        branches: z.array(z.string()),
        tags: z.array(z.string()),
        pullRequest: z.nullable(pullRequestRef),
        ci: z.nullable(
          z.object({
            status: z.enum(['passing', 'failing', 'running', 'inconclusive', 'noRuns']),
            runId: z.string(),
          }),
        ),
        url: z.string(),
      }),
    ),
    truncated: z.boolean(),
    moreBranches: z.boolean(),
  }),
);

export const syncActivitySchema = contract<SyncActivity>()(
  z.object({
    syncing: z.boolean(),
    refreshing: z.boolean(),
    done: z.number(),
    total: z.number(),
  }),
);

export const syncRequestSchema = contract<SyncRequest>()(
  z.object({ accepted: z.boolean(), retryAfterSecs: z.number() }),
);

export const updateInstallSchema = contract<UpdateInstall>()(
  z.object({
    supported: z.boolean(),
    downloading: z.boolean(),
    ready: z.nullable(z.object({ version: z.string(), path: z.string(), sha256: z.string() })),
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
    author: z.nullable(z.string()),
    committedAt: time,
    additions: z.number(),
    deletions: z.number(),
    files: z.array(changedFile),
    moreFiles: z.boolean(),
    verified: z.nullable(z.boolean()),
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
    description: z.nullable(z.string()),
    topics: z.array(z.string()),
    license: z.nullable(z.string()),
    languages: z.array(z.object({ name: z.string(), percent: z.number() })),
    stars: z.number(),
    forks: z.number(),
    watchers: z.number(),
    sizeKb: z.number(),
    createdAt: time,
    pushedAt: time,
    latestRelease: z.nullable(
      z.object({ tag: z.string(), name: z.string(), publishedAt: time, url: z.string() }),
    ),
    recentCommits: z.array(
      z.object({
        sha: z.string(),
        title: z.string(),
        author: z.nullable(z.string()),
        date: time,
        url: z.string(),
      }),
    ),
    contributors: z.array(z.object({ login: z.string(), commits: z.number() })),
    partial: z.boolean(),
  }),
);
