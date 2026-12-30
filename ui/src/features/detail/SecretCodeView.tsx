/**
 * El fragmento del archivo donde está un secreto. Llega de Rust ya tapado y aquí solo se pinta, como texto.
 */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { SecretCode } from '../../bindings/SecretCode';
import { Age } from '../../components/Age';
import { Button } from '../../components/Button';
import { useTransport } from '../../transport/transport';
import styles from './Detail.module.css';
import { Loaded } from './parts';
import { useDetailQuery } from './remote';

type Shown = Extract<SecretCode, { state: 'shown' }>;

function Lines({ path, lines }: { path: string; lines: Shown['lines'] }) {
  const { t } = useTranslation();
  return (
    <div
      className={styles['code']}
      role="region"
      aria-label={t('detail.secret.code.label', { path })}
      // Para desplazarlo con las flechas.
      tabIndex={0}
    >
      <ol>
        {lines.map((line) => (
          <li key={line.number} data-flagged={line.flagged || undefined}>
            <span className={styles['lineNumber']}>{line.number}</span>
            {/* Una marca además del color. */}
            <span className={styles['lineMark']} aria-hidden="true">
              {line.flagged ? '▶' : ' '}
            </span>
            {line.flagged && (
              <span className="visually-hidden">{t('detail.secret.code.flagged')}</span>
            )}
            <code>{line.text}</code>
          </li>
        ))}
      </ol>
    </div>
  );
}

export function SecretCodeView({
  repoId,
  number,
  location,
}: {
  repoId: string;
  number: number;
  location: number;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const [expand, setExpand] = useState(0);
  const query = useDetailQuery(
    'secretCode',
    repoId,
    number,
    () => transport.secretCode(repoId, number, location, expand),
    [location, expand],
  );
  return (
    <Loaded query={query} kind="secretCode">
      {(code) =>
        code.state === 'withheld' ? (
          <p className={styles['note']}>{t(`detail.secret.code.why.${code.reason}`)}</p>
        ) : (
          <div className={styles['snippet']}>
            {(code.title ?? code.author ?? code.committedAt) !== null && (
              <p className={styles['muted']}>
                {code.title
                  ? t('detail.secret.code.commitTitled', { title: code.title })
                  : t('detail.secret.code.commit')}
                {code.author && `, ${t('detail.secret.code.by', { author: code.author })}`}
                {code.committedAt !== null && (
                  <>
                    , <Age at={code.committedAt} />
                  </>
                )}
              </p>
            )}
            <Lines path={code.path} lines={code.lines} />
            {/* Sin `disabled`: el botón perdería el foco mientras llega el tramo. */}
            {code.moreLines && (
              <Button
                aria-busy={query.isFetching}
                onClick={() => {
                  if (!query.isFetching) {
                    setExpand((more) => more + 1);
                  }
                }}
              >
                {t('detail.secret.code.more')}
              </Button>
            )}
          </div>
        )
      }
    </Loaded>
  );
}
