/** Un commit o un PR entero, a casi toda la ventana: cabecera, árbol de archivos y todas sus diferencias. */
import { useQuery } from '@tanstack/react-query';
import { use, useEffect, useRef, useState, type KeyboardEvent } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { Button } from '../../components/Button';
import { Dialog } from '../../components/Dialog';
import { OpenLink } from '../../components/OpenLink';
import { ErrorState, Loading } from '../../components/States';
import { errorCode, useTransport } from '../../transport/transport';
import { GitContext } from '../git/context';
import styles from './ChangesViewer.module.css';
import { Copy } from './Copy';
import { Files } from './Files';
import type { ChangesViewerProps, ViewerChanges, ViewerLoad } from './viewer';

/** Por debajo de este ancho (en rem) el árbol pasa a un desplegable y hay una sola columna. */
const NARROW = 60;
/** Un mensaje más largo que esto llega plegado. */
const LONG_LINES = 4;
const LONG_TEXT = 280;

function useNarrow() {
  const [narrow, setNarrow] = useState(() => isNarrow(window.innerWidth));
  useEffect(() => {
    const measure = () => setNarrow(isNarrow(window.innerWidth));
    window.addEventListener('resize', measure);
    return () => window.removeEventListener('resize', measure);
  }, []);
  return narrow;
}

function isNarrow(width: number) {
  const rem = Number.parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
  return width < NARROW * rem;
}

function Message({ changes }: { changes: ViewerChanges }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const body = changes.body.trim();
  if (!body) {
    return null;
  }
  const long = body.split('\n').length > LONG_LINES || body.length > LONG_TEXT;
  return (
    <div className={styles['message']}>
      <p data-folded={long && !open ? '' : undefined} tabIndex={open ? 0 : undefined}>
        {body}
      </p>
      {long && (
        <button type="button" aria-expanded={open} onClick={() => setOpen(!open)}>
          {t(open ? 'viewer.lessMessage' : 'viewer.moreMessage')}
        </button>
      )}
      {changes.bodyTruncated && <p className={styles['muted']}>{t('detail.truncated')}</p>}
    </div>
  );
}

function Meta({
  changes,
  onParent,
}: {
  changes: ViewerChanges;
  /** Sin él, los padres solo se leen. */
  onParent: ((sha: string) => void) | undefined;
}) {
  const { t } = useTranslation();
  const { sha, author, date, verified, parents } = changes;
  return (
    <div className={styles['meta']}>
      <span className={styles['author']}>{author ?? t('detail.unknown')}</span>
      {date !== null && <Age at={date} />}
      {sha && (
        <span className={styles['pair']}>
          <code>{sha.slice(0, 7)}</code>
          <Copy text={sha} label={t('viewer.copySha')} />
        </span>
      )}
      {verified !== null && (
        <Badge tone={verified ? 'ok' : 'neutral'}>
          {t(verified ? 'ci.graph.verified' : 'ci.graph.unverified')}
        </Badge>
      )}
      {parents.length > 0 && (
        <span className={styles['pair']}>
          <span>{t('viewer.parents', { count: parents.length })}</span>
          {parents.map((parent) =>
            onParent ? (
              <button
                key={parent}
                type="button"
                className={styles['parent']}
                aria-label={t('viewer.openParent', { sha: parent.slice(0, 7) })}
                onClick={() => onParent(parent)}
              >
                <code>{parent.slice(0, 7)}</code>
              </button>
            ) : (
              <code key={parent}>{parent.slice(0, 7)}</code>
            ),
          )}
        </span>
      )}
    </div>
  );
}

/** Ctrl+F busca dentro del visor y no sale de él. */
function useShortcuts(step: (delta: 1 | -1) => void) {
  const search = useRef<HTMLInputElement>(null);
  const onKeyDown = (event: KeyboardEvent) => {
    const combined = event.ctrlKey || event.metaKey;
    if (combined && !event.altKey && event.key.toLowerCase() === 'f') {
      event.preventDefault();
      event.stopPropagation();
      search.current?.focus();
      search.current?.select();
      return;
    }
    const typing = event.target instanceof HTMLInputElement && event.target.type !== 'checkbox';
    // `[` y `]` se escriben con AltGr en el teclado español: no se miran los modificadores.
    if (!typing && (event.key === '[' || event.key === ']')) {
      event.preventDefault();
      step(event.key === '[' ? -1 : 1);
    }
    // Nada de lo de aquí llega a los atajos de la pantalla de debajo.
    event.stopPropagation();
  };
  return { search, onKeyDown };
}

interface FrameProps {
  onClose: () => void;
  changes: ViewerChanges | undefined;
  failure?: { error: unknown; retry: () => void } | undefined;
  /** Volver atrás y pasar al anterior o siguiente. */
  nav?: {
    back: (() => void) | undefined;
    index: number;
    total: number;
    step: (delta: 1 | -1) => void;
    parent: (sha: string) => void;
    sha: string;
  };
}

