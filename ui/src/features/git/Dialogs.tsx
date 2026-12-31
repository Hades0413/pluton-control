/** Las preguntas antes de algo delicado y los formularios cortos (rama, etiqueta, guardar aparte). */
import { lazy, Suspense, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import type { GitAction } from '../../bindings/GitAction';
import type { ResetMode } from '../../bindings/ResetMode';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import { Dialog, DialogActions } from '../../components/Dialog';
import { Field } from '../../components/Field';
import { Select } from '../../components/Select';
import { Explain } from '../help/Help';
import { useGit } from './context';
import styles from './Git.module.css';
import type { Incoming } from './tools/PreviewDialog';

const PreviewDialog = lazy(async () => ({
  default: (await import('./tools/PreviewDialog')).PreviewDialog,
}));
const CleanBranches = lazy(async () => ({
  default: (await import('./CleanBranches')).CleanBranches,
}));
const PullPreview = lazy(async () => ({
  default: (await import('./tools/PullPreview')).PullPreview,
}));
const LostDialog = lazy(async () => ({ default: (await import('./tools/LostDialog')).LostDialog }));
const ShortcutsDialog = lazy(async () => ({
  default: (await import('./tools/ShortcutsDialog')).ShortcutsDialog,
}));

export type Ask =
  | { kind: 'confirm'; title: string; body: string; go: string; run: () => void }
  | { kind: 'newBranch'; from: string | null; fromLabel: string }
  | { kind: 'rename'; name: string }
  | { kind: 'tag'; sha: string }
  | { kind: 'stash' }
  | { kind: 'reset'; sha: string; message: string; branch: string }
  | { kind: 'incoming'; mode: Incoming; branch: string; run: () => void }
  | { kind: 'cleanBranches' }
  | { kind: 'pullPreview' }
  | { kind: 'lost' }
  | { kind: 'shortcuts' };

interface Props {
  onClose: () => void;
  act: (action: GitAction) => void;
}

/** Título, campos y los dos botones; Intro lo envía. */
function Form({
  title,
  go,
  ready = true,
  danger = false,
  onClose,
  onSubmit,
  children,
}: {
  title: string;
  go: string;
  ready?: boolean;
  danger?: boolean;
  onClose: () => void;
  onSubmit: () => void;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  return (
    <Dialog title={title} onClose={onClose}>
      <form
        className={styles['form']}
        onSubmit={(event) => {
          event.preventDefault();
          if (ready) {
            onClose();
            onSubmit();
          }
        }}
      >
        {children}
        <DialogActions>
          <Button onClick={onClose}>{t('git.confirm.cancel')}</Button>
          <Button type="submit" variant={danger ? 'danger' : 'primary'} disabled={!ready}>
            {go}
          </Button>
        </DialogActions>
      </form>
    </Dialog>
  );
}

function NewBranch({
  from,
  fromLabel,
  onClose,
  act,
}: Props & { from: string | null; fromLabel: string }) {
  const { t } = useTranslation();
  const [name, setName] = useState('');
  const [change, setChange] = useState(true);
  return (
    <Form
      title={t('git.dialog.branch.title')}
      go={t('git.dialog.branch.go')}
      ready={name.trim() !== ''}
      onClose={onClose}
      onSubmit={() => act({ kind: 'createBranch', name: name.trim(), from, switch: change })}
    >
      <p>{t('git.dialog.branch.from', { from: fromLabel })}</p>
      <Field
        label={t('git.dialog.branch.name')}
        hint={t('git.dialog.branch.hint')}
        value={name}
        autoComplete="off"
        spellCheck={false}
        data-autofocus=""
        onChange={(event) => setName(event.target.value)}
      />
      <Checkbox label={t('git.dialog.branch.switch')} checked={change} onChange={setChange} />
    </Form>
  );
}

function Rename({ name, onClose, act }: Props & { name: string }) {
  const { t } = useTranslation();
  const [next, setNext] = useState(name);
  return (
    <Form
      title={t('git.dialog.rename.title', { name })}
      go={t('git.dialog.rename.go')}
      ready={next.trim() !== '' && next.trim() !== name}
      onClose={onClose}
      onSubmit={() => act({ kind: 'renameBranch', name, newName: next.trim() })}
    >
      <Field
        label={t('git.dialog.branch.name')}
        hint={t('git.dialog.branch.hint')}
        value={next}
        autoComplete="off"
        spellCheck={false}
        data-autofocus=""
        onChange={(event) => setNext(event.target.value)}
      />
    </Form>
  );
}

function Tag({ sha, onClose, act }: Props & { sha: string }) {
  const { t } = useTranslation();
  const [name, setName] = useState('');
  const [message, setMessage] = useState('');
  return (
    <Form
      title={t('git.dialog.tag.title')}
      go={t('git.dialog.tag.go')}
      ready={name.trim() !== ''}
      onClose={onClose}
      onSubmit={() =>
        act({ kind: 'createTag', name: name.trim(), sha, message: message.trim() || null })
      }
    >
      <Field
        label={t('git.dialog.tag.name')}
        hint={t('git.dialog.tag.hint')}
        value={name}
        autoComplete="off"
        spellCheck={false}
        data-autofocus=""
        onChange={(event) => setName(event.target.value)}
      />
      <Field
        label={t('git.dialog.tag.message')}
        value={message}
        onChange={(event) => setMessage(event.target.value)}
      />
    </Form>
  );
}

function Stash({ onClose, act }: Props) {
  const { t } = useTranslation();
  const [message, setMessage] = useState('');
  const [untracked, setUntracked] = useState(true);
  return (
    <Form
      title={t('git.dialog.stash.title')}
      go={t('git.dialog.stash.go')}
      onClose={onClose}
      onSubmit={() => act({ kind: 'stashSave', message: message.trim(), untracked })}
    >
      <p>{t('git.dialog.stash.about')}</p>
      <Explain term="stash" />
      <Field
        label={t('git.dialog.stash.message')}
        value={message}
        data-autofocus=""
        onChange={(event) => setMessage(event.target.value)}
      />
      <Checkbox
        label={t('git.dialog.stash.untracked')}
        checked={untracked}
        onChange={setUntracked}
      />
    </Form>
  );
}

function Reset({
  sha,
  message,
  branch,
  onClose,
  act,
}: Props & { sha: string; message: string; branch: string }) {
  const { t } = useTranslation();
  const [mode, setMode] = useState<ResetMode>('soft');
  return (
    <Form
      title={t('git.dialog.reset.title', { commit: message })}
      go={t('git.dialog.reset.go')}
      danger
      onClose={onClose}
      onSubmit={() => act({ kind: 'resetTo', sha, mode })}
    >
      <p>{t('git.dialog.reset.body', { branch })}</p>
      <Select
        label={t('git.dialog.reset.mode')}
        value={mode}
        options={[
          ['soft', t('git.dialog.reset.soft')],
          ['mixed', t('git.dialog.reset.mixed')],
        ]}
        onChange={setMode}
      />
    </Form>
  );
}

export function Dialogs({
  ask,
  onClose,
  onAsk,
  act,
}: Props & { ask: Ask | null; onAsk?: (ask: Ask) => void }) {
  const { state } = useGit();
  const { t } = useTranslation();
  const props = { onClose, act };
  switch (ask?.kind) {
    case undefined:
      return null;
    case 'confirm':
      return (
        <Dialog title={ask.title} onClose={onClose}>
          <p>{ask.body}</p>
          <DialogActions>
            {/* Lo seguro, a mano: Intro nada más abrir no borra nada. */}
            <Button data-autofocus="" onClick={onClose}>
              {t('git.confirm.cancel')}
            </Button>
            <Button
              variant="danger"
              onClick={() => {
                onClose();
                ask.run();
              }}
            >
              {ask.go}
            </Button>
          </DialogActions>
        </Dialog>
      );
    case 'newBranch':
      return <NewBranch {...props} from={ask.from} fromLabel={ask.fromLabel} />;
    case 'rename':
      return <Rename {...props} name={ask.name} />;
    case 'tag':
      return <Tag {...props} sha={ask.sha} />;
    case 'stash':
      return <Stash {...props} />;
    case 'reset':
      return <Reset {...props} sha={ask.sha} message={ask.message} branch={ask.branch} />;
    case 'incoming':
      return (
        <Suspense>
          <PreviewDialog
            state={state}
            mode={ask.mode}
            branch={ask.branch}
            run={ask.run}
            onClose={onClose}
          />
        </Suspense>
      );
    case 'cleanBranches':
      return (
        <Suspense>
          <CleanBranches onClose={onClose} />
        </Suspense>
      );
    case 'pullPreview':
      return (
        <Suspense>
          <PullPreview onClose={onClose} />
        </Suspense>
      );
    case 'lost':
      return (
        <Suspense>
          <LostDialog
            id={state.repo.id}
            onClose={onClose}
            onBranch={(sha) =>
              onAsk?.({ kind: 'newBranch', from: sha, fromLabel: sha.slice(0, 7) })
            }
          />
        </Suspense>
      );
    case 'shortcuts':
      return (
        <Suspense>
          <ShortcutsDialog onClose={onClose} />
        </Suspense>
      );
  }
}
