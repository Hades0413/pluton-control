// @vitest-environment jsdom
/** El texto de terceros: con formato, sin ejecutar ni cargar nada, y sin enlaces que saquen de GitHub. */
import { cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { i18n } from '../../i18n';
import es from '../../locales/es.json';
import { createFakeTransport } from '../../transport/fake';
import { TransportContext } from '../../transport/transport';
import { fakeData } from '../../test/fixtures';
import Markdown, { readLink } from './Markdown';

i18n.addResourceBundle('es', 'translation', es);

afterEach(cleanup);

function show(text: string, breaks = false) {
  const transport = createFakeTransport(fakeData());
  const openLink = vi.spyOn(transport, 'openLink');
  const view = render(
    <I18nextProvider i18n={i18n}>
      <TransportContext value={transport}>
        <Markdown text={text} breaks={breaks} />
      </TransportContext>
    </I18nextProvider>,
  );
  return { ...view, openLink, root: view.container };
}

/** Ni un atributo que ejecute, cargue o navegue. */
function expectHarmless(root: HTMLElement) {
  expect(
    root.querySelector(
      'script, style, iframe, object, embed, form, input, img, math, template, link, meta, base, a',
    ),
  ).toBeNull();
  for (const element of root.querySelectorAll('*')) {
    for (const { name, value } of element.attributes) {
      expect(name).not.toMatch(/^on|^src|^href|^action|^style$|^srcdoc/);
      expect(value).not.toMatch(/^\s*(javascript|data|vbscript):/i);
    }
  }
}

describe('third party text', () => {
  it('renders GitHub Markdown', () => {
    const { root } = show(
      '### Impact\n\n**bold** and *soft* `code`\n\n- [x] done\n- [ ] todo\n\n> quoted\n\n| A | B |\n| - | :-: |\n| 1 | 2 |\n\n```\nlet x;\n```',
    );
    expect(root.querySelector('h4')!.textContent).toBe('Impact');
    expect(root.querySelector('strong')!.textContent).toBe('bold');
    expect(root.querySelector('em')!.textContent).toBe('soft');
    expect(root.textContent).toContain('Hecho: done');
    expect(root.textContent).toContain('Pendiente: todo');
    expect(root.querySelector('blockquote')!.textContent.trim()).toBe('quoted');
    expect(root.querySelectorAll('td')).toHaveLength(2);
    expect(root.querySelector('pre code')!.textContent).toBe('let x;\n');
    expect(root.textContent).not.toMatch(/###|\*\*|```/);
  });

  it('lowers headings without skipping levels', () => {
    const { root } = show('# one\n\n### two\n\n#### three\n\n## four');
    expect([...root.querySelectorAll('h4, h5, h6')].map((each) => each.tagName)).toEqual([
      'H4',
      'H5',
      'H6',
      'H5',
    ]);
  });

  it('keeps the folded release notes that Dependabot writes', () => {
    const { root } = show(
      `<details>
<summary>Release notes</summary>
<p><em>Sourced from <a href="https://github.com/example-org/example/releases">example's releases</a>.</em></p>
<blockquote>
<h2>v4.19.1</h2>
<ul>
<li>fix by <a href="https://redirect.github.com/example-org/example/pull/7"><code>#7</code></a></li>
</ul>
</blockquote>
</details>
<br />

[![Dependabot compatibility score](https://dependabot-badges.example.test/x.svg)](https://docs.github.com/x)`,
    );
    expect(root.querySelector('details summary')!.textContent).toBe('Release notes');
    expect(root.querySelector('details li code')!.textContent).toBe('#7');
    expect(root.textContent).toContain('Dependabot compatibility score');
    expect(root.textContent).not.toMatch(/<|>/);
    expectHarmless(root);
  });

  it.each([
    '<script>alert(1)</script>after',
    '<img src=x onerror=alert(1)>after',
    '<a href="javascript:alert(1)">after</a>',
    '[after](javascript:alert(1))',
    '<a href="data:text/html,<script>alert(1)</script>">after</a>',
    '<svg><script>alert(1)</script><a href="https://github.com/x">x</a></svg>after',
    '<iframe src="https://example.test"></iframe>after',
    '<iframe srcdoc="<script>alert(1)</script>">x</iframe>\n\nafter',
    '<div onclick="alert(1)" style="position:fixed" id="root" class="x">after</div>',
    '<form action="https://example.test"><input name=a><button formaction="javascript:x">b</button></form>\n\nafter',
    '<math><mtext><table><mglyph><style><img src=x onerror=alert(1)></style></mglyph></table></mtext></math>\n\nafter',
    '<!-- <img src=x onerror=alert(1)> -->\n\nafter',
    '<meta http-equiv="refresh" content="0;url=https://example.test"><base href="//example.test">\n\nafter',
  ])('is harmless with %s', (text) => {
    const { root } = show(text);
    expectHarmless(root);
    expect(root.textContent).toContain('after');
    expect(root.textContent).not.toContain('alert(1)');
  });

  it('copes with HTML that is never closed', () => {
    const { root } = show('<details><summary>Notes<ul><li>one<b>two');
    expectHarmless(root);
    expect(root.textContent).toContain('one');
    expect(root.textContent).toContain('two');
  });

  it('cuts what is nested too deep or too long, and says so', () => {
    const deep = show(`${'<div>'.repeat(200)}bottom`);
    expect(deep.getByText('El texto sigue en GitHub.')).toBeDefined();
    expect(deep.root.textContent).not.toContain('bottom');
    cleanup();
    const long = show('- item\n'.repeat(5000));
    expect(long.getByText('El texto sigue en GitHub.')).toBeDefined();
    expect(long.root.querySelectorAll('li').length).toBeLessThan(4000);
    cleanup();
    // Ni con anidado que desborde al intérprete se queda la pantalla vacía.
    expect(show(`${'>'.repeat(20_000)} x`).root.textContent).not.toBe('');
  });

  /** Del tamaño máximo que deja pasar el núcleo; sin tope, cada uno colgaba la ventana segundos o para siempre. */
  it.each([
    ['a table', `${'|a'.repeat(2500)}|\n${'|-'.repeat(2500)}|\n${'|\n'.repeat(5000)}`],
    ['emphasis', '_*a '.repeat(5000)],
    ['crossed emphasis', `${'**a_'.repeat(2500)}${'_a**'.repeat(2500)}`],
    [
      'open formats',
      `<div><p>${Array.from({ length: 900 }, (_, i) => `<b ${i}>`).join('')}${'<p>x'.repeat(3000)}`,
    ],
    ['quotes', '<a "'.repeat(5000)],
    ['comments', `x ${'<!--'.repeat(5000)}`],
    ['spaces', `<a ${' '.repeat(19_000)}>x</a>`],
  ])('is not hung by %s', (_, text) => {
    const start = performance.now();
    const { root } = show(text);
    expect(performance.now() - start).toBeLessThan(1500);
    expect(root.textContent).not.toBe('');
    expect(root.querySelectorAll('*').length).toBeLessThan(8000);
  });

  it('reads entities once and keeps the spaces around formats', () => {
    const { root } = show(
      'a &lt;b&gt; &amp;amp; **c** d `x < y && z`\n\n<p>one<p>two<ul><li>1<li>2</ul>',
    );
    expect(root.querySelector('p')!.textContent).toBe('a <b> &amp; c d x < y && z');
    expect(root.querySelectorAll('ul > li')).toHaveLength(2);
    expect(root.querySelector('p p')).toBeNull();
  });

  it('opens only github.com, through the app', async () => {
    const { getByRole, openLink, queryAllByRole, root } = show(
      [
        '[ok](https://github.com/example-org/notes)',
        '[short](https://redirect.github.com/example-org/notes/pull/1)',
        '[trap](https://github.com.evil.test/x)',
        '[userinfo](https://github.com@evil.test/x)',
        '[plain](http://github.com/x)',
        '[relative](/x)',
        '<https://example.test/page>',
      ].join('\n\n'),
    );

    expect(queryAllByRole('button').map((each) => each.textContent)).toEqual(['ok', 'short']);
    expect(root.textContent).toContain('trap (github.com.evil.test)');
    expect(root.textContent).toContain('userinfo (evil.test)');
    expect(root.textContent).toContain('plain (github.com)');
    // El texto ya dice a dónde iba.
    expect(root.textContent).not.toContain('(example.test)');
    fireEvent.click(getByRole('button', { name: 'short' }));
    await waitFor(() =>
      expect(openLink).toHaveBeenCalledWith('https://github.com/example-org/notes/pull/1'),
    );
    expectHarmless(root);
  });

  it('reads links the way the app will', () => {
    expect(readLink('HTTPS://GitHub.com/a').open).toBe('https://github.com/a');
    expect(readLink('https://github.com:8443/a').open).toBeNull();
    expect(readLink('//github.com/a').open).toBeNull();
    expect(readLink('javascript:alert(1)')).toEqual({ open: null, host: '' });
  });

  it('breaks lines where a pull request does', () => {
    expect(show('one\ntwo', true).root.querySelector('br')).not.toBeNull();
  });
});
