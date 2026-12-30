/** El modelo. La lista se pide al proveedor solo al pulsar. */
import { useState, type SyntheticEvent } from 'react';
import { useTranslation } from 'react-i18next';
import type { AiModel } from '../../bindings/AiModel';
import type { Assistant } from '../../bindings/Assistant';
import { Button } from '../../components/Button';
import { Field } from '../../components/Field';
import { Select } from '../../components/Select';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { useSave } from '../settings/useSave';
import { AiProblem } from './AiProblem';
import styles from './Assistant.module.css';
import { count, isModelName } from './format';

type Search =
  | { status: 'idle' | 'searching' }
  | { status: 'found'; models: AiModel[] }
  | { status: 'failed'; code: TransportErrorCode };

export function ModelStep({ assistant }: { assistant: Assistant }) {
  const { t, i18n } = useTranslation();
  const transport = useTransport();
  const { save, saving, failure } = useSave('assistant');
  const [search, setSearch] = useState<Search>({ status: 'idle' });
  const [invalid, setInvalid] = useState(false);
  const { model } = assistant;

  const find = () => {
    setSearch({ status: 'searching' });
    transport.aiModels().then(
      (models) => setSearch({ status: 'found', models }),
      (error: unknown) => setSearch({ status: 'failed', code: errorCode(error) }),
    );
  };

  const submit = (event: SyntheticEvent<HTMLFormElement>) => {
    event.preventDefault();
    const field = event.currentTarget.elements.namedItem('model');
    if (!(field instanceof HTMLInputElement)) {
      return;
    }
    const name = field.value.trim();
    const wrong = !isModelName(name);
    setInvalid(wrong);
    if (wrong) {
      // Puede ser una clave pegada donde no toca: no se deja a la vista.
      field.value = '';
      field.focus();
    } else {
      void save({ key: 'aiModel', value: name });
    }
  };

  const describe = ({ id, name, contextTokens }: AiModel) => {
    const title = name && name !== id ? `${name} (${id})` : id;
    return contextTokens === null
      ? title
      : t('assistant.model.option', { title, context: count(contextTokens, i18n.language) });
  };

  return (
    <>
      <p>{t('assistant.model.help')}</p>
      <p role="status">
        {model === '' ? t('assistant.model.none') : t('assistant.model.current', { model })}
      </p>
      <div className={styles['actions']}>
        <Button disabled={search.status === 'searching'} onClick={find}>
          {t('assistant.model.find')}
        </Button>
        <span className={styles['muted']} role="status">
          {search.status === 'searching' && t('assistant.model.finding')}
          {search.status === 'found' && t('assistant.model.found', { count: search.models.length })}
        </span>
      </div>
      {search.status === 'failed' && <AiProblem code={search.code} />}
      {search.status === 'found' && search.models.length > 0 && (
        <Select
          label={t('assistant.model.pick')}
          value={search.models.some((each) => each.id === model) ? model : ''}
          options={[
            ['', t('assistant.model.choose')],
            ...search.models.map((each) => [each.id, describe(each)] as const),
          ]}
          onChange={(value) => value !== '' && void save({ key: 'aiModel', value })}
        />
      )}
      <form className={styles['stack']} onSubmit={submit} noValidate>
        <Field
          key={model}
          label={t('assistant.model.manual')}
          name="model"
          defaultValue={model}
          autoComplete="off"
          spellCheck={false}
          error={invalid ? t('assistant.model.manualError') : undefined}
        />
        <Button type="submit" disabled={saving}>
          {t('assistant.model.save')}
        </Button>
      </form>
      {failure && <ErrorState code={failure} />}
    </>
  );
}
