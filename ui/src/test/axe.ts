import axe from 'axe-core';

/** El contraste se comprueba sobre los tokens: jsdom no calcula colores. */
export async function accessibilityProblems(element: Element = document.body) {
  const { violations } = await axe.run(element, {
    rules: { 'color-contrast': { enabled: false } },
  });
  return violations.map(({ id, nodes }) => `${id}: ${nodes.map((node) => node.html).join(' ')}`);
}
