/** El propietario elegido en la cabecera: vale para Hoy, Repos y CI/CD. */
import { createContext, use } from 'react';
import { useAccounts } from '../../app/queries';
import { useSessionState, useSession } from '../../app/session';
import { OwnerVisibilityContext } from './visibility';

export interface OwnerScope {
  /** Los que se pueden elegir (sin los ocultos). */
  owners: readonly string[];
  /** `''`: todos. */
  selected: string;
  hidden: readonly string[];
  select: (owner: string) => void;
  shows: (owner: string) => boolean;
}

export function useOwnerState(): OwnerScope {
  const accounts = useAccounts().data?.accounts ?? [];
  const visibility = use(OwnerVisibilityContext);
  const session = useSession();
  const [chosen, setChosen] = useSessionState('owner', '');

  const all = [...new Set(accounts.map(({ owner }) => owner))];
  const hidden = accounts.filter(({ id }) => visibility?.hidden.has(id)).map(({ owner }) => owner);
  const owners = all.filter((owner) => !hidden.includes(owner)).sort();
  // Una cuenta desconectada u oculta deja de estar elegida.
  const selected = owners.includes(chosen) ? chosen : '';

  return {
    owners,
    selected,
    hidden,
    select: (owner) => {
      setChosen(owner);
      // Lo que se veía ya no es la misma lista: a la primera página y sin detalle abierto.
      session.forget('page.');
      session.forget('detail.');
    },
    shows: (owner) => !hidden.includes(owner) && (selected === '' || owner === selected),
  };
}

export const OwnerContext = createContext<OwnerScope | null>(null);

export function useOwner(): OwnerScope {
  const scope = use(OwnerContext);
  if (!scope) {
    throw new Error('OwnerContext is not provided');
  }
  return scope;
}
