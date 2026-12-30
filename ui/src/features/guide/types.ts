import type { TFunction } from 'i18next';
import type { Route } from '../../app/router';
import type { GlyphName, Tone } from '../../components/Icon';

/** Un ejemplo visual: el mismo icono y la misma etiqueta que se ven en la aplicación, y qué significa. */
export interface Sample {
  label: string;
  text: string;
  glyph?: GlyphName;
  /** Sin `glyph`, la marca de estado de la aplicación; con él, solo su color. */
  tone?: Tone;
}

export type Block =
  | string
  | { heading: string }
  | { list: readonly string[] }
  | { steps: readonly string[] }
  | { samples: readonly Sample[] }
  | { words: readonly (readonly [string, string])[] }
  | { keys: readonly (readonly [readonly string[], string])[] }
  /** Un enlace «Ir a …»; `settings` lleva a una sección concreta de Ajustes. */
  | { go: Route; settings?: string; label?: string };

export interface GuideSection {
  id: GuideId;
  title: string;
  blocks: readonly Block[];
}

export const GUIDE_IDS = [
  'start',
  'today',
  'repos',
  'git',
  'ci',
  'pulls',
  'calendar',
  'trends',
  'assistant',
  'pc',
  'settings',
  'how',
  'privacy',
  'keys',
  'words',
  'trouble',
] as const;
export type GuideId = (typeof GUIDE_IDS)[number];

export interface GuideChrome {
  search: string;
  index: string;
  jump: string;
  count: (shown: number) => string;
  none: string;
  reset: string;
  goTo: (name: string) => string;
}

export interface GuideContent {
  chrome: GuideChrome;
  default: (t: TFunction) => GuideSection[];
}
