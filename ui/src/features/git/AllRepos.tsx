/** «Todos»: en qué rama está cada uno y qué le queda por guardar, subir o traer. */
import { useTranslation } from 'react-i18next';
import type { LocalRepo } from '../../bindings/LocalRepo';
import { Icon } from '../../components/Icon';
import { useTransport } from '../../transport/transport';
import styles from './GitPage.module.css';
import { Menu } from './Menu';

export function AllRepos({
  repos,
  onOpen,
  onRemove,
}: {
  repos: readonly LocalRepo[];
  onOpen: (id: string) => void;
  onRemove: (id: string) => void;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const number = (value: number, label: string) => (
    <td className={styles['number']} data-label={label} data-zero={value === 0 || undefined}>
      {value}
    </td>
  );
  return (
    <div className={styles['all']}>
      <table className={styles['table']}>
        <caption className="visually-hidden">{t('git.all.title')}</caption>
        <thead>
          <tr>
            <th scope="col">{t('git.all.name')}</th>
            <th scope="col">{t('git.all.branch')}</th>
            <th scope="col" className={styles['number']}>
              {t('git.all.changes')}
            </th>
            <th scope="col" className={styles['number']}>
              {t('git.all.ahead')}
            </th>
            <th scope="col" className={styles['number']}>
              {t('git.all.behind')}
            </th>
            <th scope="col">
              <span className="visually-hidden">{t('git.bar.label')}</span>
            </th>
          </tr>
        </thead>
        <tbody>
          {repos.map((repo) => (
            <tr key={repo.id}>
              <th scope="row" className={styles['name']}>
                <button type="button" onClick={() => onOpen(repo.id)}>
                  {repo.name}
                </button>
                <span className={styles['muted']}>{repo.folder}</span>
              </th>
              {repo.problem ? (
                <td colSpan={4} className={styles['missing']}>
                  <Icon tone="warning" />
                  {t(`git.repo.problem.${repo.problem}`)}
                </td>
              ) : (
                <>
                  <td className={styles['branch']} data-label={t('git.all.branch')}>
                    {repo.branch ?? t('git.repo.noBranch')}
                  </td>
                  {number(repo.changed, t('git.all.changes'))}
                  {number(repo.ahead, t('git.all.ahead'))}
                  {number(repo.behind, t('git.all.behind'))}
                </>
              )}
              <td className={styles['rowMenu']}>
                <Menu
                  label={t('git.refs.actions', { name: repo.name })}
                  items={[
                    { label: t('git.all.open', { name: repo.name }), run: () => onOpen(repo.id) },
                    {
                      label: t('git.bar.folder'),
                      disabled: repo.problem === 'missing',
                      run: () => void transport.openLocalFolder(repo.id).catch(() => undefined),
                    },
                    {
                      label: t('git.all.remove', { name: repo.name }),
                      danger: true,
                      run: () => onRemove(repo.id),
                    },
                  ]}
                />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className={styles['muted']}>{t('git.all.note')}</p>
    </div>
  );
}
