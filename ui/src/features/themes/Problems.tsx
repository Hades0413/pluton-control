/** Qué le falta a un tema, en palabras. */
import { useTranslation } from 'react-i18next';
import type { ThemeProblem } from '../../bindings/ThemeProblem';
import styles from './Themes.module.css';

export function Problems({ problems }: { problems: readonly ThemeProblem[] }) {
  const { t, i18n } = useTranslation();
  const ratio = new Intl.NumberFormat(i18n.language, {
    minimumFractionDigits: 1,
    maximumFractionDigits: 2,
  });
  const describe = (problem: ThemeProblem) => {
    switch (problem.kind) {
      case 'contrast':
        return t('themes.problem.contrast', {
          foreground: problem.foreground,
          background: problem.background,
          ratio: ratio.format(problem.ratio / 100),
          required: ratio.format(problem.required / 100),
        });
      case 'syntax':
        return problem.line === null
          ? t('themes.problem.syntax')
          : t('themes.problem.syntaxLine', { line: problem.line });
      case 'unknownKey':
      case 'missingColor':
      case 'badColor':
        return t(`themes.problem.${problem.kind}`, { key: problem.key });
      default:
        return t(`themes.problem.${problem.kind}`);
    }
  };
  return (
    <ul className={styles['problems']}>
      {problems.map((problem, index) => (
        // La lista no cambia de orden mientras se ve.
        <li key={index}>{describe(problem)}</li>
      ))}
    </ul>
  );
}
