/** «Tendencias», los temas propios y «Mi PC». Forman parte de `Transport`. */
import type { PcReport } from '../bindings/PcReport';
import type { ThemeCatalog } from '../bindings/ThemeCatalog';
import type { ThemeColors } from '../bindings/ThemeColors';
import type { ThemeSaved } from '../bindings/ThemeSaved';
import type { Trends } from '../bindings/Trends';

export interface ExtrasTransport {
  trends(): Promise<Trends>;
  themes(): Promise<ThemeCatalog>;
  /** Solo se guarda si el tema vale; si no, devuelve por qué. */
  importTheme(fileName: string, text: string): Promise<ThemeSaved>;
  exportTheme(theme: ThemeColors): Promise<ThemeSaved>;
  /** Apagado o con la ventana oculta, el núcleo no mira nada del equipo. */
  pc(): Promise<PcReport>;
}
