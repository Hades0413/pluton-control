/** Detalles ficticios para las pruebas y las capturas. */
import type { DependencyAlertDetail } from '../bindings/DependencyAlertDetail';
import type { PullRequestDetail } from '../bindings/PullRequestDetail';
import type { SecretAlertDetail } from '../bindings/SecretAlertDetail';
import type { SecretCode } from '../bindings/SecretCode';
import type { UpdateStatus } from '../bindings/UpdateStatus';

const DAY = 86_400;
const repo = { id: '1000', owner: 'example-org', name: 'atlas-api-0' };
const url = 'https://github.com/example-org/atlas-api-0';

export function alertDetail(now: number): DependencyAlertDetail {
  return {
    repo,
    number: 1,
    state: 'open',
    severity: 'critical',
    package: 'example-package',
    ecosystem: 'npm',
    manifestPath: 'web/pnpm-lock.yaml',
    scope: 'runtime',
    relationship: 'transitive',
    vulnerableRange: '>= 1.0.0, < 2.4.1',
    patchedVersion: '2.4.1',
    cveId: 'CVE-0000-0000',
    ghsaId: 'GHSA-xxxx-xxxx-xxxx',
    cvssScore: 9.8,
    cvssVector: null,
    summary: 'example-package: remote code execution',
    description:
      'A crafted input reaches an unsafe evaluation.\n\n<img src=x onerror=alert(1)> DESCRIPTION-MARK',
    descriptionTruncated: true,
    publishedAt: now - 9 * DAY,
    updatedAt: null,
    createdAt: now - 3 * DAY,
    fixedAt: null,
    dismissedAt: null,
    dismissedReason: null,
    url,
  };
}

export function secretDetail(now: number): SecretAlertDetail {
  return {
    repo,
    number: 1,
    secretType: 'Example API key',
    state: 'open',
    resolution: null,
    validity: 'active',
    publiclyLeaked: true,
    provider: 'Example Cloud',
    pushProtectionBypassed: true,
    pushProtectionBypassedAt: now - 2 * DAY,
    multiRepo: null,
    createdAt: now - 2 * DAY,
    updatedAt: null,
    resolvedAt: null,
    locations: [
      {
        kind: 'commit',
        path: 'config/example.env',
        startLine: 3,
        endLine: 3,
        commit: 'abcdef0123456',
        url: null,
      },
      {
        kind: 'issue',
        path: null,
        startLine: null,
        endLine: null,
        commit: null,
        url: `${url}/issues/4`,
      },
    ],
    moreLocations: true,
    url,
  };
}

export function secretCode(now: number): SecretCode {
  return {
    state: 'shown',
    path: 'config/example.env',
    commit: 'abcdef0123456',
    title: 'Add example settings',
    author: 'Example Person',
    committedAt: now - 2 * DAY,
    lines: [
      { number: 2, text: '# <b>example</b>', flagged: false },
      { number: 3, text: 'API_KEY=••••••••', flagged: true },
      { number: 4, text: '\tNAME=••••••••', flagged: false },
    ],
    moreLines: true,
  };
}

export function pullDetail(now: number): PullRequestDetail {
  return {
    repo,
    number: 100,
    title: 'Bump example-package',
    author: 'example-dev',
    state: 'open',
    draft: false,
    baseBranch: 'main',
    headBranch: 'deps/example-package-2.4.1',
    headSha: 'a1b2c3d4e5f60718293a4b5c6d7e8f9001122334',
    description: 'Updates example-package to 2.4.1.',
    descriptionTruncated: false,
    additions: 12,
    deletions: 9,
    changedFiles: 2,
    files: [
      {
        path: 'web/package.json',
        previousPath: null,
        status: 'modified',
        additions: 1,
        deletions: 1,
        diff: {
          kind: 'lines',
          truncated: false,
          hunks: [
            {
              header: '@@ -3,3 +3,3 @@',
              lines: [
                { kind: 'context', old: 3, new: 3, text: '  "dependencies": {' },
                { kind: 'removed', old: 4, new: null, text: '    "example-package": "2.4.0"' },
                { kind: 'added', old: null, new: 4, text: '    "example-package": "2.4.1"' },
                { kind: 'context', old: 5, new: 5, text: '  }' },
              ],
            },
          ],
        },
      },
      {
        path: 'web/pnpm-lock.yaml',
        previousPath: null,
        status: 'modified',
        additions: 11,
        deletions: 8,
        diff: { kind: 'withheld', reason: 'tooLarge' },
      },
    ],
    moreFiles: false,
    ci: 'passing',
    mergeable: 'yes',
    mergeState: 'blocked',
    createdAt: now - 4 * DAY,
    updatedAt: null,
    url,
  };
}

export function availableUpdate(now: number): UpdateStatus {
  return {
    currentVersion: '0.1.0',
    automatic: true,
    checkedAt: now - 3600,
    result: {
      state: 'available',
      version: '0.2.0',
      publishedAt: now - DAY,
      notes: '- Example change\n<b>NOTES-MARK</b>',
      notesTruncated: true,
      url: 'https://github.com/example-user/example-app/releases/tag/v0.2.0',
    },
  };
}
