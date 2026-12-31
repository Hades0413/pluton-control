/** Los demás repositorios del grupo del que está abierto, para saltar de uno a otro con un clic o con Alt+1…9. */
import { useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { GitIcon } from './GitIcon';
import type { Group, Member } from './groups';
import styles from './Siblings.module.css';

/** El papel en una palabra; con dos del mismo (o ninguno claro), el nombre es lo que distingue. */
function useLabel(members: readonly Member[]) {
  const { t } = useTranslation();
  return ({ repo, role }: Member) =>
    role === 'other' || members.filter((each) => each.role === role).length > 1
      ? repo.name
      : t(`git.role.${role}`);
}

export function Siblings({
  group,
  current,
  onOpen,
}: {
  group: Group;
  current: string;
  onOpen: (id: string) => void;
}) {
  const { t } = useTranslation();
  const members = group.repos;
  const label = useLabel(members);
  useEffect(() => {
    const listener = (event: KeyboardEvent) => {
      // Por la tecla física: con Alt, el carácter depende del teclado.
      const number = /^Digit([1-9])$/.exec(event.code)?.[1];
      const next = number && members[Number(number) - 1];
      if (
        !next ||
        !event.altKey ||
        event.ctrlKey ||
        event.metaKey ||
        document.querySelector('dialog[open]')
      ) {
        return;
      }
      event.preventDefault();
      onOpen(next.repo.id);
    };
    window.addEventListener('keydown', listener);
    return () => window.removeEventListener('keydown', listener);
  }, [members, onOpen]);

  return (
    <nav className={styles['siblings']} aria-label={t('git.group.siblings', { name: group.name })}>
      <span className={styles['group']} title={group.name}>
        {group.name}
      </span>
      <ul>
        {members.map((member, index) => {
          const { repo, role } = member;
          return (
            <li key={repo.id}>
              <button
                type="button"
                aria-current={repo.id === current ? 'page' : undefined}
                aria-keyshortcuts={index < 9 ? `Alt+${index + 1}` : undefined}
                title={index < 9 ? `${repo.name} (Alt+${index + 1})` : repo.name}
                onClick={() => onOpen(repo.id)}
              >
                <GitIcon name={role} />
                <span className={styles['label']}>{label(member)}</span>
                {repo.changed > 0 && (
                  <span className={styles['changed']}>
                    <span aria-hidden="true">●{repo.changed}</span>
                    <span className="visually-hidden">
                      , {t('git.repo.changes', { count: repo.changed })}
                    </span>
                  </span>
                )}
                {(['ahead', 'behind'] as const).map(
                  (side) =>
                    repo[side] > 0 && (
                      <span key={side} className={styles['count']}>
                        <span aria-hidden="true">
                          {side === 'ahead' ? '↑' : '↓'}
                          {repo[side]}
                        </span>
                        <span className="visually-hidden">
                          , {t(`git.refs.${side}`, { count: repo[side] })}
                        </span>
                      </span>
                    ),
                )}
              </button>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
