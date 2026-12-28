import { useId, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import type { RepoReport } from '../../bindings/RepoReport';
import { Button } from '../../components/Button';
import { Select } from '../../components/Select';
import {
  DEPENDABOT_FILTERS,
  isFiltered,
  NO_FILTERS,
  ORDERS,
  SEVERITY_FILTERS,
  type Filters,
} from './filters';
import styles from './Repos.module.css';

const VISIBILITIES = ['public', 'private', 'internal'] as const;
const LABELS = ['work', 'client'] as const;

export function FilterBar({
  repos,
  filters,
  onChange,
  children,
}: {
  repos: readonly RepoReport[];
  filters: Filters;
  onChange: (filters: Filters) => void;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const searchId = useId();
  const owners = [...new Set(repos.map(({ repo }) => repo.owner))].sort();
  const set = <K extends keyof Filters>(key: K, value: Filters[K]) =>
    onChange({ ...filters, [key]: value });
  return (
    <div className={styles['filters']} role="search">
      <div className={styles['search']}>
        <label htmlFor={searchId}>{t('filters.search')}</label>
        <input
          id={searchId}
          type="search"
          className={styles['input']}
          value={filters.search}
          autoComplete="off"
          spellCheck={false}
          onChange={(event) => set('search', event.target.value)}
        />
      </div>
      <Select
        label={t('filters.owner')}
        value={filters.owner}
        options={[['', t('filters.all')], ...owners.map((owner) => [owner, owner] as const)]}
        onChange={(owner) => set('owner', owner)}
      />
      <Select
        label={t('filters.label')}
        value={filters.label}
        options={[
          ['', t('filters.all')],
          ...LABELS.map((label) => [label, t(`label.${label}`)] as const),
        ]}
        onChange={(label) => set('label', label)}
      />
      <Select
        label={t('filters.severity')}
        value={filters.severity}
        options={SEVERITY_FILTERS.map((each) => [each, t(`filters.severityOf.${each}`)])}
        onChange={(severity) => set('severity', severity)}
      />
      <Select
        label={t('repos.dependabot')}
        value={filters.dependabot}
        options={DEPENDABOT_FILTERS.map((each) => [each, t(`filters.dependabotOf.${each}`)])}
        onChange={(dependabot) => set('dependabot', dependabot)}
      />
      <Select
        label={t('filters.visibility')}
        value={filters.visibility}
        options={[
          ['', t('filters.all')],
          ...VISIBILITIES.map((each) => [each, t(`visibility.${each}`)] as const),
        ]}
        onChange={(visibility) => set('visibility', visibility)}
      />
      <Select
        label={t('filters.order')}
        value={filters.order}
        options={ORDERS.map((each) => [each, t(`filters.orderOf.${each}`)])}
        onChange={(order) => set('order', order)}
      />
      <div className={styles['result']}>
        {children}
        {isFiltered(filters) && (
          <Button onClick={() => onChange({ ...NO_FILTERS, order: filters.order })}>
            {t('filters.clear')}
          </Button>
        )}
      </div>
    </div>
  );
}
