/** Los colores de un tema, como en `tokens.css` (sin `--color-`) y en el núcleo. */
export const THEME_TOKENS = [
  'surface',
  'surface-raised',
  'hover',
  'selected',
  'border',
  'border-strong',
  'text',
  'text-strong',
  'text-muted',
  'accent',
  'on-accent',
  'danger',
  'warning',
  'success',
  'info',
  'nav',
  'orbit',
  'danger-soft',
  'warning-soft',
  'success-soft',
  'info-soft',
  'accent-soft',
] as const;

export const BUILT_IN_THEMES = ['hades', 'light', 'dark', 'system'] as const;
