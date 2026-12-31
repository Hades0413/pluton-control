/**
 * Piezas en su propio archivo que se pintan en cuanto llegan; si ya han llegado, en el acto. No usan `lazy`: con él,
 * React enseña siempre el hueco y no deja que nada lo sustituya hasta 300 ms después, aunque el archivo tarde 5.
 */
import { createElement, useEffect, useState, type ComponentType, type JSX } from 'react';

export interface Ready<P> {
  (props: P): JSX.Element | null;
  /** Se puede llamar las veces que haga falta. Si falla no pasa nada: se vuelve a pedir al pintarla. */
  preload: () => Promise<void>;
}

type State<P> = { component: ComponentType<P> | null } | { error: unknown };

/** `Waiting` se ve solo mientras el archivo no ha llegado; sin él, no se ve nada. */
export function ready<P extends object>(
  load: () => Promise<ComponentType<P>>,
  Waiting?: ComponentType<P>,
): Ready<P> {
  let arrived: ComponentType<P> | null = null;
  const fetch = async () => (arrived ??= await load());
  const Piece = (props: P) => {
    // El compilador de React sacaría lo de abajo fuera de `ready`, donde `arrived` no existe.
    'use no memo';
    // Lo elegido al montarla ya no cambia: volver a montarla perdería su estado.
    const [state, setState] = useState<State<P>>(() => ({ component: arrived }));
    const waiting = 'component' in state && state.component === null;
    useEffect(() => {
      if (!waiting) {
        return;
      }
      let mounted = true;
      const settle = (next: State<P>) => mounted && setState(next);
      void fetch().then(
        (component) => settle({ component }),
        (error: unknown) => settle({ error }),
      );
      return () => {
        mounted = false;
      };
    }, [waiting]);
    if ('error' in state) {
      // Lo recoge el límite de errores de la pantalla, que ofrece volver a intentarlo.
      throw state.error;
    }
    const Shown = state.component ?? Waiting;
    return Shown ? createElement(Shown, props) : null;
  };
  Piece.preload = () =>
    fetch().then(
      () => undefined,
      () => undefined,
    );
  return Piece;
}
