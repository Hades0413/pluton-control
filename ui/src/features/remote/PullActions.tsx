/** Lo que se puede hacer con un pull request sin salir de la aplicación. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { MergeMethod } from '../../bindings/MergeMethod';
import type { PullRequestDetail } from '../../bindings/PullRequestDetail';
import type { RemoteAction } from '../../bindings/RemoteAction';
import { Button } from '../../components/Button';
import { Select } from '../../components/Select';
import type { TransportErrorCode } from '../../transport/transport';
import { useHold } from '../detail/hold';
import { Confirm } from './Confirm';
import { Limits } from './Limits';
import { mayWrite, useAct, usePowers } from './remote';
import styles from './Remote.module.css';
import { TextArea } from './TextArea';

type Asking = 'merge' | 'answer' | 'close' | 'reopen';
type Answer = 'approve' | 'requestChanges' | 'comment';

const ANSWERS: readonly Answer[] = ['approve', 'requestChanges', 'comment'];

interface DialogProps {
  /** Lo que se veía al abrir el diálogo: es lo que se envía, aunque lo de detrás se actualice. */
  data: PullRequestDetail;
  /** Mientras tanto ha entrado otro commit o ha cambiado la rama de destino. */
  moved: boolean;
  onClose: () => void;
  onDone: (kind: RemoteAction['kind']) => void;
}

const sameTarget = (a: PullRequestDetail, b: PullRequestDetail) =>
  a.headSha === b.headSha && a.baseBranch === b.baseBranch;

/** Que ya no sea lo que se veía manda sobre el fallo del envío, salvo si no se sabe si se hizo. */
const reason = (failure: TransportErrorCode | null, moved: boolean) =>
  moved && failure !== 'remoteUncertain' ? 'remoteHeadMoved' : failure;

function useSend({ data, onDone }: DialogProps) {
  const { act, sending, failure } = useAct(data.repo.id);
  const send = (action: RemoteAction) =>
    void act(action).then((done) => {
      if (done) {
        onDone(action.kind);
      }
    });
  return { send, sending, failure };
}

function MergeDialog(props: DialogProps & { methods: readonly MergeMethod[] }) {
  const { t } = useTranslation();
  const { data, moved, methods, onClose } = props;
  const { send, sending, failure } = useSend(props);
  const [method, setMethod] = useState<MergeMethod>(methods[0] ?? 'merge');
  return (
    <Confirm
      title={t('remote.merge.title', { number: data.number })}
      go={t('remote.merge.go', { base: data.baseBranch })}
      sending={sending}
      failure={reason(failure, moved && !sending)}
      onGo={() =>
        send({
          kind: 'merge',
          number: data.number,
          method,
          head: data.headSha,
          base: data.baseBranch,
        })
      }
      onClose={onClose}
    >
      <p className={styles['commit']}>
        {t('remote.merge.body', {
          head: data.headBranch,
          base: data.baseBranch,
          sha: data.headSha.slice(0, 7),
        })}
      </p>
      <Select
        label={t('remote.merge.method')}
        value={method}
        options={methods.map((each) => [each, t(`remote.method.${each}`)] as const)}
        onChange={setMethod}
      />
      <p className={styles['note']}>{t(`remote.methodWhy.${method}`)}</p>
    </Confirm>
  );
}

function AnswerDialog(props: DialogProps) {
  const { t } = useTranslation();
  const { data, moved, onClose } = props;
  const { send, sending, failure } = useSend(props);
  const [kind, setKind] = useState<Answer>('approve');
  const [body, setBody] = useState('');
  const number = data.number;
  return (
    <Confirm
      title={t('remote.answer.title', { number })}
      go={t(`remote.answer.go.${kind}`)}
      disabled={kind !== 'approve' && body.trim() === ''}
      sending={sending}
      failure={reason(failure, moved && !sending && kind !== 'comment')}
      onGo={() =>
        send(
          kind === 'comment' ? { kind, number, body } : { kind, number, body, head: data.headSha },
        )
      }
      onClose={onClose}
    >
      <fieldset className={styles['choices']}>
        <legend>{t('remote.answer.what')}</legend>
        {ANSWERS.map((each) => (
          <label key={each} className={styles['choice']}>
            <input
              type="radio"
              name="answer"
              checked={kind === each}
              onChange={() => setKind(each)}
            />
            {t(`remote.answer.${each}`)}
          </label>
        ))}
      </fieldset>
      <TextArea
        label={t(kind === 'approve' ? 'remote.answer.optional' : 'remote.answer.text')}
        value={body}
        required={kind !== 'approve'}
        onChange={setBody}
      />
      <p className={styles['note']}>
        {kind !== 'comment' && `${t('remote.answer.commit', { sha: data.headSha.slice(0, 7) })} `}
        {t('remote.answer.public', { name: data.repo.name })}
      </p>
    </Confirm>
  );
}

function StateDialog(props: DialogProps & { kind: 'close' | 'reopen' }) {
  const { t } = useTranslation();
  const { data, kind, onClose } = props;
  const { send, sending, failure } = useSend(props);
  return (
    <Confirm
      title={t(`remote.${kind}.title`, { number: data.number })}
      go={t(`remote.${kind}.go`)}
      danger={kind === 'close'}
      sending={sending}
      failure={failure}
      onGo={() => send({ kind, number: data.number })}
      onClose={onClose}
    >
      <p>{t(`remote.${kind}.body`)}</p>
    </Confirm>
  );
}

export function PullActions({ data, ready }: { data: PullRequestDetail; ready: boolean }) {
  const { t } = useTranslation();
  const powers = usePowers(data.repo.id).data;
  const [asking, setAsking] = useState<{ kind: Asking; seen: PullRequestDetail } | null>(null);
  const [done, setDone] = useState<RemoteAction['kind'] | null>(null);
  useHold(asking !== null || done !== null);
  if (!powers || (data.state === 'merged' && !asking && !done)) {
    return null;
  }
  const writes = mayWrite(powers);
  const mayMerge = writes && powers.push && powers.methods.length > 0;
  const ask = (kind: Asking) => setAsking({ kind, seen: data });
  const dialog: DialogProps = {
    data: asking?.seen ?? data,
    moved: asking !== null && !sameTarget(asking.seen, data),
    onClose: () => setAsking(null),
    onDone: (kind) => {
      setAsking(null);
      setDone(kind);
    },
  };
  return (
    <div className={styles['box']}>
      <div className={styles['buttons']} role="group" aria-label={t('remote.label')}>
        {data.state === 'merged' ? null : data.state === 'open' ? (
          <>
            <Button
              variant={ready && mayMerge ? 'primary' : 'secondary'}
              disabled={!ready || !mayMerge}
              onClick={() => ask('merge')}
            >
              {t('remote.merge.open')}
            </Button>
            <Button disabled={!writes} onClick={() => ask('answer')}>
              {t('remote.answer.open')}
            </Button>
            <Button disabled={!writes} onClick={() => ask('close')}>
              {t('remote.close.open')}
            </Button>
          </>
        ) : (
          <Button disabled={!writes} onClick={() => ask('reopen')}>
            {t('remote.reopen.open')}
          </Button>
        )}
      </div>
      <Limits powers={powers} />
      <p className={styles['done']} role="status">
        {done && t(`remote.done.${done}`)}
      </p>
      {asking?.kind === 'merge' && <MergeDialog {...dialog} methods={powers.methods} />}
      {asking?.kind === 'answer' && <AnswerDialog {...dialog} />}
      {(asking?.kind === 'close' || asking?.kind === 'reopen') && (
        <StateDialog {...dialog} kind={asking.kind} />
      )}
    </div>
  );
}
