/** Las fechas del calendario son días sin hora ni zona: `AAAA-MM-DD`. Se escriben en UTC para que no se corran. */
export function formatDay(date: string, language: string): string {
  const at = new Date(`${date}T00:00:00Z`);
  return Number.isNaN(at.getTime())
    ? date
    : new Intl.DateTimeFormat(language, { dateStyle: 'long', timeZone: 'UTC' }).format(at);
}

/** La clave y el número con los que se dice cuánto falta. */
export function dueKey(daysLeft: number) {
  if (daysLeft === 0) {
    return { key: 'expiry.today' as const, count: 0 };
  }
  return daysLeft > 0
    ? { key: 'expiry.in' as const, count: daysLeft }
    : { key: 'expiry.ago' as const, count: -daysLeft };
}
