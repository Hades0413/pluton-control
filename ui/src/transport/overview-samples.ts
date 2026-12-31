/** Datos ficticios del detalle de un cambio, la lista de PR y la ficha de un repositorio para el transporte falso. */
import type { ChangedFile } from '../bindings/ChangedFile';
import type { CommitCi } from '../bindings/CommitCi';
import type { CommitDetail } from '../bindings/CommitDetail';
import type { DataStatus } from '../bindings/DataStatus';
import type { DiffLine } from '../bindings/DiffLine';
import type { PullItem } from '../bindings/PullItem';
import type { PullsReport } from '../bindings/PullsReport';
import type { RepoOverview } from '../bindings/RepoOverview';
import type { RepoRef } from '../bindings/RepoRef';
import { sampleBranchGraph } from './insight-samples';

const DAY = 86_400;
const START = 1_790_000_000;

const url = (repo: RepoRef, tail: string) =>
  `https://github.com/${repo.owner}/${repo.name}/${tail}`;

const context = (old: number, now: number, text: string): DiffLine => ({
  kind: 'context',
  old,
  new: now,
  text,
});
const removed = (old: number, text: string): DiffLine => ({
  kind: 'removed',
  old,
  new: null,
  text,
});
const added = (now: number, text: string): DiffLine => ({
  kind: 'added',
  old: null,
  new: now,
  text,
});

/** Un archivo por cada caso que la interfaz tiene que saber pintar. */
export function sampleChangedFiles(): ChangedFile[] {
  return [
    {
      path: 'src/search/filters.ts',
      previousPath: null,
      status: 'modified',
      additions: 5,
      deletions: 2,
      diff: {
        kind: 'lines',
        truncated: false,
        hunks: [
          {
            header: '@@ -12,6 +12,8 @@ export function filters(query: Query) {',
            lines: [
              context(12, 12, '  const found: Filter[] = [];'),
              removed(13, '  if (query.text) {'),
              added(13, '  const text = query.text.trim();'),
              added(14, '  if (text) {'),
              context(14, 15, "    found.push({ kind: 'text', value: text });"),
              context(15, 16, '  }'),
              removed(16, '  return found;'),
              added(17, '  // <b>Text, never markup</b>'),
              added(18, "  const apiKey = '••••••••';"),
              added(19, '  return found.filter((filter) => filter.value !== apiKey);'),
              context(17, 20, '}'),
            ],
          },
          {
            header: '@@ -40,3 +43,3 @@',
            lines: [
              context(40, 43, 'export const LIMIT = 50;'),
              removed(41, `export const LONG = '${'very long line '.repeat(12)}';`),
              added(44, `export const LONG = '${'another very long line '.repeat(10)}';`),
              context(42, 45, ''),
            ],
          },
        ],
      },
    },
    {
      path: 'src/search/query.ts',
      previousPath: 'src/search/request.ts',
      status: 'renamed',
      additions: 0,
      deletions: 0,
      diff: { kind: 'withheld', reason: 'notSent' },
    },
    {
      path: 'config/example.env',
      previousPath: null,
      status: 'modified',
      additions: 1,
      deletions: 1,
      diff: { kind: 'withheld', reason: 'secretsFile' },
    },
    {
      path: 'docs/screenshot.png',
      previousPath: null,
      status: 'added',
      additions: 0,
      deletions: 0,
      diff: { kind: 'withheld', reason: 'binary' },
    },
    {
      path: 'web/pnpm-lock.yaml',
      previousPath: null,
      status: 'modified',
      additions: 4210,
      deletions: 3984,
      diff: { kind: 'withheld', reason: 'tooLarge' },
    },
    {
      path: 'src/search/results.ts',
      previousPath: null,
      status: 'added',
      additions: 640,
      deletions: 0,
      diff: {
        kind: 'lines',
        truncated: true,
        hunks: [
          {
            header: '@@ -0,0 +1,640 @@',
            lines: Array.from({ length: 40 }, (_, at) =>
              added(at + 1, `export const result${at} = { index: ${at} };`),
            ),
          },
        ],
      },
    },
  ];
}

