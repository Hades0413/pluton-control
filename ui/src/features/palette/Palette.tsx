/**
 * La paleta: un campo que filtra una lista (patrón *combobox* de ARIA). El foco se queda en el campo; las flechas
 * mueven la opción activa e Intro la ejecuta. Se cierra con Escape y el foco vuelve a quien la abrió.
 */
import { useId, useState, type KeyboardEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Dialog, DialogActions } from '../../components/Dialog';
import { ErrorState } from '../../components/States';
import { errorCode, type TransportErrorCode } from '../../transport/transport';
import { GROUPS, useCommands, type Command, type Group } from './commands';
import { score } from './match';
import styles from './Palette.module.css';

/** Sin escribir nada, unos pocos repositorios; buscando, más. Los demás se cuentan y se dicen. */
const REPOS_IDLE = 5;
const REPOS_FOUND = 30;

function search(commands: readonly Command[], query: string) {
  const ranked = commands.flatMap((command) => {
    const found = score(`${command.label} ${command.keywords ?? ''}`, query);
    return found === null ? [] : [{ command, found }];
  });
  let hidden = 0;
  const groups = GROUPS.map((group: Group) => {
    let items = ranked.filter(({ command }) => command.group === group);
    items = items.sort((a, b) => a.found - b.found);
    if (group === 'repos') {
      const most = query.trim() ? REPOS_FOUND : REPOS_IDLE;
      hidden = Math.max(0, items.length - most);
      items = items.slice(0, most);
    }
    return { group, items, best: items[0]?.found ?? Infinity };
  }).filter(({ items }) => items.length > 0);
  // Buscando, primero el grupo con la mejor coincidencia.
  if (query.trim()) {
    groups.sort((a, b) => a.best - b.best);
  }
  return { groups, hidden };
}

/** Espera a que aparezca lo que se acaba de abrir y le da el foco. */
function focusWhenThere(selector: string): void {
  const focus = () => {
    const found = document.querySelector<HTMLElement>(selector);
    found?.focus();
    return found !== null;
  };
  requestAnimationFrame(() => {
    if (focus()) {
      return;
    }
    const observer = new MutationObserver(() => {
      if (focus()) {
        observer.disconnect();
      }
    });
    observer.observe(document.body, { childList: true, subtree: true });
    window.setTimeout(() => observer.disconnect(), 3000);
  });
}

export function Palette({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const id = useId();
  const commands = useCommands();
  const [query, setQuery] = useState('');
  const [active, setActive] = useState(0);
  const [message, setMessage] = useState('');
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const { groups, hidden } = search(commands, query);
  const options = groups.flatMap(({ items }) => items.map(({ command }) => command));
  const current = Math.min(active, options.length - 1);
  const optionId = (command: Command) => `${id}-${command.id}`;

  const execute = (command: Command) => {
    setMessage('');
    setFailure(null);
    Promise.resolve()
      .then(() => command.run())
      .then(
        (done) => {
          if ('message' in done) {
            setMessage(done.message);
            return;
          }
          onClose();
          if (done.focus) {
            focusWhenThere(done.focus);
          }
        },
        (error: unknown) => setFailure(errorCode(error)),
      );
  };

  const move = (next: number) => {
    const bounded = (next + options.length) % options.length;
    setActive(bounded);
    const option = options[bounded];
    if (option) {
      document.getElementById(optionId(option))?.scrollIntoView?.({ block: 'nearest' });
    }
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.nativeEvent.isComposing || options.length === 0) {
      return;
    }
    const keys: Record<string, () => void> = {
      ArrowDown: () => move(current + 1),
      ArrowUp: () => move(current - 1),
      PageDown: () => move(Math.min(options.length - 1, current + 8)),
      PageUp: () => move(Math.max(0, current - 8)),
      Enter: () => {
        const option = options[current];
        if (option) {
          execute(option);
        }
      },
    };
    const found = keys[event.key];
    if (found) {
      event.preventDefault();
      found();
    }
  };

  const activeOption = options[current];

  return (
    <Dialog title={t('palette.title')} onClose={onClose} wide data-palette>
      <input
        className={styles['input']}
        type="text"
        role="combobox"
        aria-label={t('palette.search')}
        aria-expanded={options.length > 0}
        aria-controls={`${id}-list`}
        aria-autocomplete="list"
        aria-activedescendant={activeOption ? optionId(activeOption) : undefined}
        placeholder={t('palette.placeholder')}
        autoComplete="off"
        spellCheck={false}
        data-autofocus=""
        value={query}
        onChange={(event) => {
          setQuery(event.target.value);
          setActive(0);
          setMessage('');
        }}
        onKeyDown={onKeyDown}
      />
      <div
        id={`${id}-list`}
        className={styles['list']}
        role="listbox"
        aria-label={t('palette.title')}
      >
        {groups.map(({ group, items }) => (
          <div key={group} role="group" aria-labelledby={`${id}-${group}`}>
            <div id={`${id}-${group}`} className={styles['group']} role="presentation">
              {t(`palette.group.${group}`)}
            </div>
            {items.map(({ command }) => (
              <div
                key={command.id}
                id={optionId(command)}
                className={styles['option']}
                role="option"
                aria-selected={command === activeOption}
                onPointerMove={() => setActive(options.indexOf(command))}
                // El foco no sale del campo.
                onPointerDown={(event) => event.preventDefault()}
                onClick={() => execute(command)}
              >
                {command.label}
              </div>
            ))}
          </div>
        ))}
      </div>
      <p className={styles['status']} role="status">
        {message ||
          (options.length === 0
            ? t('palette.none')
            : hidden > 0
              ? t('palette.more', { count: hidden })
              : t('palette.count', { count: options.length }))}
      </p>
      {failure && <ErrorState code={failure} />}
      <DialogActions>
        <Button onClick={onClose}>{t('actions.close')}</Button>
      </DialogActions>
    </Dialog>
  );
}
