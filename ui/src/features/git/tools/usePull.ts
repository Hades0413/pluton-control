/** Bajar: si se sabe que hay algo que traer, antes se enseña qué. Lo usan la barra y la paleta. */
import type { PullMode } from '../../../bindings/PullMode';
import { useGit } from '../context';

export function usePull() {
  const { state, act, ask } = useGit();
  const { upstream, repo } = state;
  return (mode: PullMode) => {
    const run = () => void act({ kind: 'pull', mode, anyKey: false });
    if (repo.behind > 0 && upstream !== null) {
      ask({ kind: 'incoming', mode: 'pull', branch: upstream, run });
    } else {
      run();
    }
  };
}