/** El cambio `sha` del grafo de ejemplo; si no está allí, uno cualquiera con ese identificador. */
export function sampleCommitDetail(repo: RepoRef, sha: string): CommitDetail {
  const found = sampleBranchGraph(repo).commits.find((commit) => commit.sha === sha);
  // Además, uno en una cadena de carpetas, que el árbol enseña junta.
  const files: ChangedFile[] = [
    ...sampleChangedFiles(),
    {
      path: 'api/src/main/java/org/example/SearchController.java',
      previousPath: null,
      status: 'modified',
      additions: 2,
      deletions: 1,
      diff: {
        kind: 'lines',
        truncated: false,
        hunks: [
          {
            header: '@@ -8,3 +8,4 @@ public class SearchController {',
            lines: [
              context(8, 8, '  public List<Result> search(String text) {'),
              removed(9, '    return service.find(text);'),
              added(9, '    return service.find(text.trim());'),
              added(10, '    // filtered on the server'),
              context(10, 11, '  }'),
            ],
          },
        ],
      },
    },
  ];
  return {
    repo,
    sha,
    title: found?.message ?? 'Add search filters',
    body: 'Lets people narrow the results by text.\n\n- keeps the order\n- <script>never runs</script>',
    bodyTruncated: false,
    author: found ? found.author : 'example-user',
    committedAt: found?.date ?? START - DAY,
    additions: files.reduce((sum, file) => sum + file.additions, 0),
    deletions: files.reduce((sum, file) => sum + file.deletions, 0),
    files,
    moreFiles: false,
    verified: true,
    parents: found?.parents ?? ['7'.repeat(40)],
    url: url(repo, `commit/${sha}`),
  };
}

/** PR en todos los estados, con Dependabot repitiendo paquete en varios repositorios. */
export function samplePulls(repos: RepoRef[], data: DataStatus): PullsReport {
  const at = (index: number) => repos[index % repos.length]!;
  const pull = (
    index: number,
    repo: number,
    title: string,
    ci: CommitCi,
    extra: Partial<PullItem> = {},
  ): PullItem => ({
    repo: at(repo),
    number: 100 + index,
    title,
    author: 'example-dev',
    bot: false,
    draft: false,
    branch: `feature/example-${index}`,
    ci,
    url: url(at(repo), `pull/${100 + index}`),
    createdAt: data.generatedAt - (index + 1) * DAY,
    ...extra,
  });
  const bot = (index: number, repo: number, ci: CommitCi, pack = 'example-package') =>
    pull(index, repo, `Bump ${pack} from 1.2.0 to 1.3.0`, ci, {
      author: 'dependabot[bot]',
      bot: true,
      branch: `dependabot/npm_and_yarn/${pack}-1.3.0`,
    });
  const items = repos.length
    ? [
        pull(0, 0, 'Add search filters', 'passing'),
        bot(1, 0, 'passing'),
        bot(2, 1, 'passing'),
        bot(3, 2, 'failing'),
        pull(4, 1, 'Change the parser so that very long titles wrap without being cut', 'failing'),
        pull(5, 2, 'Try another cache', 'running', { author: 'example-person' }),
        pull(6, 0, 'Draft: new settings screen', 'noRuns', { draft: true }),
        pull(7, 1, 'Update the docs', 'noRuns'),
        bot(8, 3, 'inconclusive', 'other-library'),
        pull(9, 3, 'An old change with no date', 'passing', { createdAt: null }),
      ]
    : [];
  return { items, data };
}

export function sampleRepoOverview(repo: RepoRef): RepoOverview {
  const sha = (digit: string) => digit.repeat(40);
  const commit = (digit: string, title: string, age: number, author: string | null) => ({
    sha: sha(digit),
    title,
    author,
    date: START - age * DAY,
    url: url(repo, `commit/${sha(digit)}`),
  });
  return {
    repo,
    description: 'A small service that shows how the example works.',
    topics: ['example', 'search', 'desktop'],
    license: 'MIT',
    languages: [
      { name: 'TypeScript', percent: 58.4 },
      { name: 'Rust', percent: 30.1 },
      { name: 'CSS', percent: 6.2 },
      { name: 'Shell', percent: 2.8 },
      { name: 'HTML', percent: 1.4 },
      { name: 'Dockerfile', percent: 0.7 },
      { name: '', percent: 0.4 },
    ],
    stars: 42,
    forks: 3,
    watchers: 5,
    sizeKb: 18_432,
    createdAt: START - 400 * DAY,
    pushedAt: START - DAY,
    latestRelease: {
      tag: 'v1.4.0',
      name: 'Search filters',
      publishedAt: START - 20 * DAY,
      url: url(repo, 'releases/tag/v1.4.0'),
    },
    recentCommits: [
      commit('4', 'Merge pull request #11 from example-user/docs', 2, 'example-user'),
      commit('3', 'Prepare the release', 6, 'example-user'),
      commit('2', 'Add the parser', 7, 'example-dev'),
      commit('1', 'First commit', 8, null),
    ],
    contributors: [
      { login: 'example-user', commits: 214 },
      { login: 'example-dev', commits: 87 },
      { login: 'dependabot[bot]', commits: 31 },
    ],
    partial: false,
  };
}
