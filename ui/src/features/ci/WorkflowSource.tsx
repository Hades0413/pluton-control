/** El archivo del flujo, plegado: se pide al abrirlo. La línea del error va marcada y con su mensaje al lado. */
import { useId, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { DisclosureButton } from '../../components/Disclosure';
import { OpenLink } from '../../components/OpenLink';
import { Select } from '../../components/Select';
import { ErrorState, Loading } from '../../components/States';
import { errorCode } from '../../transport/transport';
import { useWorkflowFile } from './queries';
import styles from './RunDetail.module.css';

function Source({
  repoId,
  runId,
  message,
}: {
  repoId: string;
  runId: string;
  message: string | null;
}) {
  const { t } = useTranslation();
  const [path, setPath] = useState<string | null>(null);
  const query = useWorkflowFile(repoId, runId, path);
  if (query.isError) {
    return <ErrorState code={errorCode(query.error)} onRetry={() => void query.refetch()} />;
  }
  if (!query.data) {
    return <Loading />;
  }
  const file = query.data;
  return (
    <>
      {file.paths.length > 1 && (
        <Select
          label={t('ci.file.choose')}
          value={file.path}
          options={file.paths.map((each) => [each, each] as const)}
          onChange={setPath}
        />
      )}
      <p className={styles['mono']}>{file.path}</p>
      {file.withheld ? (
        <p>{t(`ci.file.why.${file.withheld}`)}</p>
      ) : (
        <ol
          className={styles['source']}
          tabIndex={0}
          aria-label={t('ci.file.label', { path: file.path })}
        >
          {file.lines.map((line) => {
            // El error es de la ruta del flujo, la primera; no de los que llama.
            const wrong = line.number === file.diagnosisLine && file.path === file.paths[0];
            return (
              <li key={line.number} data-error={wrong || undefined}>
                <span className={styles['number']} aria-hidden="true">
                  {line.number}
                </span>
                <code>{line.text}</code>
                {wrong && (
                  <strong className={styles['note']}>
                    {t('ci.file.errorHere', { message: message ?? '' })}
                  </strong>
                )}
              </li>
            );
          })}
        </ol>
      )}
      <div>
        <OpenLink url={file.url} subject={file.path} />
      </div>
    </>
  );
}

export function WorkflowSource(props: { repoId: string; runId: string; message: string | null }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const id = useId();
  return (
    <div className={styles['fold']}>
      <DisclosureButton
        open={open}
        aria-controls={open ? id : undefined}
        onClick={() => setOpen(!open)}
      >
        {t('ci.file.title')}
      </DisclosureButton>
      {open && (
        <div id={id} className={styles['fold']}>
          <Source {...props} />
        </div>
      )}
    </div>
  );
}
