/** Iconos propios de «Git local», en la misma rejilla que los demás; van en su trozo y siempre junto a un texto. */
import styles from '../../components/Icon.module.css';

const PATHS = {
  fetch: 'M8 2v7M5 6.5l3 3 3-3M3 13.5h10',
  pull: 'M8 2v9.500M4.500 8 8 11.500 11.500 8M3 14h10',
  push: 'M8 14V4.500M4.500 8 8 4.500 11.500 8M3 2h10',
  branch: 'M4.500 2v12M4.500 11c5 0 7-1.500 7-5M11.500 2a2 2 0 1 0 0 4 2 2 0 0 0 0-4',
  stash: 'M2 9.500h3.500l1 2h3l1-2H14M2 9.500 3.500 3h9L14 9.500V13H2z',
  undo: 'M6 3 2.500 6.500 6 10M2.500 6.500H9a4 4 0 0 1 0 8H7',
  folder: 'M2 3.500h4l1.500 1.500H14v7.500H2z',
  more: 'M3.500 8h.010M8 8h.010M12.500 8h.010',
  back: 'M10 3 5 8l5 5',
  plus: 'M8 3v10M3 8h10',
  tag: 'M2 2h5.500L14 8.500 8.500 14 2 7.500zM5 5v.200',
  columns: 'M2 3h12v10H2zM6 3v10M10 3v10',
  shield:
    'M8 1.500 13.500 3.500V8c0 3.200-2.300 5.300-5.500 6.500C4.800 13.300 2.500 11.200 2.500 8V3.500z',
  redo: 'M10 3l3.500 3.500L10 10M13.500 6.500H7a4 4 0 0 0 0 8h2',
  eye: 'M1.500 8S4 3.500 8 3.500 14.500 8 14.500 8 12 12.500 8 12.500 1.500 8 1.500 8M8 6.500a1.500 1.500 0 1 0 0 3 1.500 1.500 0 0 0 0-3',
  eyeOff:
    'M1.500 8S4 3.500 8 3.500 14.500 8 14.500 8 12 12.500 8 12.500 1.500 8 1.500 8M2.500 13.500l11-11',
  // El papel de cada repositorio dentro de su grupo.
  backend: 'M2.500 3h11v4h-11zM2.500 9h11v4h-11zM5 5v.010M5 11v.010',
  frontend: 'M2 3h12v10H2zM2 6h12M4 4.500v.010',
  mobile: 'M5 1.500h6v13H5zM7.500 12h1',
  desktop: 'M2 2.500h12v8.500H2zM5.500 14h5M8 11v3',
  admin: 'M2 5h7M12 5h2M10.500 3.500v3M2 11h2M7 11h7M5.500 9.500v3',
  data: 'M3 4c0-2.500 10-2.500 10 0s-10 2.500-10 0v8c0 2.500 10 2.500 10 0V4M3 8c0 2.500 10 2.500 10 0',
  infra: 'M8 1.500 13.500 4.500v7L8 14.500 2.500 11.500v-7zM2.500 4.500 8 7.500l5.500-3M8 7.500v7',
  docs: 'M3.500 1.500h6l3 3v10h-9zM5.500 7h5M5.500 9.500h5M5.500 12h3',
  other: 'M3 2.500h10v11H3zM6 2.500v11',
  // El estado de una rama.
  gone: 'M4.500 12.500h6.500a3 3 0 0 0 .500-5.950A4 4 0 0 0 5 5.500M4.500 12.500a3 3 0 0 1-.700-5.900M2 2l12 12',
  local:
    'M4.500 12.500h7a3 3 0 0 0 .200-6A4 4 0 0 0 4 6.700a3 3 0 0 0 .500 5.800M8 11V7.500M6.500 9 8 7.500 9.500 9',
  merged:
    'M4 2a2 2 0 1 0 0 4 2 2 0 0 0 0-4M4 6v8M12 9a2 2 0 1 0 0 4 2 2 0 0 0 0-4M10 11C6 11 4 9 4 6',
  request:
    'M4 2a2 2 0 1 0 0 4 2 2 0 0 0 0-4M4 6v8M12 10a2 2 0 1 0 0 4 2 2 0 0 0 0-4M12 10V6L8.500 3.500M11 2.500 8.500 3.500 9.500 6',
  check: 'M2.500 8.500 6.500 12.500 13.500 4',
  chevron: 'M5 3.500 10 8l-5 4.500',
} as const;

export type GitIconName = keyof typeof PATHS;

export function GitIcon({ name }: { name: GitIconName }) {
  return (
    <svg className={styles['glyph']} viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      <path d={PATHS[name]} />
    </svg>
  );
}
