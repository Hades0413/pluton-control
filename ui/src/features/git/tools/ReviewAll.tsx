/** El resultado de revisar todos: qué repositorio mirar primero, y un botón que lleva a su revisión. */
import { useTranslation } from 'react-i18next';
import { Badge } from '../../../components/Badge';
import { CopyButton } from '../../../components/CopyButton';
import { Button } from '../../../components/Button';
import styles from './ReviewAll.module.css';
import { byUrgency, type ReviewRun, type Reviewed } from './reviewAll';

const clean = ({ critical, high, other, partial, failed }: Reviewed) =>
  critical + high + other === 0 && !partial && failed === null;

export function ReviewAll({
  run,
  onStop,
  onClose,
  onOpen,
}: {
  run: ReviewRun;
  onStop: () => void;
  onClose: () => void;
  onOpen: (id: string) => void;
}) {
  const { t } = useTranslation();
  const { current, results, stopped } = run;
  const shown = results.filter((each) => !clean(each)).sort(byUrgency);
  const good = results.length - shown.length;
  /** Solo nombres y números: se puede pegar en cualquier sitio. */
  const summary = () => {
    const lines = [...results].sort(byUrgency).map((each) => {
      const said =
        each.failed !== null
          ? [t('git.reviewAll.failed')]
          : [
              each.critical > 0 && t('git.reviewAll.critical', { count: each.critical }),
              each.high > 0 && t('git.reviewAll.high', { count: each.high }),
              each.other > 0 && t('git.reviewAll.other', { count: each.other }),
              each.partial && t('git.reviewAll.partial'),
            ].filter(Boolean);
      return `- ${each.name}: ${said.join(', ') || t('git.reviewAll.nothing')}`;
    });
    const notes = [stopped && t('git.reviewAll.halfway'), t('git.reviewAll.limits')];
    return [...lines, '', ...notes.filter(Boolean)].join('\n');
  };
  return (
    <section className={styles['panel']} aria-label={t('git.reviewAll.title')}>
      <div className={styles['head']}>
        <h2>{t('git.reviewAll.title')}</h2>
        <p role="status">
          {current
            ? t('git.reviewAll.looking', { ...current })
            : t('git.reviewAll.done', { count: results.length })}
          {stopped && ` ${t('git.group.stopped')}`}
        </p>
        {!current && results.length > 0 && (
          <CopyButton text={summary()} label={t('git.reviewAll.copy')} />
        )}
        <Button onClick={current ? onStop : onClose}>
          {t(current ? 'git.group.cancel' : 'git.reviewAll.close')}
        </Button>
      </div>
      {current && (
        <progress
          className={styles['bar']}
          aria-label={t('git.reviewAll.title')}
          value={current.index - 1}
          max={current.total}
        />
      )}
      {shown.length > 0 && (
        <ul className={styles['list']}>
          {shown.map((each) => (
            <li key={each.id}>
              <button type="button" className={styles['name']} onClick={() => onOpen(each.id)}>
                {each.name}
              </button>
              <span className={styles['counts']}>
                {each.failed !== null ? (
                  <Badge tone="warning">{t('git.reviewAll.failed')}</Badge>
                ) : (
                  <>
                    {each.critical > 0 && (
                      <Badge tone="danger">
                        {t('git.reviewAll.critical', { count: each.critical })}
                      </Badge>
                    )}
                    {each.high > 0 && (
                      <Badge tone="warning">{t('git.reviewAll.high', { count: each.high })}</Badge>
                    )}
                    {each.other > 0 && (
                      <span className={styles['muted']}>
                        {t('git.reviewAll.other', { count: each.other })}
                      </span>
                    )}
                    {each.partial && (
                      <span className={styles['muted']}>{t('git.reviewAll.partial')}</span>
                    )}
                  </>
                )}
              </span>
            </li>
          ))}
        </ul>
      )}
      {good > 0 && <p className={styles['muted']}>{t('git.reviewAll.clean', { count: good })}</p>}
      {!current && <p className={styles['muted']}>{t('git.reviewAll.limits')}</p>}
    </section>
  );
}
