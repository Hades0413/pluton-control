import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
import { Age } from '../../components/Age';
import { DisclosureButton } from '../../components/Disclosure';
import { Icon } from '../../components/Icon';
import { List } from '../../components/List';
import type { Priority } from '../../bindings/Priority';
import { ItemRow } from './ItemRow';
import { itemKey, PRIORITY_TONES, sectionId, type Group, type Section } from './sections';
import styles from './Today.module.css';

/** Con tan pocos elementos no compensa esconderlos tras un desplegable. */
export const OPEN_UP_TO = 6;
const GROUPS = 25;
const ITEMS = 20;

function RepoGroup({
  priority,
  group,
  openByDefault,
}: {
  priority: Priority;
  group: Group;
  openByDefault: boolean;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useSessionState(`today.open.${priority}.${group.key}`, openByDefault);
  const [first] = group.items;
  if (group.items.length === 1 && first) {
    return <ItemRow item={first} repo={group.name} />;
  }
  return (
    <>
      <DisclosureButton open={open} onClick={() => setOpen(!open)}>
        <span className={styles['repo']}>{group.name}</span>
        <span className={styles['tally']}>
          {t(`today.tally.${priority}`, { count: group.items.length })}
        </span>
        {group.oldest !== null && (
          <span className={styles['oldest']}>
            {t('today.oldest')} <Age at={group.oldest} />
          </span>
        )}
      </DisclosureButton>
      {open && (
        <div className={styles['items']}>
          <List
            id={`today.${priority}.${group.key}`}
            label={t('today.ofRepo', { repo: group.name })}
            items={group.items}
            itemKey={itemKey}
            pageSize={ITEMS}
            bare
          >
            {(item) => <ItemRow item={item} />}
          </List>
        </div>
      )}
    </>
  );
}

export function PrioritySection({ section }: { section: Section }) {
  const { t } = useTranslation();
  const { priority, count, groups } = section;
  const id = sectionId(priority);
  const tone = PRIORITY_TONES[priority];
  return (
    <section className={`${styles['section']} ${styles[tone]}`} aria-labelledby={id}>
      <div className={styles['heading']}>
        <h2 id={id} tabIndex={-1}>
          <Icon tone={tone} /> {t(`priority.${priority}`, { count })}
          <span className={styles['total']}> {count}</span>
        </h2>
        {priority !== 'token' && count > 1 && (
          <p className={styles['spread']}>{t('today.inRepos', { count: groups.length })}</p>
        )}
      </div>
      <List
        id={`today.${priority}`}
        label={t(`priority.${priority}`, { count })}
        items={groups}
        itemKey={(group) => group.key}
        pageSize={GROUPS}
      >
        {(group) => (
          <RepoGroup priority={priority} group={group} openByDefault={count <= OPEN_UP_TO} />
        )}
      </List>
    </section>
  );
}
