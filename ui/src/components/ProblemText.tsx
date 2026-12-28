import { useTranslation } from 'react-i18next';
import type { ConfigProblem } from '../bindings/ConfigProblem';

/** «labels.toml, línea 3: clave desconocida (exlude)». */
export function ProblemText({ problem }: { problem: ConfigProblem }) {
  const { t } = useTranslation();
  const file = problem.file === 'labels' ? 'labels.toml' : 'config.toml';
  const where = problem.line === null ? file : t('config.line', { file, line: problem.line });
  const what = t(`config.problem.${problem.kind}`);
  return (
    <span>
      {problem.key === null
        ? t('config.entry', { where, what })
        : t('config.entryKey', { where, what, key: problem.key })}
    </span>
  );
}
