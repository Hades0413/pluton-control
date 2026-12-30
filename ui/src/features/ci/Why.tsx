/** Dónde y por qué falló: el diagnóstico del flujo o los avisos de GitHub, con su archivo y su línea. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { Annotation } from '../../bindings/Annotation';
import type { Diagnosis } from '../../bindings/Diagnosis';
import { Badge, type Tone } from '../../components/Badge';
import { DisclosureButton } from '../../components/Disclosure';
import { Plain, Section } from '../detail/parts';
import styles from './RunDetail.module.css';

const SHOWN = 5;
const TONES: Record<Annotation['level'], Tone> = {
  failure: 'danger',
  warning: 'warning',
  notice: 'neutral',
};
const ORDER: Annotation['level'][] = ['failure', 'warning', 'notice'];

function Place({ path, line }: { path: string | null; line: number | null }) {
  const { t } = useTranslation();
  if (path === null) {
    return null;
  }
  return (
    <span className={styles['mono']}>{line === null ? path : t('ci.place', { path, line })}</span>
  );
}

export function FailureCause({
  diagnosis,
  annotations,
  available,
  failed,
  jobs,
}: {
  diagnosis: Diagnosis | null;
  annotations: readonly Annotation[];
  available: boolean;
  failed: boolean;
  jobs: ReadonlyMap<string, string>;
}) {
  const { t } = useTranslation();
  const [all, setAll] = useState(false);
  const ordered = [...annotations].sort((a, b) => ORDER.indexOf(a.level) - ORDER.indexOf(b.level));
  const shown = all ? ordered : ordered.slice(0, SHOWN);
  if (diagnosis?.kind === 'invalidWorkflow') {
    return (
      <Section title={t('ci.cause')}>
        <div className={styles['annotation']}>
          <Place path={diagnosis.path} line={diagnosis.line} />
          <Plain text={diagnosis.message} />
        </div>
      </Section>
    );
  }
  if (ordered.length === 0) {
    // Sin permiso se dice sin alarma, y solo si había algo que explicar.
    return failed && !available ? <p className={styles['muted']}>{t('ci.noAnnotations')}</p> : null;
  }
  return (
    <Section title={t('ci.cause')}>
      <ul className={styles['annotations']}>
        {shown.map((each, index) => (
          <li key={index} className={styles['annotation']}>
            <p className={styles['line']}>
              <Badge tone={TONES[each.level]}>{t(`ci.level.${each.level}`)}</Badge>
              <Place path={each.path} line={each.line} />
              <span className={styles['muted']}>{jobs.get(each.jobId)}</span>
            </p>
            <Plain text={each.message} />
          </li>
        ))}
      </ul>
      {ordered.length > SHOWN && (
        <DisclosureButton open={all} onClick={() => setAll(!all)}>
          {t('ci.allAnnotations', { count: ordered.length })}
        </DisclosureButton>
      )}
    </Section>
  );
}
