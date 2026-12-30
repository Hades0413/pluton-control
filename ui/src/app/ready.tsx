/**
 * Piezas en su propio archivo que, si ya han llegado, se pintan en el acto. Con `lazy` a secas React enseña siempre el
 * hueco y espera unos 300 ms entre una pieza y la siguiente, aunque estén descargadas.
 */
import { createElement, lazy, useState, type ComponentType, type JSX } from 'react';

export interface Ready<P> {
  (props: P): JSX.Element;
  /** Se puede llamar las veces que haga falta. Si falla no pasa nada: se vuelve a pedir al pintarla. */
  preload: () => Promise<void>;
}

export function ready<P extends object>(load: () => Promise<ComponentType<P>>): Ready<P> {
  let arrived: ComponentType<P> | null = null;
  const fetch = async () => (arrived ??= await load());
  const Later = lazy(async () => ({ default: await fetch() })) as unknown as ComponentType<P>;
  const Piece = (props: P) => {
    // El compilador de React sacaría la función de abajo fuera de `ready`, donde `arrived` no existe.
    'use no memo';
    // Se elige al montarla: cambiar después la volvería a montar y perdería su estado.
    const [chosen] = useState(() => ({ component: arrived ?? Later }));
    return createElement(chosen.component, props);
  };
  Piece.preload = () =>
    fetch().then(
      () => undefined,
      () => undefined,
    );
  return Piece;
}
