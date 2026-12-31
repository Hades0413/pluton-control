/** Junto a la rama actual: cómo fue su última ejecución y si tiene un pull request, con lo que ya se sabe. */
import { useQuery } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { href } from '../../../app/router';
import { useSession } from '../../../app/session';
import type { RunStatus } from '../../../bindings/RunStatus';
import { Icon, type Tone } from '../../../components/Icon';
import { useTransport } from '../../../transport/transport';
import { runKey } from '../../ci/RunRow';
import { CI_VIEW_KEY } from '../../ci/views';
import { pullKey } from '../../pulls/pulls';
import styles from './BranchStatus.module.css';

/** En qué ha quedado, en cuatro palabras. */
function outcome(status: RunStatus): [Tone, 'ok' | 'failed' | 'running' | 'other'] {
  if (status.state !== 'completed') {
    return ['running', 'running'];
  }
  if (status.conclusion === 'success') {
    return ['ok', 'ok'];
  }
  return status.conclusion === 'failure' || status.conclusion === 'timedOut'
    ? ['danger', 'failed']
    : ['neutral', 'other'];
}

export function BranchStatus({ github, branch }: { github: string; branch: string }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const session = useSession();
  // `enabled: false`: solo lo que otra pantalla ya ha leído; abrir un repositorio no pide nada.
  const ci = useQuery({ queryKey: ['core', 'ci'], queryFn: () => transport.ci(), enabled: false });
  const pulls = useQuery({
    queryKey: ['core', 'pulls'],
    queryFn: () => transport.pulls(),
    enabled: false,
  });
  const same = (repo: { owner: string; name: string }) =>
    `${repo.owner}/${repo.name}`.toLowerCase() === github.toLowerCase();
  const run = ci.data?.runs
    .filter((item) => same(item.repo) && item.run.branch === branch)
    .sort((a, b) => (b.run.startedAt ?? 0) - (a.run.startedAt ?? 0))[0]?.run;
  const pull = pulls.data?.items.find((item) => same(item.repo) && item.branch === branch);
  const go = (route: 'ci' | 'pulls', key: string) => {
    session.set(`detail.${route}`, key);
    if (route === 'ci') {
      session.set(CI_VIEW_KEY, 'runs');
    }
    window.location.hash = href(route);
  };
  const [tone, result] = run ? outcome(run.status) : ['neutral' as const, 'other' as const];
  const said = t(`git.branchStatus.${result}`);
  return (
    <>
      {run && (
        <button
          type="button"
          className={styles['badge']}
          title={said}
          aria-label={said}
          onClick={() => go('ci', runKey(run.id))}
        >
          <Icon tone={tone} />
        </button>
      )}
      {pull && (
        <button
          type="button"
          className={styles['badge']}
          aria-label={t('git.branchStatus.pull', { number: pull.number })}
          title={pull.title}
          onClick={() => go('pulls', pullKey(pull))}
        >
          #{pull.number}
        </button>
      )}
    </>
  );
}
