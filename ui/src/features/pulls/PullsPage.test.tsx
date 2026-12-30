// @vitest-environment jsdom
import { cleanup, fireEvent, screen, within } from '@testing-library/react';
import axe from 'axe-core';
import { afterEach, describe, expect, it } from 'vitest';
import type { PullItem } from '../../bindings/PullItem';
import { pullDetail } from '../../test/details';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { createFakeTransport } from '../../transport/fake';
import { entries, filterPulls, groupOf, NO_FILTERS, packageOf } from './pulls';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

const pull = (number: number, extra: Partial<PullItem> = {}): PullItem => ({
  repo: { id: '10', owner: 'example-user', name: 'alpha' },
  number,
  title: `Change ${number}`,
  author: 'example-dev',
  bot: false,
  draft: false,
  branch: 'feature/example',
  ci: 'passing',
  url: 'https://github.com/example-user/alpha/pull/1',
  createdAt: 1_790_000_000,
  ...extra,
});

const bump = (number: number, repo: string) =>
  pull(number, {
    bot: true,
    author: 'dependabot[bot]',
    title: 'Bump example-package from 1.0.0 to 1.1.0',
    repo: { id: repo, owner: 'example-user', name: `repo-${repo}` },
  });

describe('pull request grouping', () => {
  it('groups by what to do, drafts apart', () => {
    expect(groupOf(pull(1))).toBe('ready');
    expect(groupOf(pull(1, { draft: true, ci: 'failing' }))).toBe('draft');
    expect(groupOf(pull(1, { ci: 'failing' }))).toBe('failing');
    expect(groupOf(pull(1, { ci: 'inconclusive' }))).toBe('noCi');
  });

  it('joins automatic ones of the same package and counts repositories', () => {
    const found = entries([bump(1, '1'), pull(2), bump(3, '2'), bump(4, '2')]);
    expect(found.map((each) => each.kind)).toEqual(['package', 'pull']);
    expect(found[0]).toMatchObject({ name: 'example-package', repos: 2 });
    // Una persona con el mismo título no se agrupa.
    expect(packageOf(pull(1, { title: 'Bump x from 1 to 2' }))).toBeNull();
    expect(entries([bump(1, '1')]).map((each) => each.kind)).toEqual(['pull']);
  });

  it('filters by author, repository and text', () => {
    const items = [pull(1), bump(2, '3')];
    expect(filterPulls(items, { ...NO_FILTERS, author: 'bots' })).toEqual([items[1]]);
    expect(filterPulls(items, { ...NO_FILTERS, repo: '10' })).toEqual([items[0]]);
    expect(filterPulls(items, { ...NO_FILTERS, search: '#2' })).toEqual([items[1]]);
  });
});

describe('pull requests page', () => {
  it('lists them by group and opens the usual detail', async () => {
    const data = fakeData();
    data.pullRequest = pullDetail(1_790_000_000);
    const transport = createFakeTransport(data);
    renderApp(transport, '#/pulls');

    expect(await screen.findByRole('heading', { name: /^Listos para revisar/ })).toBeDefined();
    expect(screen.getByRole('heading', { name: /^Con la CI rota/ })).toBeDefined();
    const { violations } = await axe.run(document.body, {
      rules: { 'color-contrast': { enabled: false } },
    });
    expect(violations.map(({ id }) => id)).toEqual([]);

    fireEvent.click(screen.getByRole('button', { name: /^example-package: / }));
    fireEvent.click(screen.getByRole('button', { name: 'Add search filters' }));
    const panel = within(screen.getByRole('complementary', { name: 'Add search filters' }));
    expect(await panel.findByText('Archivos cambiados')).toBeDefined();
    expect(transport.calls).toContain('pullRequest');
  }, 30_000);

  it('offers to clear filters that leave nothing', async () => {
    renderApp(createFakeTransport(fakeData()), '#/pulls');
    fireEvent.change(await screen.findByRole('searchbox', { name: 'Buscar' }), {
      target: { value: 'nada de esto' },
    });
    fireEvent.click(await screen.findByRole('button', { name: 'Quitar los filtros' }));
    expect(await screen.findByRole('heading', { name: /^Listos para revisar/ })).toBeDefined();
  });
});
