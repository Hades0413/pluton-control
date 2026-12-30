/**
 * El propietario elegido en la cabecera: vale para Hoy, Repos y CI/CD. Los ocultos en Ajustes ya no llegan del núcleo;
 * aquí solo se sabe cuántos son, para decirlo.
 */
import { createContext, use } from 'react';
import { useAccounts } from '../../app/queries';
import { useInterface, useRemember } from '../../app/remember';
import { useSession, useSessionState } from '../../app/session';

export const OWNER_KEY = 'owner';

export interface OwnerScope {
  /** Los que se pueden elegir: conectados y no ocultos. */
  owners: readonly string[];
  /** `''`: todos. */
  selected: string;
  /** Cuentas ocultas. */
  hidden: number;
  select: (owner: string) => void;
  shows: (owner: string) => boolean;
}

export function useOwnerState(): OwnerScope {
  const accounts = useAccounts().data?.accounts ?? [];
  const session = useSession();
  const remembered = useInterface().selectedOwner;
  const remember = useRemember();
  // Lo que manda en esta ventana (p. ej. abrir un aviso enseña todos) sin cambiar lo guardado.
  const [override, setChosen] = useSessionState<string | null>(OWNER_KEY, null);
  const chosen = override ?? remembered;

  const owners = [
    ...new Set(accounts.filter((account) => !account.hidden).map(({ owner }) => owner)),
  ].sort();
  // Una cuenta desconectada u oculta deja de estar elegida.
  const selected = owners.includes(chosen) ? chosen : '';

  return {
    owners,
    selected,
    hidden: accounts.filter((account) => account.hidden).length,
    select: (owner) => {
      setChosen(owner);
      // Si no se puede guardar, la elección vale mientras la ventana siga abierta.
      remember({ key: 'selectedOwner', value: owner }).catch(() => undefined);
      // Lo que se veía ya no es la misma lista: a la primera página y sin detalle abierto.
      session.forget('page.');
      session.forget('detail.');
    },
    shows: (owner) => selected === '' || owner === selected,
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
