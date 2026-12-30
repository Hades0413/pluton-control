/** Cuánto se puede gastar, lo gastado y, si la persona quiere, sus precios para estimar el coste. */
import { useState, type SyntheticEvent } from 'react';
import { useTranslation } from 'react-i18next';
import type { Assistant } from '../../bindings/Assistant';
import { Button } from '../../components/Button';
import { Field } from '../../components/Field';
import { ErrorState } from '../../components/States';
import { useSave } from '../settings/useSave';
import styles from './Assistant.module.css';
import { count, parseCount, parsePrice, priceText } from './format';

/** Los topes del núcleo. */
const MAX_LIMIT = 1_000_000_000;
const LIMITS = [
  ['daily', 'aiDailyTokens', 'dailyTokenLimit', 1, MAX_LIMIT],
  ['monthly', 'aiMonthlyTokens', 'monthlyTokenLimit', 1, MAX_LIMIT],
  ['output', 'aiMaxOutputTokens', 'maxOutputTokens', 256, 32_000],
] as const;
const PRICES = [
  ['input', 'aiInputPrice', 'inputPrice'],
  ['out', 'aiOutputPrice', 'outputPrice'],
] as const;

const field = (form: HTMLFormElement, name: string) => {
  const found = form.elements.namedItem(name);
  return found instanceof HTMLInputElement ? found : null;
};

function Spent({ label, spent, limit }: { label: string; spent: number; limit: number }) {
  const { t, i18n } = useTranslation();
  const text = t('assistant.limits.spent', {
    spent: count(spent, i18n.language),
    limit: count(limit, i18n.language),
  });
  return (
    <div className={styles['spent']}>
      <span>
        {label}
        {': '}
        {text}
      </span>
      <progress
        className={styles['meter']}
        value={Math.min(spent, limit)}
        max={limit}
        aria-label={label}
        aria-valuetext={text}
      />
    </div>
  );
}

export function LimitsStep({ assistant }: { assistant: Assistant }) {
  const { t, i18n } = useTranslation();
  const limits = useSave('assistant');
  const prices = useSave('assistant');
  const [wrong, setWrong] = useState<readonly string[]>([]);

  const submitLimits = (event: SyntheticEvent<HTMLFormElement>) => {
    event.preventDefault();
    const form = event.currentTarget;
    const read = LIMITS.map(([name, key, , min, max]) => ({
      name,
      key,
      value: parseCount(field(form, name)?.value ?? '', min, max),
    }));
    const bad = read.filter(({ value }) => value === undefined).map(({ name }) => name as string);
    setWrong(bad);
    if (bad[0]) {
      field(form, bad[0])?.focus();
      return;
    }
    void limits.save(...read.map(({ key, value }) => ({ key, value: value! })));
  };

  const submitPrices = (event: SyntheticEvent<HTMLFormElement>) => {
    event.preventDefault();
    const form = event.currentTarget;
    const read = PRICES.map(([name, key]) => ({
      name,
      key,
      value: parsePrice(field(form, name)?.value ?? ''),
    }));
    const bad = read.filter(({ value }) => value === undefined).map(({ name }) => name as string);
    setWrong(bad);
    if (bad[0]) {
      field(form, bad[0])?.focus();
      return;
    }
    void prices.save(...read.map(({ key, value }) => ({ key, value: value! })));
  };

  return (
    <>
      <p>{t('assistant.limits.help')}</p>
      <Spent
        label={t('assistant.limits.today')}
        spent={assistant.dayTokens}
        limit={assistant.dailyTokenLimit}
      />
      <Spent
        label={t('assistant.limits.month')}
        spent={assistant.monthTokens}
        limit={assistant.monthlyTokenLimit}
      />
      <form className={styles['stack']} onSubmit={submitLimits} noValidate>
        {LIMITS.map(([name, , current, min, max]) => (
          <Field
            key={`${name} ${assistant[current]}`}
            label={t(`assistant.limits.${name}`)}
            name={name}
            inputMode="numeric"
            defaultValue={String(assistant[current])}
            autoComplete="off"
            error={
              wrong.includes(name)
                ? t('assistant.limits.error', {
                    min: count(min, i18n.language),
                    max: count(max, i18n.language),
                  })
                : undefined
            }
          />
        ))}
        <Button type="submit" disabled={limits.saving}>
          {t('assistant.limits.save')}
        </Button>
        <span className={styles['muted']} role="status">
          {limits.saved && t('assistant.saved')}
        </span>
        {limits.failure && <ErrorState code={limits.failure} />}
      </form>
      <form className={styles['stack']} onSubmit={submitPrices} noValidate>
        <p>{t('assistant.limits.priceHelp')}</p>
        {PRICES.map(([name, , current]) => (
          <Field
            key={`${name} ${assistant[current]}`}
            label={t(`assistant.limits.${name}`)}
            name={name}
            inputMode="decimal"
            defaultValue={priceText(assistant[current])}
            autoComplete="off"
            error={wrong.includes(name) ? t('assistant.limits.priceError') : undefined}
          />
        ))}
        <Button type="submit" disabled={prices.saving}>
          {t('assistant.limits.savePrices')}
        </Button>
        <span className={styles['muted']} role="status">
          {prices.saved && t('assistant.saved')}
        </span>
        {prices.failure && <ErrorState code={prices.failure} />}
      </form>
    </>
  );
}
