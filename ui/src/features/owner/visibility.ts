/**
 * Ocultar una cuenta entera («no me muestres esa organización»). **Pendiente de conectar**: hasta que alguien ponga un
 * `OwnerVisibility` en el contexto, Ajustes no enseña ningún control y no se oculta nada. Quien lo conecte guarda la
 * elección en el núcleo (nunca en el almacenamiento de la ventana).
 */
import { createContext } from 'react';

export interface OwnerVisibility {
  /** Identificadores de las cuentas ocultas. */
  hidden: ReadonlySet<string>;
  setHidden: (accountId: string, hidden: boolean) => Promise<void>;
}

export const OwnerVisibilityContext = createContext<OwnerVisibility | null>(null);
