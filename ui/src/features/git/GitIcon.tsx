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
} as const;

export type GitIconName = keyof typeof PATHS;

export function GitIcon({ name }: { name: GitIconName }) {
  return (
    <svg className={styles['glyph']} viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      <path d={PATHS[name]} />
    </svg>
  );
}
