/** La revisión de seguridad, de pega: un caso de cada, con datos inventados. */
import type { GitDependencyReport } from '../bindings/GitDependencyReport';
import type { GitReview } from '../bindings/GitReview';
import type { GitReviewScope } from '../bindings/GitReviewScope';
import { fakeSha } from './git-samples';

export function fakeReview(scope: GitReviewScope): GitReview {
  const outgoing: GitReview['findings'] = [
    {
      kind: 'secret',
      severity: 'critical',
      path: 'src/pagos/cliente.ts',
      line: 12,
      commit: fakeSha(1),
      onlyHistory: false,
      detail: null,
    },
    {
      kind: 'secret',
      severity: 'critical',
      path: 'scripts/desplegar.sh',
      line: 4,
      commit: fakeSha(2),
      onlyHistory: true,
      detail: null,
    },
    {
      kind: 'sensitiveFile',
      severity: 'high',
      path: '.env.produccion',
      line: null,
      commit: fakeSha(2),
      onlyHistory: false,
      detail: null,
    },
  ];
  const rest: GitReview['findings'] = [
    {
      kind: 'untrustedCode',
      severity: 'high',
      path: '.github/workflows/revision.yml',
      line: null,
      commit: null,
      onlyHistory: false,
      detail: null,
    },
    {
      kind: 'broadPermissions',
      severity: 'medium',
      path: '.github/workflows/ci.yml',
      line: null,
      commit: null,
      onlyHistory: false,
      detail: null,
    },
    {
      kind: 'unpinnedAction',
      severity: 'low',
      path: '.github/workflows/ci.yml',
      line: null,
      commit: null,
      onlyHistory: false,
      detail: 'ejemplo/accion@v2',
    },
    {
      kind: 'hardcodedPassword',
      severity: 'high',
      path: 'servicios/informes/ajustes.py',
      line: 18,
      commit: null,
      onlyHistory: false,
      detail: 'password',
    },
    {
      kind: 'codeInjection',
      severity: 'high',
      path: 'src/pagos/consultas.ts',
      line: 41,
      commit: null,
      onlyHistory: false,
      detail: 'SQL',
    },
    {
      kind: 'unsafeContainer',
      severity: 'medium',
      path: 'Dockerfile',
      line: 1,
      commit: null,
      onlyHistory: false,
      detail: 'root',
    },
  ];
  const published: GitReview['findings'] = [
    {
      kind: 'leakedSecret',
      severity: 'critical',
      path: 'scripts/copia.sh',
      line: 9,
      commit: fakeSha(5),
      onlyHistory: true,
      detail: null,
    },
  ];
  return {
    commits: scope === 'history' ? 128 : 2,
    findings: {
      outgoing,
      all: [...outgoing, ...rest],
      history: [...outgoing, ...published, ...rest],
    }[scope],
    more: 0,
    complete: true,
    lockfiles: [
      { path: 'pnpm-lock.yaml', ecosystem: 'npm', packages: 412 },
      { path: 'servicios/informes/Cargo.lock', ecosystem: 'rust', packages: 87 },
    ],
    unread: ['herramientas/requirements.txt'],
  };
}

export function fakeDependencies(): GitDependencyReport {
  const url = (ghsa: string) => `https://github.com/advisories/${ghsa}`;
  return {
    packages: 494,
    skipped: 5,
    complete: true,
    vulnerabilities: [
      {
        ecosystem: 'npm',
        package: 'ejemplo-plantillas',
        version: '4.17.15',
        paths: ['pnpm-lock.yaml'],
        ghsa: 'GHSA-aaaa-bbbb-cccc',
        cve: 'CVE-2099-0001',
        severity: 'critical',
        summary: 'Ejecución de código al procesar una plantilla preparada',
        url: url('GHSA-aaaa-bbbb-cccc'),
        malware: false,
        fixed: '4.17.21',
      },
      {
        ecosystem: 'rust',
        package: 'ejemplo-tiempo',
        version: '0.1.43',
        paths: ['servicios/informes/Cargo.lock'],
        ghsa: 'GHSA-dddd-eeee-ffff',
        cve: null,
        severity: 'medium',
        summary: 'Cierre inesperado al leer la zona horaria',
        url: url('GHSA-dddd-eeee-ffff'),
        malware: false,
        fixed: '0.2.23',
      },
      {
        ecosystem: 'npm',
        package: 'ejemplo-colores',
        version: '1.4.1',
        paths: ['pnpm-lock.yaml'],
        ghsa: 'GHSA-gggg-hhhh-iiii',
        cve: null,
        severity: 'low',
        summary: 'Expresión lenta con textos muy largos',
        url: url('GHSA-gggg-hhhh-iiii'),
        malware: false,
        fixed: null,
      },
    ],
  };
}
