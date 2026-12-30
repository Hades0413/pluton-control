/** Una pregunta y lo que pasa con ella: vista previa, respuesta a trozos, fallo. Todo es texto plano. */
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { CopyButton } from '../../components/CopyButton';
import { DisclosureButton } from '../../components/Disclosure';
import { AiProblem } from './AiProblem';
import styles from './Assistant.module.css';
import { isActive, type Turn } from './chat';
import { PreviewDialog } from './PreviewDialog';
import { useChat } from './useChat';

/** Solo el principio y el final: cada trozo sería ruido en un lector de pantalla. */
export function Announce({ turn }: { turn: Turn | undefined }) {
  const { t } = useTranslation();
  let text = '';
  if (turn?.phase === 'preparing') {
    text = t('assistant.status.preparing');
  } else if (turn?.phase === 'sending' || turn?.phase === 'streaming') {
    text = t('assistant.status.answering');
  } else if (turn?.phase === 'done') {
    text = `${t('assistant.status.ended')} ${t(`assistant.stop.${turn.stop ?? 'complete'}`)}`;
  }
  return (
    <p className="visually-hidden" role="status">
      {text}
    </p>
  );
}

/** Se sigue el texto nuevo solo si la persona no ha subido a leer. */
function Answer({ text }: { text: string }) {
  const { t } = useTranslation();
  const box = useRef<HTMLDivElement>(null);
  const pinned = useRef(true);
  useLayoutEffect(() => {
    const node = box.current;
    if (node && pinned.current) {
      node.scrollTop = node.scrollHeight;
    }
  }, [text]);
  return (
    <div
      ref={box}
      className={styles['answer']}
      role="region"
      aria-label={t('assistant.answer')}
      tabIndex={0}
      onScroll={({ currentTarget: node }) => {
        pinned.current = node.scrollHeight - node.scrollTop - node.clientHeight < 8;
      }}
    >
      {text}
    </div>
  );
}

function Sent({ body }: { body: string }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  return (
    <div className={styles['stack']}>
      <DisclosureButton open={open} onClick={() => setOpen(!open)}>
        <span className={styles['disclosure']}>{t('assistant.sent')}</span>
      </DisclosureButton>
      {open && (
        <pre className={styles['raw']} tabIndex={0} aria-label={t('assistant.preview.body')}>
          {body}
        </pre>
      )}
    </div>
  );
}

export function Exchange({ turn }: { turn: Turn }) {
  const { t } = useTranslation();
  const [chat] = useChat();
  const root = useRef<HTMLDivElement>(null);
  const previous = useRef(turn.phase);
  const active = isActive(turn);

  // Al salir de la vista previa, el botón que la abrió no basta: el foco va a donde llega la respuesta.
  useEffect(() => {
    if (previous.current === 'preview' && turn.phase !== 'preview') {
      root.current?.focus();
    }
    previous.current = turn.phase;
  }, [turn.phase]);

  return (
    <div ref={root} className={styles['exchange']} tabIndex={-1}>
      {turn.phase === 'preparing' && (
        <div className={styles['actions']}>
          <span className={styles['muted']}>{t('assistant.status.preparing')}</span>
          <Button onClick={() => chat.stop(turn.id)}>{t('actions.cancel')}</Button>
        </div>
      )}
      {turn.phase === 'preview' && turn.preview && (
        <PreviewDialog
          preview={turn.preview}
          stale={turn.stale}
          onSend={() => chat.send(turn.id, true)}
          onCancel={() => {
            // Al cerrarse el diálogo por haber enviado también se llama: entonces no hay nada que cancelar.
            if (chat.turns().find((each) => each.id === turn.id)?.phase === 'preview') {
              chat.stop(turn.id);
            }
          }}
        />
      )}
      {(turn.phase === 'sending' || turn.phase === 'streaming') && (
        <div className={styles['actions']}>
          <span className={styles['working']}>{t('assistant.status.answering')}</span>
          <Button
            onClick={() => {
              root.current?.focus();
              chat.stop(turn.id);
            }}
          >
            {t('assistant.stopAction')}
          </Button>
        </div>
      )}
      {turn.answer !== '' && <Answer text={turn.answer} />}
      {turn.phase === 'done' && turn.stop && (
        <>
          {turn.stop !== 'complete' && (
            <p className={styles['warning']}>{t(`assistant.stop.${turn.stop}`)}</p>
          )}
          <div className={styles['actions']}>
            {turn.answer !== '' && <CopyButton text={turn.answer} label={t('assistant.copy')} />}
          </div>
          <p className={styles['muted']}>{t('assistant.disclaimer')}</p>
        </>
      )}
      {turn.error && !active && (
        <>
          {turn.answer !== '' && <p className={styles['warning']}>{t('assistant.cut')}</p>}
          <AiProblem code={turn.error} onRetry={() => void chat.ask(turn)} />
        </>
      )}
      {turn.preview && (turn.phase === 'done' || turn.phase === 'failed') && (
        <Sent body={turn.preview.body} />
      )}
    </div>
  );
}
