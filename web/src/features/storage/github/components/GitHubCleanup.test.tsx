import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it } from 'vitest';

import { gate, mount, response, serve, setupAppTests } from '../../../../test/app-harness';

setupAppTests();
afterEach(() => {
  sessionStorage.clear();
});

const access = 'k'.repeat(43);
const id = '9007199254740993';
const entry = { id, name: 'release', date: '2020-01-01T00:00:00Z', bytes: 1000 };
const artifact = { repository: 'org/a', kind: 'artifact', id };
const cache = { repository: 'org/a', kind: 'cache', id };
const other = { repository: 'org/b', kind: 'cache', id };
const name = 'org/a · Artifact #' + id + ' · release';

async function openGitHub(
  host: boolean,
  cacheResult = { status: 'skipped', message: 'Item changed.' },
) {
  if (host) sessionStorage.setItem('mactions.storage.session', access);
  history.replaceState(null, '', '#/storage');
  const requests: unknown[] = [];
  serve((path, options) => {
    if (path === '/api/storage/local')
      return response({
        volume: { total: 100, used: 10, available: 90 },
        runners: [],
        downloads: 0,
        archives: [],
      });
    if (path.startsWith('/api/storage/github/repositories'))
      return response({ repositories: ['org/a', 'org/b'], messages: [] });
    if (path.startsWith('/api/storage/github/usage?')) {
      let artifacts = 1000;
      if (requests.length && path.endsWith('%2Fa')) artifacts = 0;
      return response({ artifacts, caches: 2000, cache_limit: null, messages: [] });
    }
    if (path.startsWith('/api/storage/github/items?')) {
      const artifacts = [entry];
      if (requests.length && path.endsWith('%2Fa')) artifacts.pop();
      const caches = [
        { ...entry, ref: 'refs/heads/main' },
        { ...entry, id: '3', date: null },
      ];
      if (requests.length > 1 && path.endsWith('%2Fb')) caches.shift();
      return response({
        artifacts: { items: artifacts, error: null },
        caches: { items: caches, error: null },
      });
    }
    if (path === '/api/storage/github/cleanup') {
      requests.push(JSON.parse(String(options?.body)));
      if (requests.length === 1)
        return response({
          results: [
            { ...other, status: 'failed', message: 'Check Actions write permissions.' },
            { ...artifact, status: 'deleted', message: '' },
            { ...cache, ...cacheResult },
          ],
        });
      return response({ results: [{ ...other, status: 'deleted', message: '' }] });
    }
  });
  mount();
  const user = userEvent.setup();
  await user.click(await screen.findByRole('button', { name: 'GitHub' }));
  await user.click(await screen.findByRole('button', { name: 'org/a' }));
  await screen.findByText('refs/heads/main');
  return { user, requests };
}

