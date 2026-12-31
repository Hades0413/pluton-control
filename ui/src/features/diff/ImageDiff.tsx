/**
 * Las dos versiones de una imagen: lado a lado, con una cortina que se desliza o una encima de otra. La política de
 * contenido no deja poner `data:` ni `blob:` en un `<img>`: se decodifica en memoria y se pinta en un lienzo.
 */
import { useQuery } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
import type { GitImages } from '../../bindings/GitImages';
import type { GitImageSide } from '../../bindings/GitImageSide';
import { ErrorState, Loading } from '../../components/States';
import { errorCode } from '../../transport/transport';
import type { ImageDiffProps } from './image';
import styles from './ImageDiff.module.css';

/** Lado mayor del lienzo: una foto de 8000 px no necesita más para compararse y sí ocupa cientos de MB. */
const LARGEST = 2048;

interface Picture {
  bitmap: ImageBitmap;
  bytes: number;
}
/** `null`: aún se está abriendo; `false`: no se ha podido. */
type Decoded = Picture | false | null;

function bytesOf(data: string): Uint8Array<ArrayBuffer> {
  const text = atob(data);
  const bytes = new Uint8Array(text.length);
  for (let at = 0; at < text.length; at++) {
    bytes[at] = text.charCodeAt(at);
  }
  return bytes;
}

function useBitmap(side: GitImageSide): Decoded {
  const [result, setResult] = useState<{ side: GitImageSide; picture: Decoded } | null>(null);
  useEffect(() => {
    if (side.kind !== 'image') {
      return;
    }
    let gone = false;
    let bitmap: ImageBitmap | undefined;
    const bytes = bytesOf(side.data);
    Promise.resolve()
      .then(() => createImageBitmap(new Blob([bytes], { type: side.mime })))
      .then((made) => {
        if (gone) {
          made.close();
          return;
        }
        bitmap = made;
        setResult({ side, picture: { bitmap: made, bytes: bytes.length } });
      })
      .catch(() => {
        if (!gone) {
          setResult({ side, picture: false });
        }
      });
    return () => {
      gone = true;
      bitmap?.close();
    };
  }, [side]);
  return result?.side === side ? result.picture : null;
}

function Canvas({
  picture: { bitmap },
  label,
  scale,
}: {
  picture: Picture;
  label: string;
  /** Qué parte del ancho común ocupa, para que las dos vayan a la misma escala. */
  scale?: number;
}) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = ref.current!;
    const fit = Math.min(1, LARGEST / Math.max(bitmap.width, bitmap.height));
    canvas.width = Math.max(1, Math.round(bitmap.width * fit));
    canvas.height = Math.max(1, Math.round(bitmap.height * fit));
    canvas.getContext('2d')?.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
    canvas.style.width = scale === undefined ? '' : `${scale * 100}%`;
  }, [bitmap, scale]);
  return <canvas ref={ref} className={styles['canvas']} role="img" aria-label={label} />;
}

function Figure({ picture: { bitmap, bytes } }: { picture: Picture }) {
  const { t, i18n } = useTranslation();
  const number = new Intl.NumberFormat(i18n.language, {
    style: 'unit',
    unit: bytes >= 1e6 ? 'megabyte' : 'kilobyte',
    maximumFractionDigits: 1,
  });
  return (
    <span>
      {t('viewer.image.size', { width: bitmap.width, height: bitmap.height })},{' '}
      {number.format(bytes / (bytes >= 1e6 ? 1e6 : 1e3))}
    </span>
  );
}

function Side({ side, picture, name }: { side: GitImageSide; picture: Decoded; name: string }) {
  const { t } = useTranslation();
  let content;
  if (side.kind !== 'image') {
    content = <p className={styles['none']}>{t(`viewer.image.${side.kind}`)}</p>;
  } else if (picture === false) {
    content = <p className={styles['none']}>{t('viewer.image.other')}</p>;
  } else if (picture) {
    content = <Canvas picture={picture} label={name} />;
  } else {
    content = <Loading />;
  }
  return (
    <figure className={styles['side']}>
      <figcaption>
        <strong>{name.split(':')[0]}</strong>
        {picture && <Figure picture={picture} />}
      </figcaption>
      {content}
    </figure>
  );
}

const MODES = ['sides', 'swipe', 'onion'] as const;

/** La nueva encima de la anterior: recortada por la izquierda o medio transparente. */
function Stack({
  before,
  after,
  mode,
  names,
}: {
  before: Picture;
  after: Picture;
  mode: 'swipe' | 'onion';
  names: readonly [string, string];
}) {
  const { t } = useTranslation();
  const [amount, setAmount] = useState(50);
  const box = useRef<HTMLDivElement>(null);
  const top = useRef<HTMLDivElement>(null);
  const width = Math.max(before.bitmap.width, after.bitmap.width);
  useEffect(() => {
    box.current!.style.maxWidth = `${width}px`;
    top.current!.style.clipPath = mode === 'swipe' ? `inset(0 0 0 ${amount}%)` : '';
    top.current!.style.opacity = mode === 'onion' ? String(amount / 100) : '';
  }, [width, mode, amount]);
  return (
    <div className={styles['overlay']}>
      <label className={styles['range']}>
        <span>{t(`viewer.image.${mode}Range`)}</span>
        <input
          type="range"
          min={0}
          max={100}
          value={amount}
          onChange={(event) => setAmount(Number(event.target.value))}
        />
      </label>
      <div ref={box} className={styles['stack']}>
        <div>
          <Canvas picture={before} label={names[0]} scale={before.bitmap.width / width} />
        </div>
        <div ref={top} className={mode === 'swipe' ? styles['curtain'] : undefined}>
          <Canvas picture={after} label={names[1]} scale={after.bitmap.width / width} />
        </div>
      </div>
      <p className={styles['figures']}>
        <span>
          <strong>{t('diff.old')}</strong> <Figure picture={before} />
        </span>
        <span>
          <strong>{t('diff.new')}</strong> <Figure picture={after} />
        </span>
      </p>
    </div>
  );
}

function Compare({ images, path }: { images: GitImages; path: string }) {
  const { t } = useTranslation();
  const [mode, setMode] = useSessionState<(typeof MODES)[number]>('viewer.image.mode', 'sides');
  const before = useBitmap(images.before);
  const after = useBitmap(images.after);
  const names = [`${t('diff.old')}: ${path}`, `${t('diff.new')}: ${path}`] as const;
  // Superponer solo tiene sentido con las dos abiertas.
  const both = before && after;
  return (
    <div className={styles['box']}>
      {both && (
        <div className={styles['modes']} role="group" aria-label={t('viewer.image.mode')}>
          {MODES.map((each) => (
            <button
              key={each}
              type="button"
              aria-pressed={mode === each}
              onClick={() => setMode(each)}
            >
              {t(`viewer.image.${each}`)}
            </button>
          ))}
        </div>
      )}
      {both && mode !== 'sides' ? (
        <Stack before={before} after={after} mode={mode} names={names} />
      ) : (
        <div className={styles['sides']}>
          <Side side={images.before} picture={before} name={names[0]} />
          <Side side={images.after} picture={after} name={names[1]} />
        </div>
      )}
    </div>
  );
}

export function ImageDiff({ path, queryKey, load }: ImageDiffProps) {
  const query = useQuery({ queryKey, queryFn: load, staleTime: 60_000, gcTime: 0 });
  if (query.isError) {
    return <ErrorState code={errorCode(query.error)} onRetry={() => void query.refetch()} />;
  }
  return query.data ? <Compare images={query.data} path={path} /> : <Loading />;
}
