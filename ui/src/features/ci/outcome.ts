/** Qué ha pasado, en una frase. No se inventan motivos: sale del diagnóstico o de los trabajos. */
import type { TFunction } from 'i18next';
import type { RunDetail } from '../../bindings/RunDetail';
import { runTone } from './status';

/** El detalle llega en dos envíos: el primero, solo con los trabajos. */
export const stillReading = ({ info, finished }: Pick<RunDetail, 'info' | 'finished'>) =>
  info === null && !finished;

export function describeOutcome(
  {
    run,
    jobs,
    diagnosis,
    info,
  }: Pick<RunDetail, 'run' | 'jobs' | 'diagnosis' | 'info' | 'finished'>,
  t: TFunction,
): { what: string; todo?: string } {
  if (diagnosis?.kind === 'invalidWorkflow') {
    return {
      what:
        diagnosis.line === null
          ? t('ci.outcome.invalid')
          : t('ci.outcome.invalidAt', { line: diagnosis.line }),
      todo: t('ci.outcome.invalidTodo'),
    };
  }
  if (diagnosis?.kind === 'neverStarted') {
    return { what: t('ci.outcome.neverStarted'), todo: t('ci.outcome.neverStartedTodo') };
  }
  const { status } = run;
  if (status.state !== 'completed') {
    return { what: t(`ci.outcome.${status.state}`) };
  }
  if (runTone(status) !== 'danger') {
    return { what: t(`ci.outcome.${status.conclusion}`) };
  }
  const failed = jobs.filter(
    (job) => job.status.state === 'completed' && runTone(job.status) === 'danger',
  );
  const [first] = failed;
  if (!first) {
    // Sin el resto de los datos no se afirma nada sobre por qué no hay trabajos.
    return { what: t(info === null ? 'ci.outcome.failure' : 'ci.outcome.noDetail') };
  }
  const step = first.steps.find(
    (each) => each.status.state === 'completed' && runTone(each.status) === 'danger',
  );
  const where = step
    ? t('ci.outcome.failedAt', { job: first.name, step: step.name })
    : t('ci.outcome.failedJob', { job: first.name });
  return {
    what:
      failed.length > 1 ? `${where} ${t('ci.outcome.more', { count: failed.length - 1 })}` : where,
  };
}
