/** Escribir y crear el pull request de una rama ya publicada, sin abrir el navegador. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import { DialogActions } from '../../components/Dialog';
import { Field } from '../../components/Field';
import { ErrorState } from '../../components/States';
import { Limits } from './Limits';
import { isOver, mayWrite, useAct, usePowers } from './remote';
import styles from './Remote.module.css';
import { TextArea } from './TextArea';

export function CreatePull({
  repoId,
  head,
  base,
  commit,
  suggested,
  stale,
  onSending,
  onCreated,
  onClose,
}: {
  repoId: string;
  head: string;
  base: string;
  /** El último commit de lo que se enseña: si en GitHub hay otro, no se crea. */
  commit: string;
  /** El título si solo hay un commit: el suyo. */
  suggested: string;
  /** Lo que hay en GitHub ha dejado de ser lo que se enseña. */
  stale: boolean;
  /** Para que el diálogo no se cierre a medias. */
  onSending: (sending: boolean) => void;
  onCreated: (number: number | null) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const powers = usePowers(repoId).data;
  const { act, sending, failure } = useAct(repoId);
  const [title, setTitle] = useState(suggested);
  const [body, setBody] = useState('');
  const [draft, setDraft] = useState(false);
  const over = failure !== null && isOver(failure);
  const blocked = sending || stale || over || title.trim() === '' || !powers || !mayWrite(powers);
  return (
    <form
      className={styles['form']}
      onSubmit={(event) => {
        event.preventDefault();
        if (!blocked) {
          onSending(true);
          void act({ kind: 'create', title: title.trim(), body, head, base, commit, draft }).then(
            (done) => {
              onSending(false);
              if (done) {
                onCreated(done.created);
              }
            },
          );
        }
      }}
    >
      <Field
        label={t('remote.create.name')}
        value={title}
        required
        maxLength={256}
        autoComplete="off"
        onChange={(event) => setTitle(event.target.value)}
      />
      <TextArea label={t('remote.create.body')} value={body} onChange={setBody} />
      <Checkbox label={t('remote.create.draft')} checked={draft} onChange={setDraft} />
      {powers && !mayWrite(powers) && <Limits powers={powers} />}
      {stale && !sending && <p role="status">{t('git.request.outOfSync')}</p>}
      {failure && <ErrorState code={failure} />}
      <DialogActions>
        <Button disabled={sending} onClick={onClose}>
          {t('actions.cancel')}
        </Button>
        <Button type="submit" variant="primary" disabled={blocked}>
          {sending ? t('remote.sending') : t('remote.create.go', { base })}
        </Button>
      </DialogActions>
    </form>
  );
}
