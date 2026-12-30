import { useId, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Chips } from '../../components/Chips';
import { DisclosureButton } from '../../components/Disclosure';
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
import { QUICK_FILTERS, type Quick } from './verdict';

const VISIBILITIES = ['public', 'private', 'internal'] as const;
const LABELS = ['work', 'client'] as const;

export function FilterBar({
  filters,
  counts,
  onChange,
  children,
}: {
  filters: Filters;
  /** Cuántos repositorios caen en cada filtro rápido. */
  counts: Record<Quick, number>;
  onChange: (filters: Filters) => void;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const searchId = useId();
  const moreId = useId();
  const [open, setOpen] = useState(false);
  const active = (['label', 'severity', 'dependabot', 'visibility'] as const).filter(
    (key) => filters[key] !== NO_FILTERS[key],
  ).length;
  const set = <K extends keyof Filters>(key: K, value: Filters[K]) =>
    onChange({ ...filters, [key]: value });
  return (
    <div className={styles['filters']} role="search">
      <Chips
        label={t('filters.quickLabel')}
        value={filters.quick}
        options={QUICK_FILTERS.map(
          (each) => [each, t(`filters.quick.${each}`), counts[each]] as const,
        )}
        onChange={(quick) => set('quick', quick)}
      />
      <div className={styles['fields']}>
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
          label={t('filters.order')}
          value={filters.order}
          options={ORDERS.map((each) => [each, t(`filters.orderOf.${each}`)])}
          onChange={(order) => set('order', order)}
        />
        <DisclosureButton
          open={open}
          aria-controls={open ? moreId : undefined}
          onClick={() => setOpen(!open)}
        >
          {active > 0 ? t('filters.moreActive', { count: active }) : t('filters.more')}
        </DisclosureButton>
      </div>
      {open && (
        <div id={moreId} className={styles['more']}>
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
        </div>
      )}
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
