/** Con qué se está manejando: lo usa el CSS para no enmarcar lo que se abrió con el ratón o el dedo. */
import { useEffect } from 'react';

export function useInputMode() {
  useEffect(() => {
    const root = document.documentElement;
    const pointer = () => {
      root.dataset['input'] = 'pointer';
    };
    const keyboard = () => {
      root.dataset['input'] = 'keyboard';
    };
    document.addEventListener('pointerdown', pointer, true);
    document.addEventListener('keydown', keyboard, true);
    return () => {
      document.removeEventListener('pointerdown', pointer, true);
      document.removeEventListener('keydown', keyboard, true);
    };
  }, []);
}
