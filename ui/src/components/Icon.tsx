/**
 * Iconos propios de la aplicación, en una rejilla de 16×16 y un solo grosor de trazo. Van siempre junto a un texto:
 * son decorativos para los lectores de pantalla.
 */
import badge from './Badge.module.css';
import styles from './Icon.module.css';

export type Tone = 'ok' | 'warning' | 'danger' | 'running' | 'neutral';

const GLYPHS = {
  ok: 'M3 8.5l3.2 3.2L13 4.8',
  warning: 'M8 2.5l6 11H2zM8 6.5v3M8 11.4v.2',
  danger: 'M4 4l8 8M12 4l-8 8',
  running: 'M8 2.5a5.5 5.5 0 1 1-5.5 5.5M8 5v3.2l2.2 1.3',
  neutral: 'M3.5 8h9',
  critical: 'M5.3 1.8h5.4l3.5 3.5v5.4l-3.5 3.5H5.3l-3.5-3.5V5.3zM8 4.8v4M8 11v.2',
  today:
    'M8 4.8a3.2 3.2 0 1 0 0 6.4 3.2 3.2 0 0 0 0-6.4M8 1v1.5M8 13.5V15M1 8h1.5M13.5 8H15M3 3l1 1M12 12l1 1M3 13l1-1M12 4l1-1',
  repos: 'M3.5 13V3a1.5 1.5 0 0 1 1.5-1.5h7.5v10H5a1.5 1.5 0 0 0 0 3h7.5v-3M6 4.5h4',
  git: 'M8 1.500 14.500 8 8 14.500 1.500 8zM6.500 5.500v5M6.500 7.500c2.500 0 3.500.5 3.500 2',
  ci: 'M3.5 2a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.4M12.5 10.6a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.4M3.5 5.4v3A3.9 3.9 0 0 0 7.4 12.3h3.4M8.8 10l2.2 2.3-2.2 2.2',
  calendar: 'M2.5 3.5h11v10h-11zM2.5 6.5h11M5.5 2v3M10.5 2v3',
  pulls:
    'M4 2a1.7 1.7 0 1 0 0 3.4A1.7 1.7 0 0 0 4 2M4 10.6A1.7 1.7 0 1 0 4 14a1.7 1.7 0 0 0 0-3.4M4 5.4v5.2M12 10.6a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.4M12 10.6V6a2.5 2.5 0 0 0-2.500-2.500H8M9.800 1.700 8 3.500l1.800 1.800',
  guide:
    'M8 3.500C6.500 2.300 4.200 2.200 2 2.600v10c2.200-.4 4.500-.3 6 .9 1.500-1.200 3.800-1.300 6-.9v-10c-2.200-.4-4.500-.3-6 .9zM8 3.500v10',
  settings:
    'M2 4.5h6M12 4.5h2M2 11.5h2M8 11.5h6M10 2.7a1.8 1.8 0 1 0 0 3.6 1.8 1.8 0 0 0 0-3.6M6 9.7a1.8 1.8 0 1 0 0 3.6 1.8 1.8 0 0 0 0-3.6',
  trends: 'M2 2v12h12M4 11l3-4 2.5 2L13.5 4',
  pc: 'M2 3h12v8H2zM6 14h4M8 11v3',
  refresh: 'M13.5 8a5.5 5.5 0 1 1-1.7-4M13.5 1.5v3h-3',
  offline: 'M2 2l12 12M4.2 6.5A3.3 3.3 0 0 0 5 13h6M6.6 3.8A4.2 4.2 0 0 1 11.8 7a3 3 0 0 1 2 4.5',
  search: 'M7 2.5a4.5 4.5 0 1 0 0 9 4.5 4.5 0 0 0 0-9M10.3 10.3 14 14',
  key: 'M10.5 2a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7M8 8l-6 6M4 12l2 2',
  package: 'M8 1.5l6 3v7l-6 3-6-3v-7zM2 4.5l6 3 6-3M8 7.5v7',
  branch: 'M4.5 2v12M4.5 11c5 0 7-1.5 7-5M11.5 2a2 2 0 1 0 0 4 2 2 0 0 0 0-4',
  eyeOff:
    'M2 2l12 12M6 4a7 7 0 0 1 2-.3c4 0 6.5 4.3 6.5 4.3a11 11 0 0 1-2 2.4M4.2 5.2C2.5 6.400 1.500 8 1.500 8S4 12.3 8 12.3a6 6 0 0 0 2.300-.5',
  unknown: 'M5.8 5.800a2.300 2.300 0 1 1 3.3 2.100c-.8.400-1.1.900-1.1 1.800M8 12.400v.2',
  rocket:
    'M9 11.5 4.5 7C6 3.5 9.500 1.500 14 2c.5 4.500-1.500 8-5 9.500M4.500 7H2l2-3h3M9 11.500V14l3-2V9M3 11c-1 1-1 3-1 3s2 0 3-1',
  external: 'M6 3H3v10h10v-3M9 2.500h4.500V7M13 3 7.500 8.500',
  chevron: 'M4 6l4 4 4-4',
  assistant:
    'M2.5 3.5h11v7.5H8l-3.5 2.800V11h-2zM8 5.300l.6 1.400 1.4.600-1.400.600L8 9.300l-.6-1.400L6 7.300l1.400-.600z',
  token: 'M2 4h12v2.5a1.5 1.5 0 0 0 0 3V12H2V9.5a1.5 1.5 0 0 0 0-3zM10 4v1.5M10 7.3v1.4M10 10.5V12',
} as const;

export type GlyphName = keyof typeof GLYPHS;

export function Glyph({ name, large = false }: { name: GlyphName; large?: boolean }) {
  return (
    <svg
      className={large ? styles['large'] : styles['glyph']}
      viewBox="0 0 16 16"
      aria-hidden="true"
      focusable="false"
    >
      <path d={GLYPHS[name]} />
    </svg>
  );
}

/** El de un estado: una forma distinta por tono, para que no dependa del color. */
export function Icon({ tone }: { tone: Tone }) {
  return (
    <svg className={badge['icon']} viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      <path d={GLYPHS[tone]} />
    </svg>
  );
}

/** El planeta con su órbita y su luna, como el icono de la aplicación. */
export function Planet({ spinning = false }: { spinning?: boolean }) {
  return (
    <svg className={styles['planet']} viewBox="0 0 32 32" aria-hidden="true" focusable="false">
      <circle className={styles['body']} cx="15" cy="17" r="7.5" />
      <ellipse
        className={styles['ring']}
        cx="15"
        cy="17"
        rx="13.5"
        ry="4.8"
        transform="rotate(-18 15 17)"
      />
      <g className={spinning ? styles['spinning'] : undefined}>
        <circle className={styles['moon']} cx="26" cy="7" r="3" />
      </g>
    </svg>
  );
}
