// @vitest-environment jsdom
import { cleanup, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { createFakeTransport } from '../../transport/fake';
import { sampleRepoOverview } from '../../transport/overview-samples';

async function openCard(transport = createFakeTransport(fakeData())) {
  const user = userEvent.setup();
  renderApp(transport, '#/repos');
  const [repo] = (await transport.repos()).repos.map((report) => report.repo);
  await user.click(await screen.findByRole('button', { name: new RegExp(repo!.name) }));
  return { transport, repo: repo!, panel: await screen.findByRole('complementary') };
}

afterEach(cleanup);

describe('repository card', () => {
  it('asks for the card only when it is opened, and says what it found', async () => {
    const transport = createFakeTransport(fakeData());
    const { panel } = await openCard(transport);
    const card = within(panel);

    expect(await card.findByText(/TypeScript/)).toBeDefined();
    expect(card.getByText('Otros')).toBeDefined();
    expect(card.getByText('MIT')).toBeDefined();
    expect(card.getByText('214 cambios')).toBeDefined();
    expect(transport.calls.filter((call) => call === 'repoOverview')).toHaveLength(1);
  });

  it('never turns what could not be read into a zero or a «none»', async () => {
    const transport = createFakeTransport(fakeData());
    const [report] = (await transport.repos()).repos;
    transport.data.repoOverview = {
      ...sampleRepoOverview(report!.repo),
      license: null,
      latestRelease: null,
      languages: [],
      contributors: [],
      partial: true,
    };
    const { panel } = await openCard(transport);

    expect(await within(panel).findByText(/No se ha podido leer toda la ficha/)).toBeDefined();
    expect(within(panel).getAllByText('No consta').length).toBeGreaterThanOrEqual(4);
    expect(within(panel).queryByText('Sin licencia')).toBeNull();
  });
});
