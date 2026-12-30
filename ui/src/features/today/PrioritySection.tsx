import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
import { Age } from '../../components/Age';
import { DisclosureButton } from '../../components/Disclosure';
import { Glyph } from '../../components/Icon';
import { RepoName } from '../../components/RepoName';
import { Explain, Why, type Term } from '../help/Help';
import { List } from '../../components/List';
import type { Selection } from '../detail/selection';
import type { Priority } from '../../bindings/Priority';
import { ItemRow } from './ItemRow';
import { LazyGroup } from './lazy';
import {
  itemKey,
  PRIORITY_GLYPHS,
  PRIORITY_TONES,
  sectionId,
  type Group,
  type Section,
} from './sections';
import styles from './Today.module.css';

const TERM_OF: Record<Priority, Term> = {
  leakedSecret: 'secret',
  criticalAlert: 'criticalAlert',
  brokenDefaultBranch: 'ci',
  failedDeployment: 'deployment',
  highAlert: 'dependabot',
  greenPullRequest: 'pr',
  token: 'token',
};

/** Con tan pocos elementos no compensa esconderlos tras un desplegable. */
export const OPEN_UP_TO = 6;
/** Un repositorio que acumula más empieza resumido aunque la sección sea corta. */
const GROUP_OPEN_UP_TO = 3;

function RepoGroup({
  priority,
  group,
  openByDefault,
  selection,
}: {
  priority: Priority;
  group: Group;
  openByDefault: boolean;
  selection: Selection;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useSessionState(`today.open.${priority}.${group.key}`, openByDefault);
  const [first] = group.items;
  if (group.items.length === 1 && first) {
    return <ItemRow item={first} repo={group.repo ?? group.name} selection={selection} />;
  }
  return (
    <div className={styles['group']}>
      <DisclosureButton open={open} onClick={() => setOpen(!open)}>
        <span className={styles['repo']}>
          {group.repo ? <RepoName {...group.repo} /> : group.name}
        </span>
        <span className={styles['tally']}>
          {t(`today.tally.${priority}`, { count: group.items.length })}
        </span>
        {group.oldest !== null && (
          <span className={styles['oldest']}>
            {t('today.oldest')} <Age at={group.oldest} />
          </span>
        )}
      </DisclosureButton>
      <LazyGroup
        repo={group.name}
        keys={group.items.map(itemKey)}
        secret={priority === 'leakedSecret'}
      />
      {open && (
        <div className={styles['items']}>
          <List
            id={`today.${priority}.${group.key}`}
            label={t('today.ofRepo', { repo: group.name })}
            items={group.items}
            itemKey={itemKey}
            bare
          >
            {(item) => <ItemRow item={item} selection={selection} />}
          </List>
        </div>
      )}
    </div>
  );
}

export function PrioritySection({
  section,
  selection,
}: {
  section: Section;
  selection: Selection;
}) {
  const { t } = useTranslation();
  const { priority, count, groups } = section;
  const id = sectionId(priority);
  const tone = PRIORITY_TONES[priority];
  return (
    <section className={`${styles['section']} ${styles[tone]}`} aria-labelledby={id}>
      <div className={styles['intro']}>
        <div className={styles['heading']}>
          <h2 id={id} tabIndex={-1}>
            <Glyph name={PRIORITY_GLYPHS[priority]} /> {t(`priority.${priority}`, { count })}
            <span className={styles['total']}> {count}</span>
          </h2>
          {priority !== 'token' && count > 1 && (
            <p className={styles['spread']}>{t('today.inRepos', { count: groups.length })}</p>
          )}
          <Explain term={TERM_OF[priority]} />
        </div>
        <Why>{t(`why.${priority}`)}</Why>
      </div>
      <div className={styles['spine']}>
        <List
          id={`today.${priority}`}
          label={t(`priority.${priority}`, { count })}
          items={groups}
          itemKey={(group) => group.key}
        >
          {(group) => (
            <RepoGroup
              priority={priority}
              group={group}
              openByDefault={count <= OPEN_UP_TO && group.items.length <= GROUP_OPEN_UP_TO}
              selection={selection}
            />
          )}
        </List>
      </div>
    </section>
  );
}
