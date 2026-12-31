/** Repositorios locales inventados para las pruebas y la vista previa. */
import type { DiffHunk } from '../bindings/DiffHunk';
import type { GitFileStatus } from '../bindings/GitFileStatus';
import type { GitState } from '../bindings/GitState';
import type { LocalCommit } from '../bindings/LocalCommit';
import type { LocalRepo } from '../bindings/LocalRepo';

export interface FakeHunk {
  id: string;
  hunk: DiffHunk;
}

/** Un archivo con cambios: sus bloques sin preparar y preparados. */
export interface FakeFile {
  path: string;
  status: GitFileStatus;
  previousPath: string | null;
  sensitive: boolean;
  unstaged: FakeHunk[];
  staged: FakeHunk[];
  conflicted: boolean;
}

export interface FakeRepo {
  repo: LocalRepo;
  files: FakeFile[];
  history: LocalCommit[];
  state: Omit<
    GitState,
    'repo' | 'staged' | 'unstaged' | 'conflicts' | 'head' | 'lastMessage' | 'upstream'
  >;
}

export interface GitSample {
  gitVersion: string | null;
  repos: FakeRepo[];
  /** El agente SSH no tiene claves: hablar con el remoto falla salvo que se insista. */
  agentEmpty?: boolean;
}

export type GitVariant =
  'normal' | 'empty' | 'conflict' | 'rebase' | 'agent' | 'many' | 'nogit' | 'bigdiff' | 'groups';

const HOUR = 3600;

export const fakeSha = (seed: number): string => {
  let value = (seed + 1) * 2654435761;
  let text = '';
  while (text.length < 40) {
    value = (value * 48271 + 12345) % 2147483647;
    text += value.toString(16).padStart(8, '0');
  }
  return text.slice(0, 40);
};

export function hunk(path: string, at: number, added: string, removed: string): FakeHunk {
  return {
    id: `${path}#${at}`,
    hunk: {
      header: `@@ -${at},4 +${at},5 @@`,
      lines: [
        { kind: 'context', old: at, new: at, text: 'export function total(lines) {' },
        { kind: 'removed', old: at + 1, new: null, text: removed },
        { kind: 'added', old: null, new: at + 1, text: added },
        { kind: 'added', old: null, new: at + 2, text: '  // redondea al final, no en cada línea' },
        { kind: 'context', old: at + 2, new: at + 3, text: '}' },
      ],
    },
  };
}

/** Un bloque enorme, para medir que las diferencias grandes siguen fluidas. */
function bigHunk(total: number): FakeHunk {
  return {
    id: 'big#1',
    hunk: {
      header: `@@ -1,${total} +1,${total} @@`,
      lines: Array.from({ length: total }, (_, index) => {
        const kind = index % 5 === 1 ? 'removed' : index % 5 === 2 ? 'added' : 'context';
        const text = `  const value${index - (kind === 'added' ? 1 : 0)} = read(${kind === 'added' ? 'next' : 'previous'}, ${index % 7});`;
        return {
          kind,
          old: kind === 'added' ? null : index + 1,
          new: kind === 'removed' ? null : index + 1,
          text,
        };
      }),
    },
  };
}

export function fakeFile(
  path: string,
  status: GitFileStatus,
  side: 'staged' | 'unstaged' = 'unstaged',
  blocks = 1,
  sensitive = false,
): FakeFile {
  const hunks = Array.from({ length: blocks }, (_, index) =>
    hunk(path, 10 + index * 30, '  return round(sum(lines));', '  return sum(lines.map(round));'),
  );
  return {
    path,
    status,
    previousPath: status === 'renamed' ? path.replace(/\.(\w+)$/, '-antes.$1') : null,
    sensitive,
    staged: side === 'staged' ? hunks : [],
    unstaged: side === 'unstaged' ? hunks : [],
    conflicted: status === 'conflicted',
  };
}

const AUTHORS = ['Ada Ejemplo', 'Bruno Prueba', 'Carla Muestra', 'Dependabot'];
const SUBJECTS = [
  'Calcula el total con impuestos al final',
  'Corrige el formato de las fechas en el recibo',
  'Añade pruebas del carrito vacío',
  'Actualiza las dependencias de desarrollo',
  'Simplifica la validación del formulario de envío',
  'Guarda el último filtro elegido',
  'Arregla un desbordamiento en pantallas estrechas',
  'Documenta cómo arrancar el proyecto',
];

