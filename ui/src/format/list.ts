/** «a, b y c». `Intl.ListFormat` no está en los WebKit más antiguos que admitimos. */
export function joinList(items: readonly string[], and: string): string {
  return items.length < 2
    ? (items[0] ?? '')
    : `${items.slice(0, -1).join(', ')} ${and} ${items.at(-1)}`;
}
