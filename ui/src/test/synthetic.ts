/**
 * Una cuenta ficticia del tamaño de una real: muchos repositorios, alertas altas amontonadas en unos pocos y la mayoría
 * sin Dependabot. Para probar la legibilidad y el rendimiento.
 */
import type { CiRun } from '../bindings/CiRun';
import type { InboxItem } from '../bindings/InboxItem';
import type { Job } from '../bindings/Job';
import type { Priority } from '../bindings/Priority';
import type { RepoReport } from '../bindings/RepoReport';
import type { RunStatus } from '../bindings/RunStatus';
import type { FakeData } from '../transport/fake';
import { fakeData } from './fixtures';

export interface Shape {
  repos: number;
  secrets: number;
  critical: number;
  high: number;
  broken: number;
  deployments: number;
  green: number;
  /** Segundos Unix en los que «ahora» ocurre. */
  now: number;
}

export const REAL_SIZE: Omit<Shape, 'now'> = {
  repos: 113,
  secrets: 5,
  critical: 12,
  high: 87,
  broken: 5,
  deployments: 1,
  green: 25,
};

/** 200 repositorios y 2.000 elementos en la bandeja. */
export const LARGE: Omit<Shape, 'now'> = {
  repos: 200,
  secrets: 40,
  critical: 160,
  high: 1640,
  broken: 20,
  deployments: 10,
  green: 129,
};

const WORDS = [
  'atlas',
  'bruma',
  'cobre',
  'duna',
  'enebro',
  'faro',
  'granito',
  'hiedra',
  'islote',
  'jara',
];
const PARTS = ['api', 'web', 'jobs', 'infra', 'docs', 'mobile', 'sdk', 'portal'];
const ORDER: Priority[] = [
  'leakedSecret',
  'criticalAlert',
  'brokenDefaultBranch',
  'failedDeployment',
  'highAlert',
  'greenPullRequest',
  'token',
];
const DAY = 86_400;

/** `Omit` caso a caso de una unión. */
type Keyless<T> = T extends unknown ? Omit<T, 'key'> : never;

const url = (path: string) => `https://github.com/${path}`;