/** Una historia con ramas que salen y vuelven; los hijos van antes que sus padres. */
export function fakeHistory(total: number, now: number): LocalCommit[] {
  return Array.from({ length: total }, (_, index) => {
    const older = index + 1 < total ? [fakeSha(index + 1)] : [];
    // Cada doce, una fusión de una rama corta que nace tres más atrás.
    const merge = index % 12 === 2 && index + 6 < total;
    const side = index % 12 === 3;
    const parents = merge ? [fakeSha(index + 2), fakeSha(index + 1)] : older;
    const subject = SUBJECTS[index % SUBJECTS.length]!;
    return {
      sha: fakeSha(index),
      parents: side && index + 4 < total ? [fakeSha(index + 3)] : parents,
      message: merge ? `Fusiona la rama arreglo/${index}` : subject,
      author: AUTHORS[index % AUTHORS.length]!,
      date: now - index * HOUR * 7 - 900,
      branches: [],
      remoteBranches: [],
      tags: index > 0 && index % 20 === 0 ? [`v1.${Math.floor((total - index) / 20)}.0`] : [],
    };
  });
}

const branch = (name: string, sha: string, more: Partial<GitState['branches'][number]> = {}) => ({
  name,
  sha,
  current: false,
  upstream: `origin/${name}`,
  upstreamGone: false,
  ahead: 0,
  behind: 0,
  merged: false,
  updatedAt: 1_790_000_000,
  ...more,
});

function repo(id: string, name: string, folder: string, more: Partial<LocalRepo> = {}): LocalRepo {
  return {
    id,
    name,
    folder,
    branch: 'main',
    ahead: 0,
    behind: 0,
    changed: 0,
    conflicts: 0,
    github: `example-org/${name}`,
    group: null,
    problem: null,
    ...more,
  };
}

function baseState(history: LocalCommit[], now: number): FakeRepo['state'] {
  return {
    operation: null,
    truncated: false,
    branches: [branch('main', history[0]!.sha, { current: true })],
    remoteBranches: [],
    remotes: ['origin'],
    tags: history.flatMap(({ sha, tags }) => tags.map((name) => ({ name, sha }))),
    stashes: [],
    author: 'Ada Ejemplo',
    signs: true,
    lastPushed: false,
    fetchedAt: now - 2 * HOUR,
    undo: null,
    redo: null,
    worktrees: [],
  };
}

function shop(now: number, total: number): FakeRepo {
  const history = fakeHistory(total, now);
  const tip = (index: number) => history[Math.min(index, total - 1)]!.sha;
  history[0]!.branches = ['main'];
  history[1]!.remoteBranches = ['origin/arreglo/fechas'];
  history[2]!.remoteBranches = ['origin/main'];
  history[3]!.branches = ['funcion/cupones-de-descuento'];
  history[5]!.branches = ['arreglo/recibo'];
  const state = baseState(history, now);
  state.branches = [
    branch('main', tip(0), { current: true, ahead: 2, behind: 1 }),
    branch('funcion/cupones-de-descuento', tip(3), { ahead: 3, updatedAt: now - 5 * HOUR }),
    branch('arreglo/recibo', tip(5), { merged: true, upstreamGone: true }),
  ];
  state.remoteBranches = [
    { name: 'origin/arreglo/fechas', sha: tip(1) },
    { name: 'origin/dependabot/npm/ejemplo-2.1.0', sha: tip(4) },
  ];
  state.stashes = [
    {
      sha: fakeSha(9001),
      message: 'A medias: filtro por fecha',
      createdAt: now - 26 * HOUR,
      backup: false,
    },
  ];
  return {
    repo: repo('local-1', 'tienda-web', '~/proyectos/tienda-web', { ahead: 2, behind: 1 }),
    files: [
      fakeFile('src/carrito/total.ts', 'modified', 'unstaged', 2),
      fakeFile('src/componentes/formulario-de-envio/ResumenDelPedido.tsx', 'modified'),
      fakeFile('src/carrito/cupones.ts', 'untracked'),
      fakeFile('.env.local', 'untracked', 'unstaged', 1, true),
      fakeFile('README.md', 'modified', 'staged'),
      fakeFile('docs/arranque.md', 'renamed', 'staged'),
    ],
    history,
    state,
  };
}

/** Un proyecto de verdad: mensajes con cuerpo y ramas `feature/*`, algunas ya borradas en el remoto. */
function aurora(now: number): FakeRepo {
  const entry = shop(now, 60);
  const { history, state } = entry;
  entry.repo = repo('local-1', 'aurora-backend', '~/proyectos/aurora-backend', {
    ahead: 2,
    behind: 1,
  });
  const body =
    'Antes el total se redondeaba en cada línea y podía desviarse un céntimo.\n\nAhora se redondea una sola vez, al final, y las pruebas lo comprueban con cien líneas.\nCierra la incidencia del recibo.';
  for (const index of [0, 1, 4, 7]) {
    history[index]!.message = `${history[index]!.message}\n\n${body}`;
  }
  history[1]!.remoteBranches = ['origin/feature/exportar-facturas-en-varios-formatos'];
  history[6]!.branches = ['feature/avisos-por-correo'];
  history[8]!.branches = ['feature/informe-mensual'];
  history[10]!.branches = ['release/2.4'];
  history[11]!.branches = ['release/2.3'];
  const tip = (index: number) => history[index]!.sha;
  state.branches.push(
    branch('feature/avisos-por-correo', tip(6), {
      upstreamGone: true,
      merged: true,
      updatedAt: now - 90 * HOUR,
    }),
    branch('feature/informe-mensual', tip(8), { upstreamGone: true, updatedAt: now - 300 * HOUR }),
    branch('release/2.4', tip(10), { merged: true }),
    branch('release/2.3', tip(11), { merged: true, upstreamGone: true }),
  );
  state.remoteBranches.push({
    name: 'origin/feature/exportar-facturas-en-varios-formatos',
    sha: tip(1),
  });
  return entry;
}

