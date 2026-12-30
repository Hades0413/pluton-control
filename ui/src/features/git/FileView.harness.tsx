/** Monta una pieza de «Git local» con su contexto de verdad y el transporte de pega, sin el resto de la pantalla. */
import { QueryClientProvider } from '@tanstack/react-query';
import { render } from '@testing-library/react';
import { useEffect, useState, type ReactNode } from 'react';
import { I18nextProvider } from 'react-i18next';
import { createQueryClient } from '../../app/queries';
import { SessionContext, SessionStore } from '../../app/session';
import type { GitAction } from '../../bindings/GitAction';
import type { GitState } from '../../bindings/GitState';
import { i18n } from '../../i18n';
import { fakeData } from '../../test/fixtures';
import '../../test/render';
import { createFakeTransport } from '../../transport/fake';
import { gitSample, type GitVariant } from '../../transport/git-samples';
import { TransportContext } from '../../transport/transport';
import { GitContext, type GitRepo } from './context';
import { Dialogs, type Ask } from './Dialogs';
import { stateKey } from './queries';

export function renderPiece(piece: ReactNode, variant: GitVariant = 'normal') {
  const transport = createFakeTransport({ ...fakeData(), git: gitSample(variant) });
  const client = createQueryClient();
  const actions: GitAction[] = [];
  const opened: string[] = [];
  const gitAct = transport.gitAct.bind(transport);
  transport.gitAct = (id, action) => {
    actions.push(action);
    return gitAct(id, action);
  };

  function Harness() {
    const [state, setState] = useState<GitState | null>(null);
    const [ask, setAsk] = useState<Ask | null>(null);
    useEffect(() => {
      void transport.gitState('local-1').then((outcome) => setState(outcome.state));
    }, []);
    if (!state) {
      return null;
    }
    const act = async (action: GitAction) => {
      const outcome = await transport.gitAct(state.repo.id, action);
      client.setQueryData(stateKey(state.repo.id), outcome);
      setState(outcome.state);
      void client.invalidateQueries({ queryKey: ['git', 'diff'] });
      return outcome.kind === 'done';
    };
    const repo = {
      state,
      running: null,
      act,
      ask: setAsk,
      openFile: () => undefined,
      openCommit: () => undefined,
      openConflict: (path: string) => opened.push(path),
      say: () => undefined,
    } as unknown as GitRepo;
    return (
      <GitContext value={repo}>
        {piece}
        <Dialogs ask={ask} onClose={() => setAsk(null)} act={(action) => void act(action)} />
      </GitContext>
    );
  }

  const view = render(
    <I18nextProvider i18n={i18n}>
      <QueryClientProvider client={client}>
        <TransportContext value={transport}>
          <SessionContext value={new SessionStore()}>
            <Harness />
          </SessionContext>
        </TransportContext>
      </QueryClientProvider>
    </I18nextProvider>,
  );
  return { ...view, transport, client, actions, opened };
}
