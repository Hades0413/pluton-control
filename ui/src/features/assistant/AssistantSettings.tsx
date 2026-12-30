/** El asistente en Ajustes: apagado, qué es; encendido, los cinco pasos para usarlo. */
import { useState, type ReactNode, type SyntheticEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { useAssistant } from '../../app/queries';
import { useSession } from '../../app/session';
import type { Assistant } from '../../bindings/Assistant';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import { Field } from '../../components/Field';
import { QueryView } from '../../components/QueryView';
import { ErrorState } from '../../components/States';
import { destinationOrigin, parseDestination } from '../../transport/destination';
import { useSave } from '../settings/useSave';
import styles from './Assistant.module.css';
import { useChat } from './useChat';
import { KeyStep } from './KeyStep';
import { LimitsStep } from './LimitsStep';
import { ModelStep } from './ModelStep';
import { SharingStep } from './SharingStep';

type Choice = 'claude' | 'compatible' | 'local';

const CHOICES: readonly Choice[] = ['claude', 'compatible', 'local'];
const LOCAL_URL = 'http://localhost:11434/v1';
const EXAMPLES = [
  ['OpenAI', 'https://api.openai.com/v1'],
  ['OpenRouter', 'https://openrouter.ai/api/v1'],
  ['Gemini', 'https://generativelanguage.googleapis.com/v1beta/openai'],
] as const;
const LOCAL_EXAMPLES = [
  ['Ollama', LOCAL_URL],
  ['LM Studio', 'http://localhost:1234/v1'],
] as const;

const choiceOf = ({ provider, baseUrl }: Assistant): Choice =>
  provider === 'anthropic' ? 'claude' : parseDestination(baseUrl)?.local ? 'local' : 'compatible';

function About() {
  const { t } = useTranslation();
  return (
    <dl className={styles['about']}>
      {(['does', 'leaves', 'never', 'cost'] as const).map((part) => (
        <div key={part}>
          <dt>{t(`assistant.about.${part}.title`)}</dt>
          <dd>{t(`assistant.about.${part}.text`)}</dd>
        </div>
      ))}
    </dl>
  );
}

function Step({ title, children }: { title: string; children: ReactNode }) {
  return (
    <li className={styles['step']}>
      <h3>{title}</h3>
      {children}
    </li>
  );
}

function ProviderStep({ assistant }: { assistant: Assistant }) {
  const { t } = useTranslation();
  const { save, saving, failure } = useSave('assistant');
  const [chat] = useChat();
  const [invalid, setInvalid] = useState(false);
  const [changed, setChanged] = useState(false);
  const choice = choiceOf(assistant);

  /** Cambiar de destino deja sin valor el modelo elegido y la conversación. */
  const change = (provider: Assistant['provider'], baseUrl: string) => {
    const moved =
      destinationOrigin(provider, baseUrl) !==
      destinationOrigin(assistant.provider, assistant.baseUrl);
    const talked = chat.turns().some((turn) => turn.answer !== '');
    void save(
      { key: 'aiProvider', value: provider },
      { key: 'aiBaseUrl', value: baseUrl },
      ...(moved ? [{ key: 'aiModel', value: '' } as const] : []),
    ).then((done) => done && moved && talked && setChanged(true));
  };

  const choose = (next: Choice) => {
    setInvalid(false);
    if (next === 'claude') {
      change('anthropic', assistant.baseUrl);
    } else if (next === 'local') {
      change('openai', LOCAL_URL);
    } else {
      change('openai', parseDestination(assistant.baseUrl)?.local ? '' : assistant.baseUrl);
    }
  };

  const submit = (event: SyntheticEvent<HTMLFormElement>) => {
    event.preventDefault();
    const field = event.currentTarget.elements.namedItem('baseUrl');
    if (!(field instanceof HTMLInputElement)) {
      return;
    }
    const url = field.value.trim().replace(/\/+$/, '');
    const found = parseDestination(url);
    const wrong = url === '' || !found;
    setInvalid(wrong);
    if (wrong) {
      field.focus();
    } else {
      change('openai', url);
    }
  };

  return (
    <>
      <fieldset className={styles['choices']} disabled={saving}>
        <legend className="visually-hidden">{t('assistant.provider.title')}</legend>
        {CHOICES.map((each) => (
          <label key={each} className={styles['choice']}>
            <input
              type="radio"
              name="ai-provider"
              checked={choice === each}
              onChange={() => choose(each)}
            />
            <span>
              <strong>{t(`assistant.provider.${each}.name`)}</strong>
              <span className={styles['muted']}>{t(`assistant.provider.${each}.note`)}</span>
            </span>
          </label>
        ))}
      </fieldset>
      {choice !== 'claude' && (
        <form className={styles['stack']} onSubmit={submit} noValidate>
          <Field
            key={assistant.baseUrl}
            label={t('assistant.provider.url')}
            name="baseUrl"
            type="url"
            defaultValue={assistant.baseUrl}
            autoComplete="off"
            spellCheck={false}
            error={invalid ? t('assistant.provider.urlError') : undefined}
          />
          <p className={styles['muted']}>{t('assistant.provider.examples')}</p>
          <ul className={styles['examples']}>
            {(choice === 'local' ? LOCAL_EXAMPLES : EXAMPLES).map(([name, url]) => (
              <li key={url}>
                {name}
                {': '}
                <code>{url}</code>
              </li>
            ))}
          </ul>
          <Button type="submit" disabled={saving}>
            {t('assistant.provider.saveUrl')}
          </Button>
        </form>
      )}
      <p role="status">
        {assistant.host === null
          ? t('assistant.provider.noDestination')
          : t('assistant.provider.destination', { host: assistant.host })}
      </p>
      {changed && (
        <p className={styles['warning']} role="status">
          {t('assistant.fresh.provider')}
        </p>
      )}
      {failure && <ErrorState code={failure} />}
    </>
  );
}

function Setup({ assistant }: { assistant: Assistant }) {
  const { t } = useTranslation();
  // Lo que depende del destino empieza de cero al cambiarlo.
  const destination = `${assistant.provider} ${assistant.baseUrl}`;
  return (
    <ol className={styles['setup']}>
      <Step title={t('assistant.provider.title')}>
        <ProviderStep assistant={assistant} />
      </Step>
      <Step title={t('assistant.key.title')}>
        <KeyStep key={destination} assistant={assistant} />
      </Step>
      <Step title={t('assistant.model.title')}>
        <ModelStep key={destination} assistant={assistant} />
      </Step>
      <Step title={t('assistant.limits.title')}>
        <LimitsStep assistant={assistant} />
      </Step>
      <Step title={t('assistant.sharing.title')}>
        <SharingStep host={assistant.host} />
      </Step>
    </ol>
  );
}

function Content({ assistant }: { assistant: Assistant }) {
  const { t } = useTranslation();
  const session = useSession();
  const [chat] = useChat();
  const { save, saving, failure } = useSave('assistant');

  const enable = (on: boolean) => {
    if (!on) {
      // Al apagarlo se olvida la conversación, aquí y en el núcleo.
      if (chat.turns().length > 0) {
        void chat.reset().catch(() => undefined);
      }
      session.forget('page.ai-');
    }
    void save({ key: 'aiEnabled', value: on });
  };

  return (
    <>
      <About />
      <Checkbox
        label={t('assistant.enable')}
        checked={assistant.enabled}
        disabled={saving}
        onChange={enable}
      />
      {failure && <ErrorState code={failure} />}
      {assistant.enabled && <Setup assistant={assistant} />}
    </>
  );
}

export function AssistantSettings() {
  return (
    <QueryView query={useAssistant()}>{(assistant) => <Content assistant={assistant} />}</QueryView>
  );
}
