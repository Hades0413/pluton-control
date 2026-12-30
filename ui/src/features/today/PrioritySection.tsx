import { useTranslation } from 'react-i18next';
import { useSession, useSessionState } from '../../app/session';
import { Age } from '../../components/Age';
import { Chips } from '../../components/Chips';
import { DisclosureButton } from '../../components/Disclosure';
import { Glyph } from '../../components/Icon';
import { RepoName } from '../../components/RepoName';
import { Explain, Why, type Term } from '../help/Help';
import { List } from '../../components/List';
import type { Selection } from '../detail/selection';
import type { InboxItem } from '../../bindings/InboxItem';
import type { Priority } from '../../bindings/Priority';
import { isAppKey } from '../detail/appKey';
import { ItemRow } from './ItemRow';
import { LazyGroup } from './lazy';
import {
  itemKey,
  itemRepo,
  PRIORITY_GLYPHS,
  PRIORITY_TONES,
  repoCount,
  sectionId,
  useGrouping,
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
  const rowRepo = (item: InboxItem) => itemRepo(item) ?? group.name;
  if (group.items.length === 1 && first) {
    return <ItemRow item={first} repo={group.repo ?? rowRepo(first)} selection={selection} />;
  }
  return (
    <div className={styles['group']}>
      <DisclosureButton open={open} onClick={() => setOpen(!open)}>
        <span className={styles['cells']}>
          <span className={styles['repo']}>
            {group.repo ? <RepoName {...group.repo} /> : group.name}
          </span>
          <span className={styles['tally']}>
            {t(`today.tally.${priority}`, { count: group.items.length })}
            {group.byPackage && ` ${t('today.inRepos', { count: repoCount(group.items) })}`}
          </span>
          {group.oldest !== null && (
            <span className={styles['oldest']}>
              {t('today.oldest')} <Age at={group.oldest} />
            </span>
          )}
        </span>
      </DisclosureButton>
      <LazyGroup
        name={group.name}
        keys={group.items.map(itemKey)}
        secret={priority === 'leakedSecret'}
      />
      {open && (
        <div className={styles['items']}>
          <List
            id={`today.${priority}.${group.key}`}
            label={t('today.ofGroup', { name: group.name })}
            items={group.items}
            itemKey={itemKey}
            bare
          >
            {(item) => (
              <ItemRow
                item={item}
                {...(group.byPackage ? { repo: rowRepo(item) } : {})}
                selection={selection}
              />
            )}
          </List>
        </div>
      )}
    </div>
  );
}

/** Cómo se juntan las alertas de una sección. */
function GroupingChoice({ priority }: { priority: 'highAlert' | 'criticalAlert' }) {
  const { t } = useTranslation();
  const session = useSession();
  const [grouping, setGrouping] = useGrouping(priority);
  return (
    <div className={styles['grouping']}>
      <span aria-hidden="true">{t('today.grouping')}</span>
      <Chips
        label={t('today.groupBy', { section: t(`priority.${priority}`, { count: 2 }) })}
        value={grouping}
        options={[
          ['package', t('today.byPackage')],
          ['repo', t('today.byRepo')],
        ]}
        onChange={(next) => {
          session.forget(`page.today.${priority}`);
          setGrouping(next);
        }}
      />
    </div>
  );
}

export function PrioritySection({
  section,
  recommended,
  selection,
}: {
  section: Section;
  /** La recomendación de arriba ya dice por qué importa. */
  recommended: boolean;
  selection: Selection;
}) {
  const { t } = useTranslation();
  const { priority, count, groups } = section;
  const id = sectionId(priority);
  const tone = PRIORITY_TONES[priority];
  const items = groups.flatMap((group) => group.items);
  const appKeys = items.every(
    (item) => item.kind === 'leakedSecret' && isAppKey(item.secretType, item.path),
  );
  const why = t(appKeys ? 'why.appKey' : `why.${priority}`);
  return (
    <section className={`${styles['section']} ${styles[tone]}`} aria-labelledby={id}>
      <div className={styles['intro']}>
        <div className={styles['heading']}>
          <h2 id={id} tabIndex={-1}>
            <Glyph name={PRIORITY_GLYPHS[priority]} /> {t(`priority.${priority}`, { count })}
            <span className={styles['total']}> {count}</span>
          </h2>
          {priority !== 'token' && count > 1 && (
            <p className={styles['spread']}>{t('today.inRepos', { count: repoCount(items) })}</p>
          )}
          <Explain term={TERM_OF[priority]} more={recommended ? why : undefined} />
        </div>
        {!recommended && <Why>{why}</Why>}
        {count > 1 && (priority === 'highAlert' || priority === 'criticalAlert') && (
          <GroupingChoice priority={priority} />
        )}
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
