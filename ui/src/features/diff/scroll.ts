/**
 * Desplaza solo su caja. `scrollIntoView` movería además todo lo que la envuelve, también lo que no enseña barra, y el
 * visor se iría hacia arriba sin forma de volver.
 */
export function scrollWithin(
  box: Element | null | undefined,
  target: Element | null | undefined,
  where: 'start' | 'center' | 'nearest',
) {
  if (!box || !target) {
    return;
  }
  const outer = box.getBoundingClientRect();
  const inner = target.getBoundingClientRect();
  if (where === 'start') {
    box.scrollTop += inner.top - outer.top;
  } else if (where === 'center') {
    box.scrollTop += inner.top - outer.top - (outer.height - inner.height) / 2;
  } else if (inner.top < outer.top) {
    box.scrollTop += inner.top - outer.top;
  } else if (inner.bottom > outer.bottom) {
    box.scrollTop += inner.bottom - outer.bottom;
  }
}
