/** Las ramas y las versiones: de qué color es cada una, cuánto se han separado de la principal y su CI. */
import { useId } from 'react';
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
import type { BranchGraph } from '../../bindings/BranchGraph';
import type { GraphBranch } from '../../bindings/GraphBranch';
import type { GraphCommit } from '../../bindings/GraphCommit';
import { Badge } from '../../components/Badge';
import { DisclosureButton } from '../../components/Disclosure';
import { CI_TONES } from './CiState';
import { TagIcon } from './CommitRow';
import styles from './Graph.module.css';
import { laneClass } from './GraphDrawing';
import { BRANCH_GROUPS, branchGroup, tagsOf } from './refs';

/** A partir de estas versiones, la lista se pliega. */
const FOLD_TAGS = 8;

function Branch({
  branch,
  tip,
  lane,
  main,
  pressed,
  onToggle,
}: {
  branch: GraphBranch;
  tip: GraphCommit | undefined;
  lane: number | undefined;
  main: string | undefined;
  pressed: boolean;
  onToggle: () => void;
}) {
  const { t } = useTranslation();
  const { ahead, behind, isDefault, name } = branch;
  const status = tip?.ci?.status;
  return (
    <li>
      <button type="button" className={styles['pick']} aria-pressed={pressed} onClick={onToggle}>
        <span
          className={`${styles['swatch']} ${lane === undefined ? '' : laneClass(lane)}`}
          aria-hidden="true"
        />
        <span className={styles['branchName']} title={name}>
          {name}
        </span>
        {!isDefault && main !== undefined && (
          <span className={styles['distance']}>
            {ahead !== null && ahead > 0 && (
              <span title={t('ci.graph.ahead', { count: ahead, main })}>
                <span aria-hidden="true">↑{ahead}</span>
                <span className="visually-hidden">
                  {t('ci.graph.ahead', { count: ahead, main })}
                </span>
              </span>
            )}
            {behind !== null && behind > 0 && (
              <span title={t('ci.graph.behind', { count: behind, main })}>
                <span aria-hidden="true">↓{behind}</span>
                <span className="visually-hidden">
                  {t('ci.graph.behind', { count: behind, main })}
                </span>
              </span>
            )}
          </span>
        )}
        <span className={styles['branchCi']}>
          {status && status !== 'noRuns' && (
            <Badge tone={CI_TONES[status]}>
              <span className="visually-hidden">{t(`ci.graph.state.${status}`)}</span>
            </Badge>
          )}
        </span>
      </button>
    </li>
  );
}

export function BranchPanel({
  graph,
  lanes,
  highlight,
  onHighlight,
  onTag,
}: {
  graph: BranchGraph;
  /** El carril de la punta de cada rama. */
  lanes: ReadonlyMap<string, number>;
  highlight: string;
  onHighlight: (branch: string) => void;
  onTag: (sha: string) => void;
}) {
  const { t } = useTranslation();
  const id = graph.repo.id;
  const [open, setOpen] = useSessionState(`graph.refs.${id}`, false);
  const [bots, setBots] = useSessionState(`graph.bots.${id}`, false);
  const [allTags, setAllTags] = useSessionState(`graph.tags.${id}`, false);
  const body = useId();
  const bySha = new Map(graph.commits.map((commit) => [commit.sha, commit]));
  const main = graph.branches.find((branch) => branch.isDefault)?.name;
  const tags = tagsOf(graph.commits);

  const list = (branches: readonly GraphBranch[]) => (
    <ul className={styles['branchList']}>
      {branches.map((branch) => (
        <Branch
          key={branch.name}
          branch={branch}
          tip={bySha.get(branch.sha)}
          lane={lanes.get(branch.sha)}
          main={main}
          pressed={highlight === branch.name}
          onToggle={() => onHighlight(highlight === branch.name ? '' : branch.name)}
        />
      ))}
    </ul>
  );

  return (
    <nav className={styles['panel']} aria-label={t('ci.graph.refs')}>
      <div className={styles['panelToggle']}>
        <DisclosureButton
          open={open}
          aria-controls={open ? body : undefined}
          onClick={() => setOpen(!open)}
        >
          {t(tags.length > 0 ? 'ci.graph.refsAndTags' : 'ci.graph.refs')} (
          {graph.branches.length + tags.length})
        </DisclosureButton>
      </div>
      <div id={body} className={styles['panelBody']} data-open={open || undefined}>
        {BRANCH_GROUPS.map((group) => {
          const branches = graph.branches.filter((branch) => branchGroup(branch) === group);
          if (branches.length === 0) {
            return null;
          }
          return (
            <section key={group}>
              {group === 'dependabot' ? (
                <>
                  <DisclosureButton open={bots} onClick={() => setBots(!bots)}>
                    {t('ci.graph.group.dependabot')} ({branches.length})
                  </DisclosureButton>
                  {bots && list(branches)}
                </>
              ) : (
                <>
                  <h3>{t(`ci.graph.group.${group}`)}</h3>
                  {list(branches)}
                </>
              )}
            </section>
          );
        })}
        {tags.length > 0 && (
          <section>
            <h3>{t('ci.graph.tags')}</h3>
            <ul className={styles['branchList']}>
              {(allTags ? tags : tags.slice(0, FOLD_TAGS)).map(({ name, sha }) => (
                <li key={name}>
                  <button type="button" className={styles['pick']} onClick={() => onTag(sha)}>
                    <TagIcon />
                    <span className={styles['branchName']} title={name}>
                      {name}
                    </span>
                    <code className={styles['distance']}>{sha.slice(0, 7)}</code>
                  </button>
                </li>
              ))}
            </ul>
            {tags.length > FOLD_TAGS && (
              <DisclosureButton open={allTags} onClick={() => setAllTags(!allTags)}>
                {t('ci.graph.allTags', { count: tags.length })}
              </DisclosureButton>
            )}
          </section>
        )}
        {graph.moreBranches && <p className={styles['note']}>{t('ci.graph.moreBranches')}</p>}
      </div>
    </nav>
  );
}