export function synthetic(shape: Shape): FakeData {
  const data = fakeData();
  const { now } = shape;
  const known = <T>(value: T) => ({ state: 'known' as const, value });

  const refs = Array.from({ length: shape.repos }, (_, index) => {
    const owner = index % 3 === 0 ? 'example-org' : 'example-user';
    const name = `${WORDS[index % WORDS.length]}-${PARTS[index % PARTS.length]}-${index}`;
    return { id: String(1000 + index), owner, name };
  }).sort((a, b) => `${a.owner}/${a.name}`.localeCompare(`${b.owner}/${b.name}`));
  const at = (index: number) => refs[index % refs.length]!;
  // 41 de cada 113 tienen Dependabot.
  const watched = Math.max(1, Math.round((shape.repos * 41) / 113));

  const items: (Keyless<InboxItem> & { priority: Priority })[] = [];
  for (let i = 0; i < shape.secrets; i += 1) {
    const repo = at(i < 3 ? 1 : 7);
    items.push({
      priority: 'leakedSecret',
      kind: 'leakedSecret',
      repo,
      number: i + 1,
      secretType: 'Example API key',
      path: 'config/example.env',
      line: i + 1,
      url: url(`${repo.owner}/${repo.name}/security/secret-scanning/${i + 1}`),
      createdAt: now - (i + 2) * DAY,
    });
  }
  const alert = (priority: Priority, index: number, repoIndex: number) => {
    const repo = at(repoIndex % watched);
    items.push({
      priority,
      kind: 'dependencyAlert',
      repo,
      number: index + 1,
      severity: priority === 'criticalAlert' ? 'critical' : 'high',
      summary: `example-package: ${priority === 'criticalAlert' ? 'remote code execution' : 'denial of service'} through crafted input (${index + 1})`,
      package: 'example-package',
      url: url(`${repo.owner}/${repo.name}/security/dependabot/${index + 1}`),
      createdAt: now - ((index % 200) + 1) * DAY,
    });
  };
  for (let i = 0; i < shape.critical; i += 1) {
    alert('criticalAlert', i, [2, 2, 2, 2, 5, 5, 9][i % 7]!);
  }
  // Las altas se amontonan en cuatro repositorios.
  for (let i = 0; i < shape.high; i += 1) {
    alert('highAlert', 1000 + i, [2, 2, 2, 2, 2, 5, 5, 5, 9, 11][i % 10]!);
  }
  for (let i = 0; i < shape.broken; i += 1) {
    const repo = at(i * 3 + 4);
    items.push({
      priority: 'brokenDefaultBranch',
      kind: 'brokenDefaultBranch',
      repo,
      runId: String(5000 + i),
      workflow: 'ci',
      branch: 'main',
      url: url(`${repo.owner}/${repo.name}/actions/runs/${5000 + i}`),
      brokenSince: now - 3600 * (i + 1),
      lastFailedAt: now - 600,
    });
  }
  for (let i = 0; i < shape.deployments; i += 1) {
    const repo = at(i * 5 + 6);
    items.push({
      priority: 'failedDeployment',
      kind: 'failedDeployment',
      repo,
      deploymentId: String(7000 + i),
      environment: 'production',
      url: url(`${repo.owner}/${repo.name}/deployments`),
      createdAt: now - 3600 * (i + 1),
    });
  }
  for (let i = 0; i < shape.green; i += 1) {
    const repo = at((i % 9) * 4 + 3);
    items.push({
      priority: 'greenPullRequest',
      kind: 'greenPullRequest',
      repo,
      number: 100 + i,
      title: `Bump example-package from 1.${i}.0 to 1.${i + 1}.0`,
      url: url(`${repo.owner}/${repo.name}/pull/${100 + i}`),
      createdAt: now - 3600 * (i + 2),
    });
  }
  items.push({
    priority: 'token',
    kind: 'token',
    accountId: '1',
    owner: 'example-user',
    issue: { kind: 'expiring', expiresAt: now + 5 * DAY },
    url: url('settings/personal-access-tokens'),
  });
  items.sort(
    (a, b) =>
      ORDER.indexOf(a.priority) - ORDER.indexOf(b.priority) ||
      ('repo' in a && 'repo' in b
        ? `${a.repo.owner}/${a.repo.name}`.localeCompare(`${b.repo.owner}/${b.repo.name}`)
        : 0),
  );

  const status = {
    generatedAt: now,
    updatedAt: now - 120,
    complete: true,
    pendingRepos: 0,
    hiddenOwners: 0,
    gaps: [],
    sources: data.today.data.sources.map((source) => ({ ...source, lastOk: now - 120 })),
  };
  data.today = {
    priorities: ORDER.map((priority) => ({
      priority,
      count: items.filter((item) => item.priority === priority).length,
    })),
    // La prioridad solo sirve para ordenar: el contrato no la lleva en cada elemento.
    items: items.map((item, index) => ({
      ...item,
      key: `${item.kind === 'leakedSecret' ? 'secret' : item.kind}:${index}`,
      priority: undefined,
    })),
    allGood: false,
    icon: 'red',
    data: status,
    postponed: [],
    postponedCount: 0,
    postponedReadable: true,
  };

  const count = (repoId: string, priority: Priority) =>
    items.filter((item) => item.priority === priority && 'repo' in item && item.repo.id === repoId)
      .length;
  const broken = new Set(
    items.flatMap((item) => (item.kind === 'brokenDefaultBranch' ? [item.repo.id] : [])),
  );
  const template = data.repos.repos[0]!;
  data.repos = {
    data: status,
    repos: refs.map((ref, index): RepoReport => {
      const on = index < watched;
      return {
        repo: {
          ...template.repo,
          ...ref,
          accountId: ref.owner === 'example-org' ? '2' : '1',
          visibility: index % 4 === 0 ? 'public' : 'private',
          labels: ref.owner === 'example-org' ? ['work'] : [],
          archived: index % 37 === 36,
          lastActivity: now - index * 3600,
          url: url(`${ref.owner}/${ref.name}`),
        },
        health: {
          repoId: ref.id,
          dependabot: on
            ? known({
                critical: count(ref.id, 'criticalAlert'),
                high: count(ref.id, 'highAlert'),
                medium: index % 5,
                low: index % 3,
              })
            : { state: 'unavailable' },
          secrets:
            index % 29 === 28 ? { state: 'noPermission' } : known(count(ref.id, 'leakedSecret')),
          openPullRequests: known(count(ref.id, 'greenPullRequest') + (index % 6 === 0 ? 1 : 0)),
          defaultBranchCi:
            index % 31 === 30
              ? { state: 'notSynced' }
              : known(broken.has(ref.id) ? 'broken' : index % 4 === 3 ? 'noRuns' : 'passing'),
          updated: {
            repo: now - 120,
            dependabot: now - 200,
            secrets: now - 200,
            pullRequests: now - 200,
            runs: now - 60,
            deployments: now - 300,
          },
        },
      };
    }),
  };

  const step = (
    number: number,
    name: string,
    state: RunStatus,
    from: number,
    to: number | null,
  ) => ({
    number,
    name,
    status: state,
    startedAt: from,
    endedAt: to,
  });
  const done: RunStatus = { state: 'completed', conclusion: 'success' };
  const busy: RunStatus = { state: 'inProgress' };
  const job = (runId: string, origin: Job['origin'], runner: string | null): Job => ({
    id: `${runId}0`,
    runId,
    name: 'build and test',
    origin,
    runner,
    status: busy,
    startedAt: now - 200,
    endedAt: null,
    currentStep: 3,
    durationSecs: null,
    needs: [],
    steps: [
      step(1, 'Set up job', done, now - 200, now - 190),
      step(2, 'Install dependencies', done, now - 190, now - 90),
      step(3, 'Run tests', busy, now - 90, null),
      step(4, 'Upload report', { state: 'queued' }, now, null),
    ],
  });
  const run = (
    index: number,
    workflow: string,
    state: RunStatus,
    elapsed: number,
    estimate: number | null,
  ): CiRun => {
    const repo = at(index * 3 + 4);
    const id = String(5000 + index);
    return {
      repo,
      run: {
        id,
        repoId: repo.id,
        workflow,
        title: 'Improve the search results',
        branch: index % 2 === 0 ? 'main' : 'feature/example',
        sha: `a1b2c3d${index}f00`,
        event: index % 2 === 0 ? 'push' : 'pull_request',
        actor: 'example-dev',
        status: state,
        startedAt: now - elapsed,
        endedAt: state.state === 'completed' ? now : null,
        url: url(`${repo.owner}/${repo.name}/actions/runs/${id}`),
        elapsedSecs: elapsed,
        estimatedSecs: estimate,
        longRunning: state.state === 'inProgress' && elapsed > 1200,
        longRunningAfter: state.state === 'inProgress' ? now - elapsed + 1201 : null,
        updatedAt: now,
      },
      jobs: [],
      jobsUpdatedAt: null,
    };
  };
  const first = run(100, 'ci', busy, 200, 300);
  first.jobs = [job(first.run.id, 'selfHosted', 'example-runner')];
  const second = run(101, 'release', busy, 1500, 900);
  second.jobs = [job(second.run.id, 'gitHubHosted', 'GitHub Actions 7')];
  const runs = [first, second, run(102, 'codeql', { state: 'queued' }, 40, null)];
  for (let i = 0; i < Math.min(shape.repos, 120); i += 1) {
    runs.push(
      run(
        i,
        i % 2 === 0 ? 'ci' : 'codeql',
        // Las fallidas no son las más recientes: el orden no puede salir solo de la fecha.
        { state: 'completed', conclusion: i >= 8 && i < 8 + shape.broken ? 'failure' : 'success' },
        90 + i,
        120,
      ),
    );
  }
  data.ci = {
    runs,
    data: status,
    deployments: refs.map((repo, index) => ({
      repo,
      updatedAt: now - 300,
      environments:
        index % 12 === 6
          ? known([
              {
                id: String(7000 + index),
                repoId: repo.id,
                environment: 'production',
                version: `v1.${index}.0`,
                state: index === 6 ? 'failure' : 'success',
                createdAt: now - 3600 * (index + 1),
                actor: 'example-dev',
                url: url(`${repo.owner}/${repo.name}/deployments`),
              },
            ])
          : index % 29 === 28
            ? { state: 'noPermission' }
            : known([]),
    })),
  };
  data.runUpdates = [
    {
      kind: 'detail',
      detail: {
        repo: first.repo,
        run: first.run,
        jobs: first.jobs,
        jobsUpdatedAt: now,
        error: null,
        finished: false,
        info: null,
        annotations: [],
        annotationsAvailable: true,
        diagnosis: null,
        graphAvailable: false,
      },
    },
  ];
  data.accounts = {
    accounts: [
      {
        id: '1',
        owner: 'example-user',
        ownerType: 'user',
        expiresAt: now + 5 * DAY,
        access: 'granted',
        hidden: false,
      },
      {
        id: '2',
        owner: 'example-org',
        ownerType: 'organization',
        expiresAt: now + 80 * DAY,
        access: 'granted',
        hidden: false,
      },
    ],
  };
  data.dataStatus = status;
  return data;
}
