/** La nota semanal: un Markdown con el estado de los repositorios en la carpeta que la persona elija. */
import { useState, type SyntheticEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { useNoteSettings } from '../../app/queries';
import type { NoteSettings } from '../../bindings/NoteSettings';
import type { WrittenNote } from '../../bindings/WrittenNote';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import { CopyButton } from '../../components/CopyButton';
import { Field } from '../../components/Field';
import { QueryView } from '../../components/QueryView';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { useSave } from '../settings/useSave';
import styles from './Note.module.css';

/** Como la valida el núcleo: absoluta, sin `..` ni caracteres de control. Vacía: sin elegir. */
export function isNoteFolder(folder: string): boolean {
  return (
    folder === '' ||
    (folder.startsWith('/') &&
      new TextEncoder().encode(folder).length <= 1024 &&
      !/\p{Cc}/u.test(folder) &&
      !folder.split('/').includes('..'))
  );
}

type Writing =
  | { status: 'idle' | 'writing' }
  | { status: 'written'; note: WrittenNote }
  | { status: 'failed'; code: TransportErrorCode };

function Content({ settings }: { settings: NoteSettings }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const { save, saving, saved, failure } = useSave('note');
  const [invalid, setInvalid] = useState(false);
  const [writing, setWriting] = useState<Writing>({ status: 'idle' });

  const submit = (event: SyntheticEvent<HTMLFormElement>) => {
    event.preventDefault();
    const field = event.currentTarget.elements.namedItem('folder');
    if (!(field instanceof HTMLInputElement)) {
      return;
    }
    const folder = field.value.trim();
    const wrong = !isNoteFolder(folder);
    setInvalid(wrong);
    if (wrong) {
      field.focus();
      return;
    }
    setWriting({ status: 'idle' });
    void save({ key: 'noteFolder', value: folder });
  };

  const write = () => {
    setWriting({ status: 'writing' });
    transport.writeNote().then(
      (note) => setWriting({ status: 'written', note }),
      (error: unknown) => setWriting({ status: 'failed', code: errorCode(error) }),
    );
  };

  return (
    <>
      <form className={styles['form']} onSubmit={submit} noValidate>
        <Field
          key={settings.folder}
          label={t('note.folder')}
          hint={t('note.folderHint')}
          name="folder"
          defaultValue={settings.folder}
          autoComplete="off"
          spellCheck={false}
          error={invalid ? t('note.folderError') : undefined}
        />
        <Button type="submit" disabled={saving}>
          {t('note.save')}
        </Button>
        <span className={styles['muted']} role="status">
          {saved && t('note.saved')}
        </span>
      </form>
      <Checkbox
        label={t('note.automatic')}
        checked={settings.automatic}
        disabled={saving || (settings.folder === '' && !settings.automatic)}
        onChange={(value) => void save({ key: 'noteAutomatic', value })}
      />
      <p className={styles['muted']}>{t('note.automaticHelp')}</p>
      <Checkbox
        label={t('note.hidePrivate')}
        checked={settings.hidePrivateNames}
        disabled={saving}
        onChange={(value) => void save({ key: 'noteHidePrivate', value })}
      />
      <p className={styles['muted']}>{t('note.hidePrivateHelp')}</p>
      {failure && <ErrorState code={failure} />}
      <div className={styles['actions']}>
        <Button variant="primary" disabled={writing.status === 'writing'} onClick={write}>
          {t('note.write')}
        </Button>
        <span className={styles['muted']} role="status">
          {writing.status === 'writing' && t('note.writing')}
        </span>
      </div>
      <div role="status">
        {writing.status === 'written' && (
          <div className={styles['result']}>
            <p>{t('note.written', { week: writing.note.week })}</p>
            <code className={styles['path']}>{writing.note.path}</code>
          </div>
        )}
      </div>
      {writing.status === 'written' && (
        <div className={styles['actions']}>
          <CopyButton text={writing.note.path} label={t('note.copyPath')} />
        </div>
      )}
      {writing.status === 'failed' && <ErrorState code={writing.code} />}
    </>
  );
}

export function NoteSection() {
  return (
    <QueryView query={useNoteSettings()}>{(settings) => <Content settings={settings} />}</QueryView>
  );
}
