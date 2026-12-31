/** Piezas comunes de los contenidos del panel: una misma anatomía para todos los detalles. */
import { ready } from '../../app/ready';
import type { UseQueryResult } from '@tanstack/react-query';
import { useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { CopyButton } from '../../components/CopyButton';
import { DisclosureButton } from '../../components/Disclosure';
import { Icon, type Tone } from '../../components/Icon';
import { Empty, ErrorState, Loading } from '../../components/States';
import { errorCode } from '../../transport/transport';
import styles from './Detail.module.css';

type Pairs = readonly (readonly [string, ReactNode])[];

/** Datos con su etiqueta, en filas alineadas. */
export function Facts({ items }: { items: Pairs }) {
  return (
    <div className={styles['factsBox']}>
      <dl className={styles['facts']}>
        {items.map(([name, value]) => (
          <div key={name}>
            <dt>{name}</dt>
            <dd>{value}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

export function Section({
  title,
  count,
  children,
}: {
  title: string;
  /** Cuántos hay en el grupo. */
  count?: number;
  children: ReactNode;
}) {
  return (
    <section className={styles['section']}>
      <h3>
        {title}
        {count !== undefined && <span className={styles['count']}> ({count})</span>}
      </h3>
      {children}
    </section>
  );
}

/** Lo primero que se mira: el veredicto en grande y las pocas cifras que lo acompañan. */
export function Status({
  tone,
  title,
  figures = [],
  children,
}: {
  tone: Tone;
  title: ReactNode;
  figures?: Pairs;
  children?: ReactNode;
}) {
  return (
    <div className={styles['status']} data-tone={tone}>
      <div className={styles['verdict']}>
        <p className={styles['headline']}>
          <Icon tone={tone} />
          <span>{title}</span>
        </p>
        {children}
      </div>
      {figures.length > 0 && (
        <dl className={styles['figures']}>
          {figures.map(([name, value]) => (
            <div key={name}>
              <dt>{name}</dt>
              <dd>{value}</dd>
            </div>
          ))}
        </dl>
      )}
    </div>
  );
}

/** «Qué hacer»: pasos cortos, numerados si hay varios, y lo que haya que copiar. */
export function Todo({
  steps,
  copy = [],
  before,
}: {
  steps: readonly ReactNode[];
  /** Cada dato con el nombre de su botón. */
  copy?: readonly (readonly [label: string, text: string])[];
  /** Lo que hay que saber antes de empezar. */
  before?: ReactNode;
}) {
  const { t } = useTranslation();
  return (
    <section className={styles['todo']}>
      <h3>{t('detail.todo')}</h3>
      {before}
      {steps.length === 1 ? (
        <p>{steps[0]}</p>
      ) : (
        steps.length > 1 && (
          <ol className={styles['steps']}>
            {steps.map((step, index) => (
              <li key={index}>{step}</li>
            ))}
          </ol>
        )
      )}
      {copy.map(([label, text]) => (
        <div key={label} className={styles['copy']}>
          <code>{text}</code>
          <CopyButton text={text} label={label} />
        </div>
      ))}
    </section>
  );
}

/** De qué rama a cuál. */
export function Branches({ head, base }: { head: string; base: string }) {
  const { t } = useTranslation();
  return (
    <span className={styles['branches']}>
      <code>{head}</code>
      <span className={styles['into']}>
        <svg viewBox="0 0 16 16" aria-hidden="true" focusable="false">
          <path d="M2 8h11M9 4l4 4-4 4" />
        </svg>
        <span className="visually-hidden">{t('detail.pull.into')}</span>
        <code>{base}</code>
      </span>
    </span>
  );
}

/** Lo largo se enseña recortado, con «Ver todo». */
export function Folded({ children }: { children: ReactNode }) {
  const { t } = useTranslation();
  const box = useRef<HTMLDivElement>(null);
  const [long, setLong] = useState(false);
  const [open, setOpen] = useState(false);

  useLayoutEffect(() => {
    const node = box.current;
    if (!node || open) {
      return;
    }
    const measure = () => setLong(node.scrollHeight > node.clientHeight + 1);
    measure();
    if (typeof ResizeObserver === 'undefined') {
      return;
    }
    // Se vigila lo de dentro: el texto con formato llega después y el marco no cambia de alto.
    const observer = new ResizeObserver(measure);
    observer.observe(node.firstElementChild!);
    return () => observer.disconnect();
  }, [open]);

  return (
    <div className={styles['folded']}>
      <div
        ref={box}
        className={open ? undefined : styles['clip']}
        data-long={long || undefined}
        // Al llegar con el teclado a algo recortado, se abre.
        onFocus={(event) => {
          const bottom = box.current!.getBoundingClientRect().bottom;
          if (long && !open && event.target.getBoundingClientRect().bottom > bottom) {
            setOpen(true);
          }
        }}
      >
        <div>{children}</div>
      </div>
      {long && (
        <DisclosureButton open={open} onClick={() => setOpen(!open)}>
          {t(open ? 'detail.less' : 'detail.more')}
        </DisclosureButton>
      )}
    </div>
  );
}

export function Plain({ text }: { text: string }) {
  return <p className={styles['prose']}>{text}</p>;
}

// El intérprete de Markdown va en su propio trozo: mientras llega se ve el texto tal cual.
const Markdown = ready<{ text: string; breaks: boolean }>(
  async () => (await import('./Markdown')).default,
  Plain,
);

/** Texto de terceros con formato (Markdown y el HTML de Dependabot), pintado de forma segura. */
export function Prose({ text, breaks = false }: { text: string; breaks?: boolean }) {
  return <Markdown text={text} breaks={breaks} />;
}

/** El permiso de solo lectura que pide cada detalle. */
const PERMISSIONS = {
  dependencyAlert: 'dependabotAlerts',
  secretAlert: 'secretAlerts',
  secretCode: 'secretAlerts',
  pullRequest: 'pullRequests',
} as const;

/** Carga y fallo de un detalle. «No existe» y «falta un permiso» se dicen con lo que hay que hacer. */
export function Loaded<T>({
  query,
  kind,
  children,
}: {
  query: UseQueryResult<T>;
  kind: keyof typeof PERMISSIONS;
  children: (data: T) => ReactNode;
}) {
  const { t } = useTranslation();
  // Con algo ya leído, un fallo al actualizar no lo quita: lo que se estaba escribiendo se perdería.
  if (query.isError && query.data === undefined) {
    const code = errorCode(query.error);
    const retry = () => void query.refetch();
    if (code === 'notFound' || code === 'sourceUnavailable') {
      // GitHub responde lo mismo si no existe que si el token no llega.
      return <Empty>{t('detail.notFound')}</Empty>;
    }
    return code === 'forbidden' ? (
      <div className={styles['note']} role="alert">
        <p>{t('detail.forbidden', { permission: t(`resource.${PERMISSIONS[kind]}`) })}</p>
        <Button onClick={retry}>{t('state.retry')}</Button>
      </div>
    ) : (
      <ErrorState code={code} onRetry={retry} />
    );
  }
  return query.data === undefined ? (
    <Loading />
  ) : (
    <>
      {query.isError && (
        <ErrorState code={errorCode(query.error)} onRetry={() => void query.refetch()} />
      )}
      {children(query.data)}
    </>
  );
}
