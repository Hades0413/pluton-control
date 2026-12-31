/** Dos commits, o uno con la carpeta: el mismo árbol y la misma lista de archivos que el visor de un commit. */
import { keepPreviousData, useQuery } from '@tanstack/react-query';
import { useEffect, useRef, useState, type KeyboardEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../../app/session';
import { Button } from '../../../components/Button';
import { Checkbox } from '../../../components/Checkbox';
import { Loading } from '../../../components/States';
import { errorCode, useTransport } from '../../../transport/transport';
import viewer from '../../diff/ChangesViewer.module.css';
import { Files } from '../../diff/Files';
import { IGNORE_SPACES } from '../../diff/spaces';
import { useGit } from '../context';
import { GitIcon } from '../GitIcon';
import { GitError } from '../Problem';
import styles from './Tools.module.css';

/** Por debajo de este ancho (en rem) el árbol pasa a un desplegable. */
const NARROW = 52;

/** Si la zona (no la ventana) es estrecha. */
function useNarrowBox() {
  const box = useRef<HTMLElement>(null);
  const [narrow, setNarrow] = useState(false);
  useEffect(() => {
    const element = box.current!;
    const measure = () => {
      const rem = Number.parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
      setNarrow(element.clientWidth > 0 && element.clientWidth < NARROW * rem);
    };
    measure();
    if (typeof ResizeObserver !== 'function') {
      return;
    }
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  return [box, narrow] as const;
}

export function CompareView({
  from,
  to,
  title: heading,
  onClose,
}: {
  from: string;
  to: string | null;
  /** En vez de «de → a»: por ejemplo, «3 commits seguidos». */
  title?: string | undefined;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const { state } = useGit();
  const { id } = state.repo;
  const title = useRef<HTMLHeadingElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const [box, narrow] = useNarrowBox();
  const [ignore, setIgnore] = useSessionState(IGNORE_SPACES, false);
  const query = useQuery({
    // Con la carpeta de por medio, lo de antes puede haber cambiado.
    queryKey: ['git', 'compare', id, from, to, state.head, ignore],
    queryFn: () => transport.compareCommits(id, from, to, !ignore),
    staleTime: to === null ? 0 : 60_000,
    gcTime: 0,
    // Al marcar la casilla no se vacía la vista; de otra comparación, nada.
    placeholderData: (previous, before) =>
      before?.queryKey[3] === from && before.queryKey[4] === to
        ? keepPreviousData(previous)
        : undefined,
  });
  useEffect(() => {
    title.current?.focus();
  }, [from, to]);
  const names = { from: from.slice(0, 7), to: to?.slice(0, 7) ?? t('git.compare.folder') };
  const compare = query.data;
  const sum = (of: 'additions' | 'deletions') =>
    compare?.files.reduce((total, file) => total + file[of], 0) ?? 0;
  const find = (event: KeyboardEvent) => {
    if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === 'f') {
      event.preventDefault();
      event.stopPropagation();
      search.current?.focus();
      search.current?.select();
    }
  };
  const spaces = (
    <Checkbox label={t('viewer.ignoreSpaces')} checked={ignore} onChange={setIgnore} />
  );
  return (
    <section
      ref={box}
      className={styles['view']}
      aria-label={t('git.compare.label', names)}
      onKeyDown={find}
    >
      <div className={styles['head']}>
        <Button onClick={onClose}>
          <GitIcon name="back" />
          {t('git.file.back')}
        </Button>
        <h2 ref={title} tabIndex={-1}>
          {heading ?? t('git.compare.title', names)}
        </h2>
        {compare && to !== null && (
          <p className={styles['muted']}>
            {t('git.compare.ahead', { count: compare.ahead, sha: names.to })}{' '}
            {t('git.compare.behind', { count: compare.behind, sha: names.from })}
          </p>
        )}
      </div>
      <div className={viewer['viewer']} data-scroller={narrow ? '' : undefined}>
        {query.isError && (
          <GitError code={errorCode(query.error)} onRetry={() => void query.refetch()} />
        )}
        {query.isPending && <Loading />}
        {compare && (
          <>
            {compare.files.length === 0 && <p>{t('git.compare.same')}</p>}
            <Files
              key={`${from}.${to}`}
              changes={{
                title: '',
                body: '',
                author: null,
                date: null,
                sha: null,
                parents: [],
                files: compare.files,
                additions: sum('additions'),
                deletions: sum('deletions'),
                verified: null,
                url: null,
                moreFiles: compare.moreFiles,
                local: true,
              }}
              narrow={narrow}
              searchRef={search}
              extra={spaces}
              quiet
            />
          </>
        )}
      </div>
    </section>
  );
}