it('previews only selected identities across repositories, warns about artifacts and cancels safely', async () => {
  const { user, requests } = await openGitHub(true);
  const review = screen.getByRole('button', { name: 'Review cleanup' });
  expect(review).toBeDisabled();
  await user.click(screen.getByRole('checkbox', { name }));
  await user.click(screen.getByRole('button', { name: 'org/a' }));
  await user.click(screen.getByRole('button', { name: 'org/b' }));
  await user.click(await screen.findByRole('checkbox', { name: 'Select visible caches in org/b' }));
  await user.click(review);
  const dialog = within(screen.getByRole('dialog'));
  expect(dialog.getByText('3 items · Estimated space: 3 KB')).toBeVisible();
  expect(dialog.getByText(name)).toBeVisible();
  expect(dialog.getByText(/org\/b · Cache #9007199254740993 · release.*main/)).toBeVisible();
  expect(dialog.getByText(/org\/b · Cache #3 · release/)).toBeVisible();
  expect(dialog.queryByText(/org\/a · Cache/)).toBeNull();
  expect(dialog.getByText(/Deleted artifacts cannot be restored/)).toBeVisible();
  await user.click(dialog.getByRole('button', { name: 'Cancel' }));
  expect(requests).toEqual([]);
});

it('reflects only visible caches in the group checkbox while keeping hidden selections', async () => {
  const { user } = await openGitHub(true);
  const age = screen.getByRole('combobox', { name: 'Item age' });
  const group = screen.getByRole('checkbox', { name: 'Select visible caches in org/a' });
  await user.click(screen.getByRole('checkbox', { name: /Cache #3 / }));
  expect(group).toHaveProperty('indeterminate', true);
  await user.selectOptions(age, '7');
  expect(screen.queryByRole('checkbox', { name: /Cache #3 / })).toBeNull();
  expect(screen.getByText('1 selected')).toBeVisible();
  expect(group).not.toBeChecked();
  expect(group).toHaveProperty('indeterminate', false);
  await user.click(group);
  expect(group).toBeChecked();
  await user.selectOptions(age, '0');
  expect(screen.getByRole('checkbox', { name: /Cache #3 / })).toBeChecked();
  expect(screen.getByRole('checkbox', { name: /Cache #9007199254740993/ })).toBeChecked();
  expect(screen.getByRole('checkbox', { name })).not.toBeChecked();
});

it('excludes unconfirmed GitHub deletions when retrying explicit failures', async () => {
  const message = 'GitHub did not confirm deletion. Refresh and check the item.';
  const { user, requests } = await openGitHub(true, { status: 'unknown', message });
  await user.click(screen.getByRole('checkbox', { name: /org\/a · Cache #9007199254740993/ }));
  await user.click(screen.getByRole('button', { name: 'org/b' }));
  await user.click(
    await screen.findByRole('checkbox', { name: /org\/b · Cache #9007199254740993/ }),
  );
  await user.click(screen.getByRole('button', { name: 'Review cleanup' }));
  await user.click(screen.getByRole('button', { name: 'Delete selected' }));
  const results = within(await screen.findByRole('region', { name: 'Cleanup results' }));
  expect(results.getByText('Unknown')).toBeVisible();
  expect(results.getByText(message)).toBeVisible();
  await user.click(results.getByRole('button', { name: 'Retry failed' }));
  const dialog = within(screen.getByRole('dialog'));
  expect(dialog.queryByText(/org\/a/)).toBeNull();
  await user.click(dialog.getByRole('button', { name: 'Delete selected' }));
  expect(requests).toEqual([
    { access, confirm: true, items: [cache, other] },
    { access, confirm: true, items: [other] },
  ]);
  expect(await results.findByText('Deleted')).toBeVisible();
  expect(results.getByText('Unknown')).toBeVisible();
});

it('keeps remote clients read-only while showing GitHub details', async () => {
  await openGitHub(false);
  expect(screen.getByText(/Read-only/)).toBeVisible();
  expect(screen.queryByRole('checkbox')).toBeNull();
  expect(screen.queryByRole('button', { name: 'Review cleanup' })).toBeNull();
});

it('refreshes affected items and summaries and retries only failed identities across matching IDs', async () => {
  const { user, requests } = await openGitHub(true);
  await user.click(screen.getByRole('checkbox', { name }));
  const first = within(screen.getByRole('region', { name: 'Items in org/a' }));
  await user.click(first.getByRole('checkbox', { name: /Cache #9007199254740993/ }));
  await user.click(screen.getByRole('button', { name: 'org/b' }));
  const second = within(await screen.findByRole('region', { name: 'Items in org/b' }));
  await user.selectOptions(second.getByRole('combobox', { name: 'Item age' }), '7');
  await user.click(second.getByRole('checkbox', { name: 'Select visible caches in org/b' }));
  await user.selectOptions(second.getByRole('combobox', { name: 'Item age' }), '0');
  expect(second.getByRole('checkbox', { name: /Cache #3 / })).not.toBeChecked();
  await user.click(screen.getByRole('button', { name: 'Review cleanup' }));
  await user.click(screen.getByRole('button', { name: 'Delete selected' }));
  expect(requests).toEqual([{ access, confirm: true, items: [artifact, cache, other] }]);
  const results = within(await screen.findByRole('region', { name: 'Cleanup results' }));
  expect(results.getByText('Deleted')).toBeVisible();
  expect(results.getByText('Skipped')).toBeVisible();
  expect(results.getByText('Check Actions write permissions.')).toBeVisible();
  expect(await first.findByText('No artifacts')).toBeVisible();
  expect(first.queryByRole('checkbox', { name: 'Select visible artifacts in org/a' })).toBeNull();
  expect(await screen.findByText('Artifacts 1 KB')).toBeVisible();
  expect(screen.getByText('0 selected')).toBeVisible();
  await user.click(second.getByRole('checkbox', { name: /Cache #9007199254740993/ }));
  await user.click(second.getByRole('checkbox', { name: /Cache #3 / }));
  await user.click(results.getByRole('button', { name: 'Retry failed' }));
  const dialog = within(screen.getByRole('dialog'));
  expect(dialog.queryByText(/org\/a/)).toBeNull();
  expect(dialog.queryByText(/Deleted artifacts/)).toBeNull();
  expect(dialog.getByText(/org\/b · Cache #9007199254740993/)).toBeVisible();
  await user.click(dialog.getByRole('button', { name: 'Delete selected' }));
  expect(requests[1]).toEqual({ access, confirm: true, items: [other] });
  expect(await results.findAllByText('Deleted')).toHaveLength(2);
  expect(results.getByText('Skipped')).toBeVisible();
  expect(second.queryByText('refs/heads/main')).toBeNull();
  expect(results.queryByRole('button', { name: 'Retry failed' })).toBeNull();
  await user.click(screen.getByRole('button', { name: 'Review cleanup' }));
  const next = within(screen.getByRole('dialog'));
  expect(next.getByText(/Cache #3 /)).toBeVisible();
  expect(next.queryByText(/Cache #9007199254740993/)).toBeNull();
});

it('requires a fresh inventory before selecting an uncertain deletion again', async () => {
  const { user } = await openGitHub(true);
  const refresh = gate();
  let failed = true;
  serve((path) => {
    if (path === '/api/storage/github/cleanup') throw new TypeError('Connection lost');
    if (path.startsWith('/api/storage/github/usage?'))
      return response({ artifacts: 1000, caches: 0, cache_limit: null, messages: [] });
    if (path.startsWith('/api/storage/github/items?')) {
      if (failed) return refresh.next();
      return response({
        artifacts: { items: [entry], error: null },
        caches: { items: [], error: null },
      });
    }
  });
  const item = screen.getByRole('checkbox', { name });
  const group = screen.getByRole('checkbox', { name: 'Select visible artifacts in org/a' });
  await user.click(item);
  await user.click(screen.getByRole('button', { name: 'Review cleanup' }));
  await user.click(screen.getByRole('button', { name: 'Delete selected' }));
  expect(await screen.findByText('Unknown')).toBeVisible();
  expect(item).not.toBeChecked();
  expect(item).toBeDisabled();
  expect(group).toBeDisabled();
  expect(screen.queryByRole('button', { name: 'Retry failed' })).toBeNull();
  await act(async () => refresh.release(response({ error: 'Request interrupted.' }, 500)));
  await screen.findByRole('button', { name: 'Update failed' });
  expect(item).toBeDisabled();
  expect(group).toBeDisabled();
  failed = false;
  await user.click(screen.getByRole('button', { name: 'Retry' }));
  await waitFor(() => expect(item).toBeEnabled());
  expect(item).not.toBeChecked();
  expect(group).toBeEnabled();
});

it('keeps cleanup results with their GitHub scope across view changes', async () => {
  const { user } = await openGitHub(true);
  await user.click(screen.getByRole('checkbox', { name }));
  await user.click(screen.getByRole('button', { name: 'Review cleanup' }));
  await user.click(screen.getByRole('button', { name: 'Delete selected' }));
  await screen.findByRole('region', { name: 'Cleanup results' });
  await user.click(screen.getByRole('button', { name: 'Local' }));
  await screen.findByRole('region', { name: 'Local storage' });
  expect(screen.queryByRole('region', { name: 'Cleanup results' })).toBeNull();
  await user.click(screen.getByRole('button', { name: 'GitHub' }));
  const results = within(await screen.findByRole('region', { name: 'Cleanup results' }));
  expect(results.getByText(name)).toBeVisible();
  await user.click(screen.getByRole('combobox', { name: 'Filter organization' }));
  await user.click(await screen.findByRole('option', { name: /example.*Organization/ }));
  expect(screen.queryByRole('region', { name: 'Cleanup results' })).toBeNull();
});
