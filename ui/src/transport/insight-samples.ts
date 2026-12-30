/** Datos ficticios del flujo, el historial y el grafo de ramas para el transporte falso. */
import type { BranchGraph } from '../bindings/BranchGraph';
import type { GraphCommit } from '../bindings/GraphCommit';
import type { HistoryRun } from '../bindings/HistoryRun';
import type { RepoRef } from '../bindings/RepoRef';
import type { RunHistory } from '../bindings/RunHistory';
import type { WorkflowFile } from '../bindings/WorkflowFile';

const DAY = 86_400;
const START = 1_790_000_000;
const BASE = 'https://github.com/example-user/alpha';

const sha = (digit: string) => digit.repeat(40);

const PATHS = ['.github/workflows/ci.yml', '.github/workflows/package.yml'];

export function sampleWorkflowFile(path = PATHS[0]!): WorkflowFile {
  const text = [
    'on: [push, pull_request]',
    'jobs:',
    '  test:',
    '    runs-on: ubuntu-latest',
    '    steps:',
    '      - run: cargo test',
    '  package:',
    '    needs: test',
    '    uses: ./.github/workflows/package.yml',
  ];
  return {
    path,
    commit: sha('e'),
    url: `${BASE}/blob/${sha('e')}/${path}`,
    paths: PATHS,
    lines: text.map((line, index) => ({ number: index + 1, text: line, flagged: false })),
    withheld: null,
    diagnosisLine: null,
  };
}

function pastRun(id: number, broken: boolean, commit: string): HistoryRun {
  return {
    runId: String(id),
    status: { state: 'completed', conclusion: broken ? 'failure' : 'success' },
    title: broken ? 'Change the parser' : 'Update the docs',
    sha: sha(commit),
    startedAt: START + id * 3600,
    durationSecs: 180 + id,
    url: `${BASE}/actions/runs/${id}`,
  };
}

export function sampleRunHistory(): RunHistory {
  const lastGood = pastRun(1, false, 'b');
  const firstBad = pastRun(2, true, 'd');
  return {
    runs: [pastRun(3, true, 'e'), firstBad, lastGood],
    lastGood,
    firstBad,
    compareUrl: `${BASE}/compare/${lastGood.sha}...${firstBad.sha}`,
  };
}

function commit(
  digit: string,
  parents: string[],
  message: string,
  age: number,
  extra: Partial<GraphCommit> = {},
): GraphCommit {
  return {
    sha: sha(digit),
    parents: parents.map(sha),
    message,
    author: 'example-user',
    date: START - age * DAY,
    branches: [],
    tags: [],
    pullRequest: null,
    ci: null,
    url: `${BASE}/commit/${sha(digit)}`,
    ...extra,
  };
}

/**
 * Principal con una fusión, una rama con PR abierto y otra rota.
 *
 * `main`: 1-2-3-4(fusión de 5); `feature/search`: 3-7-8; `fix/parser`: 2-d-e.
 */
export function sampleBranchGraph(repo: RepoRef): BranchGraph {
  const pull = (number: number) => ({ number, url: `${BASE}/pull/${number}` });
  const branch = (name: string, head: string) => ({
    name,
    sha: sha(head),
    isDefault: false,
    protected: false,
    pullRequest: null,
    ahead: 2,
    behind: 2,
  });
  return {
    repo,
    branches: [
      { ...branch('main', '4'), isDefault: true, protected: true, ahead: 0, behind: 0 },
      { ...branch('feature/search', '8'), pullRequest: pull(12), behind: 1 },
      { ...branch('fix/parser', 'e'), behind: 3 },
    ],
    commits: [
      commit('e', ['d'], 'Try another parser', 0, {
        branches: ['fix/parser'],
        ci: { status: 'failing', runId: '3' },
      }),
      commit('8', ['7'], 'Add search filters', 1, {
        branches: ['feature/search'],
        ci: { status: 'running', runId: '5' },
      }),
      commit('4', ['3', '5'], 'Merge pull request #11 from example-user/docs', 2, {
        branches: ['main'],
        pullRequest: pull(11),
        ci: { status: 'passing', runId: '4' },
      }),
      commit('7', ['3'], 'Add the search box', 3),
      commit('5', ['3'], 'Update the docs', 4),
      commit('d', ['2'], 'Change the parser', 5, { ci: { status: 'failing', runId: '2' } }),
      commit('3', ['2'], 'Prepare the release', 6, { tags: ['v1.4.0', 'stable'] }),
      commit('2', ['1'], 'Add the parser', 7, { ci: { status: 'passing', runId: '1' } }),
      commit('1', [], 'First commit', 8, { author: null, tags: ['v0.1.0'] }),
    ],
    truncated: false,
    moreBranches: false,
  };
}