/** De dónde salen las imágenes: de quien abre el visor o, en un commit de «Git local», del repositorio abierto. */
function useImages(changes: ViewerChanges | undefined) {
  const transport = useTransport();
  const repo = use(GitContext)?.state.repo.id;
  const { images, local, sha } = changes ?? {};
  if (images) {
    return images;
  }
  return local && sha && repo !== undefined
    ? (path: string, previous: string | null) =>
        transport.localImages(repo, { kind: 'commit', sha }, path, previous)
    : undefined;
}

function Frame({ onClose, changes, failure, nav }: FrameProps) {
  const { t } = useTranslation();
  const narrow = useNarrow();
  const images = useImages(changes);
  const listed = nav !== undefined && nav.index >= 0 && nav.total > 1;
  const { search, onKeyDown } = useShortcuts((delta) => {
    if (listed) {
      nav.step(delta);
    }
  });
  const root = useRef<HTMLDivElement>(null);
  // Si el botón que se pulsó ya no está, el foco vuelve al título y no se sale del visor.
  useEffect(() => {
    const dialog = root.current?.closest('dialog');
    if (dialog && !dialog.contains(document.activeElement)) {
      dialog.querySelector<HTMLElement>('h2')?.focus();
    }
  });

  // Volver, anterior y siguiente, y GitHub. En estrecho van bajo el título: arriba solo cabe cerrar.
  const tools = (
    <>
      {nav?.back && <Button onClick={nav.back}>{t('viewer.back')}</Button>}
      {listed && (
        <span className={styles['pair']}>
          <Button
            aria-label={t('viewer.previous')}
            aria-disabled={nav.index <= 0 || undefined}
            onClick={() => nav.step(-1)}
          >
            <span aria-hidden="true">‹</span>
          </Button>
          <span className={styles['position']} role="status">
            {t('viewer.position', { at: nav.index + 1, total: nav.total })}
          </span>
          <Button
            aria-label={t('viewer.next')}
            aria-disabled={nav.index >= nav.total - 1 || undefined}
            onClick={() => nav.step(1)}
          >
            <span aria-hidden="true">›</span>
          </Button>
        </span>
      )}
      {changes?.url && (
        <OpenLink
          key={changes.url}
          url={changes.url}
          label={t('link.open')}
          subject={changes.title}
        />
      )}
    </>
  );
  const actions = (
    <div className={styles['actions']}>
      {!narrow && tools}
      <Button onClick={onClose}>{t('viewer.close')}</Button>
    </div>
  );

  return (
    <div onKeyDown={onKeyDown}>
      <Dialog full title={changes?.title ?? t('viewer.title')} onClose={onClose} actions={actions}>
        <div ref={root} className={styles['viewer']} data-scroller={narrow ? '' : undefined}>
          {narrow && <div className={styles['tools']}>{tools}</div>}
          {failure ? (
            <div className={styles['state']}>
              <ErrorState code={errorCode(failure.error)} onRetry={failure.retry} />
            </div>
          ) : !changes ? (
            <div className={styles['state']}>
              <Loading />
            </div>
          ) : (
            <>
              <div className={styles['top']}>
                <Meta changes={changes} onParent={nav?.parent} />
                <Message key={changes.sha} changes={changes} />
              </div>
              <Files
                key={nav?.sha ?? changes.sha}
                changes={changes}
                narrow={narrow}
                images={images}
                searchRef={search}
              />
            </>
          )}
        </div>
      </Dialog>
    </div>
  );
}

function Loaded({ load, onClose }: { load: ViewerLoad; onClose: () => void }) {
  // El que se abrió y, detrás, los padres a los que se ha ido entrando.
  const [trail, setTrail] = useState<readonly string[]>([load.sha]);
  const sha = trail.at(-1)!;
  const query = useQuery({
    queryKey: [...load.key, sha],
    queryFn: () => load.read(sha),
    staleTime: 60_000,
    gcTime: 60_000,
  });
  const list = load.list ?? [];
  const index = list.indexOf(sha);
  return (
    <Frame
      onClose={onClose}
      changes={query.data}
      failure={
        query.isError ? { error: query.error, retry: () => void query.refetch() } : undefined
      }
      nav={{
        sha,
        index,
        total: list.length,
        back: trail.length > 1 ? () => setTrail(trail.slice(0, -1)) : undefined,
        step: (delta) => {
          const next = list[index + delta];
          if (next !== undefined) {
            setTrail([...trail.slice(0, -1), next]);
          }
        },
        parent: (parent) => setTrail([...trail, parent]),
      }}
    />
  );
}

export function ChangesViewer({ onClose, data, load }: ChangesViewerProps) {
  // Fuera del panel o de la fila que lo abre: ni hereda sus estilos ni sus eventos.
  return createPortal(
    load ? <Loaded load={load} onClose={onClose} /> : <Frame changes={data} onClose={onClose} />,
    document.body,
  );
}