/** Dos proyectos con sus partes, dos sueltos y uno cuya carpeta ya no está. */
function grouped(now: number): FakeRepo[] {
  const part = (
    id: number,
    name: string,
    folder: string,
    more: Partial<LocalRepo>,
    changed: readonly string[] = [],
  ): FakeRepo => {
    const history = fakeHistory(12, now - id * 5 * HOUR);
    history[0]!.branches = [more.branch ?? 'main'];
    const state = baseState(history, now);
    state.branches = [
      branch(more.branch ?? 'main', history[0]!.sha, {
        current: true,
        ahead: more.ahead ?? 0,
        behind: more.behind ?? 0,
      }),
    ];
    return {
      repo: repo(`local-${id}`, name, folder, more),
      files: changed.map((path) => fakeFile(path, 'modified')),
      history,
      state,
    };
  };
  return [
    aurora(now),
    part(2, 'aurora-frontend', '~/proyectos/aurora-frontend', { behind: 3 }, [
      'src/App.tsx',
      'src/estilos.css',
    ]),
    part(3, 'aurora-movil', '~/proyectos/aurora-movil', { branch: 'feature/inicio-de-sesion' }),
    part(4, 'back', '~/proyectos/nube/back', { ahead: 1 }, ['src/servidor.ts']),
    part(5, 'front', '~/proyectos/nube/front', {}),
    part(6, 'notas', '~/notas', { github: null }),
    part(7, 'guiones-sueltos', '~/pruebas/guiones-sueltos', {}, ['copiar.sh']),
    part(8, 'prototipo-antiguo', '~/pruebas/prototipo-antiguo', {
      branch: null,
      github: null,
      problem: 'missing',
    }),
  ];
}

export function gitSample(variant: GitVariant = 'normal', now = 1_790_000_000): GitSample {
  if (variant === 'empty') {
    return { gitVersion: '2.45.0', repos: [] };
  }
  if (variant === 'nogit') {
    return { gitVersion: null, repos: [] };
  }
  if (variant === 'groups') {
    return { gitVersion: '2.45.0', repos: grouped(now) };
  }
  const main = shop(now, variant === 'many' ? 2000 : 80);
  if (variant === 'conflict' || variant === 'rebase') {
    main.state.operation = variant === 'rebase' ? 'rebase' : 'merge';
    main.files = [
      fakeFile('src/carrito/total.ts', 'conflicted'),
      fakeFile('src/recibo/formato.ts', 'conflicted'),
      fakeFile('README.md', 'modified', 'staged'),
    ];
  }
  if (variant === 'bigdiff') {
    main.files[0]!.unstaged = [bigHunk(5000)];
  }
  const payments = fakeHistory(30, now - 3 * HOUR);
  payments[0]!.branches = ['funcion/reembolsos'];
  payments[0]!.remoteBranches = ['origin/funcion/reembolsos'];
  const paymentsState = baseState(payments, now);
  paymentsState.branches = [
    branch('funcion/reembolsos', payments[0]!.sha, { current: true }),
    branch('main', payments[4]!.sha, { merged: true }),
  ];
  paymentsState.signs = false;
  const notes = fakeHistory(6, now - 40 * HOUR);
  notes[0]!.branches = ['main'];
  return {
    gitVersion: '2.45.0',
    agentEmpty: variant === 'agent',
    repos: [
      main,
      {
        repo: repo('local-2', 'api-pagos', '~/proyectos/api-pagos', {
          branch: 'funcion/reembolsos',
        }),
        files: [],
        history: payments,
        state: paymentsState,
      },
      {
        repo: repo('local-3', 'notas', '~/notas', { github: null }),
        files: [],
        history: notes,
        state: { ...baseState(notes, now), remotes: [], signs: false },
      },
      {
        repo: repo('local-4', 'prototipo-antiguo', '~/pruebas/prototipo-antiguo', {
          branch: null,
          github: null,
          problem: 'missing',
        }),
        files: [],
        history: [],
        state: baseState(payments, now),
      },
    ],
  };
}
