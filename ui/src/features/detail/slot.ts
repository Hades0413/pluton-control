/** El hueco del armazón donde se dibuja el panel: al lado del contenido, fuera de su desplazamiento. */
import { createContext, use } from 'react';

export const DetailSlotContext = createContext<HTMLElement | null>(null);

export const useDetailSlot = () => use(DetailSlotContext);
