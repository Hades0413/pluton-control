import { useEffect, useId, useState, type SyntheticEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { useAssistant } from '../../app/queries';
import { useSession } from '../../app/session';
import type { Assistant } from '../../bindings/Assistant';
import { Button } from '../../components/Button';
import { QueryView } from '../../components/QueryView';
import { ErrorState } from '../../components/States';
import { errorCode, type TransportErrorCode } from '../../transport/transport';
import styles from './Assistant.module.css';
import { CHAT, isActive } from './chat';
import { Announce, Exchange } from './Exchange';
import { openSettings } from './jump';
import { useChat } from './useChat';

/** El tope del núcleo, en bytes. */
const MAX_QUESTION = 4_000;

/** Lo que falta para poder preguntar. */
function missing(assistant: Assistant) {
  if (assistant.host === null) {
    return 'aiNotConfigured';
  }
  if (!assistant.hasKey && !assistant.local) {
    return 'aiNoKey';
  }
  return assistant.model === '' ? 'aiNotConfigured' : null;
}

function Conversation({ assistant }: { assistant: Assistant }) {
  const { t } = useTranslation();
  const session = useSession();
  const [chat, turns] = useChat();
  const [problem, setProblem] = useState<'empty' | 'long' | null>(null);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const id = useId();
  const mine = turns.filter((turn) => turn.scope === CHAT);
  const busy = mine.some(isActive);
  const lacks = missing(assistant);

  useEffect(() => () => chat.leave(CHAT), [chat]);

  if (!assistant.enabled) {
    return (
      <div className={styles['stack']}>
        <p>{t('assistant.off')}</p>
        <div>
          <Button variant="primary" onClick={() => openSettings(session, 'assistant')}>
            {t('assistant.openSettings')}
          </Button>
        </div>
      </div>
    );
  }

  const ask = (question: string | null, inspect: boolean) =>
    void chat.ask({
      scope: CHAT,
      subject: { kind: 'overview' },
      question,
      origin: assistant.origin,
      inspect,
    });

  const submit = (event: SyntheticEvent<HTMLFormElement, SubmitEvent>) => {
    event.preventDefault();
    const field = event.currentTarget.elements.namedItem('question');
    if (busy || !(field instanceof HTMLTextAreaElement)) {
      return;
    }
    const question = field.value.trim();
    const wrong =
      question === ''
        ? 'empty'
        : new TextEncoder().encode(question).length > MAX_QUESTION
          ? 'long'
          : null;
    setProblem(wrong);
    if (wrong) {
      field.focus();
      return;
    }
    const inspect = event.nativeEvent.submitter?.dataset['inspect'] !== undefined;
    field.value = '';
    ask(question, inspect);
  };

  return (
    <div className={styles['page']}>
      <div className={styles['aside']}>
        <p>{t('assistant.intro')}</p>
        {lacks ? (
          <div className={styles['callout']}>
            <p>{t(`errors.${lacks}`)}</p>
            <Button variant="primary" onClick={() => openSettings(session, 'assistant')}>
              {t('assistant.openSettings')}
            </Button>
          </div>
        ) : (
          <p className={styles['muted']}>
            {t('assistant.destination', { host: assistant.host, model: assistant.model })}
          </p>
        )}
        <div className={styles['actions']}>
          <Button
            variant={mine.length === 0 ? 'primary' : 'secondary'}
            aria-disabled={busy || lacks !== null || undefined}
            onClick={() => !busy && !lacks && ask(null, false)}
          >
            {t('assistant.summary')}
          </Button>
          <Button
            aria-disabled={busy || lacks !== null || undefined}
            onClick={() => !busy && !lacks && ask(null, true)}
          >
            {t('assistant.ask.inspect')}
          </Button>
        </div>
      </div>

      <div className={styles['main']}>
        {mine.length > 0 && (
          <ol className={styles['thread']} aria-label={t('assistant.conversation')}>
            {mine.map((turn) => (
              <li key={turn.id}>
                {turn.fresh && (
                  <p className={styles['divider']}>{t(`assistant.fresh.${turn.fresh}`)}</p>
                )}
                <p className={styles['question']}>
                  <span className="visually-hidden">{t('assistant.you')} </span>
                  {turn.question ?? t('assistant.summary')}
                </p>
                <Exchange turn={turn} />
              </li>
            ))}
          </ol>
        )}
        <Announce turn={mine.at(-1)} />

        <div className={styles['composer']}>
          <form className={styles['stack']} onSubmit={submit} noValidate>
            <label htmlFor={id}>{t('assistant.question')}</label>
            <textarea
              id={id}
              name="question"
              className={styles['textarea']}
              rows={3}
              aria-invalid={problem ? true : undefined}
              aria-describedby={problem ? `${id}-error` : `${id}-hint`}
              disabled={lacks !== null}
            />
            <p id={`${id}-hint`} className={styles['muted']}>
              {t('assistant.questionHint')}
            </p>
            {problem && (
              <p id={`${id}-error`} className={styles['danger']} role="alert">
                {t(`assistant.questionError.${problem}`)}
              </p>
            )}
            <div className={styles['actions']}>
              <Button
                type="submit"
                variant="primary"
                aria-disabled={busy || lacks !== null || undefined}
              >
                {t('assistant.send')}
              </Button>
              <Button
                type="submit"
                data-inspect=""
                aria-disabled={busy || lacks !== null || undefined}
              >
                {t('assistant.sendInspect')}
              </Button>
            </div>
          </form>
          {mine.length > 0 && (
            <div>
              <Button
                variant="danger"
                onClick={() => {
                  setFailure(null);
                  chat.reset().catch((error: unknown) => setFailure(errorCode(error)));
                  document.querySelector('h1')?.focus();
                }}
              >
                {t('assistant.clear')}
              </Button>
            </div>
          )}
          {failure && <ErrorState code={failure} />}
        </div>
      </div>
    </div>
  );
}

export function AssistantPage() {
  return (
    <QueryView query={useAssistant()}>
      {(assistant) => <Conversation assistant={assistant} />}
    </QueryView>
  );
}
