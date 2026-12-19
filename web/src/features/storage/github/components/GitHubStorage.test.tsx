import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';

import {
  gate,
  mount,
  requested,
  response,
  serve,
  setupAppTests,
} from '../../../../test/app-harness';

setupAppTests();
afterEach(() => vi.useRealTimers());

const local = {
  volume: { total: 100, used: 10, available: 90 },
  runners: [],
  downloads: 0,
  archives: [],
};
const usage = { artifacts: 2000, caches: 3000, cache_limit: 5000, messages: [] };

it('reads GitHub usage only when opened, sorts incoming rows and shows only known limits', async () => {
  const slow = gate();
  serve((path) => {
    if (path === '/api/storage/local') return response(local);
    if (path === '/api/storage/github/repositories')
      return response({ repositories: ['org/a', 'org/b'], messages: [] });
    if (path === '/api/storage/github/usage?repository=org%2Fa') return response(usage);
    if (path === '/api/storage/github/usage?repository=org%2Fb') return slow.next();
  });
  mount();
  await userEvent.click(await screen.findByRole('button', { name: 'Storage' }));
  expect(requested((path) => path.includes('/storage/github/'))).toBe(false);
  const github = screen.getByRole('button', { name: 'GitHub' });
  await userEvent.click(github);
  expect(github).toHaveFocus();
  const row = within(await screen.findByRole('row', { name: /org\/a/ }));
  expect(screen.getByText(/Repositories checked 1 of 2.*Loading/)).toBeVisible();
  expect(row.getByText('2 KB')).toBeVisible();
  expect(row.getByText('3 KB')).toBeVisible();
  expect(row.getByRole('meter', { name: 'org/a cache usage' })).toHaveAttribute(
    'aria-valuemax',
    '5000',
  );
  expect(row.getByText('5 KB')).toBeVisible();
  await act(async () => slow.release(response({ ...usage, caches: 8000, cache_limit: null })));
  const large = await screen.findByRole('row', { name: /org\/b.*10 KB/ });
  expect(screen.getAllByRole('row')[1]).toBe(large);
  expect(within(large).queryByRole('meter')).toBeNull();
  expect(screen.getByText(/Artifacts 4 KB/)).toBeVisible();
  expect(screen.getByText('Caches 11 KB')).toBeVisible();
  const summary = within(screen.getByRole('region', { name: 'Measured GitHub storage' }));
  expect(
    summary.getByRole('img', { name: 'Measured storage by type, 15 KB combined' }),
  ).toBeVisible();
  expect(summary.queryByRole('meter')).toBeNull();
  expect(summary.getByText('15 KB measured')).toBeVisible();
});

it('shares the active scope, reports partial results and keeps them visible during refresh', async () => {
  const refresh = gate();
  let refreshing = false;
  serve((path) => {
    if (path === '/api/storage/local') return response(local);
    if (path === '/api/storage/github/repositories?organization=example')
      return response({
        repositories: ['example/build', 'example/other'],
        messages: ['Repository discovery rate limit reached.'],
      });
    if (path === '/api/storage/github/repositories?organization=example&repository=example%2Fbuild')
      return response({ repositories: ['example/build'], messages: [] });
    if (path === '/api/storage/github/usage?repository=example%2Fother') return response(usage);
    if (path === '/api/storage/github/usage?repository=example%2Fbuild') {
      if (refreshing) return refresh.next();
      return response({ ...usage, artifacts: null, messages: ['Check Actions read permissions.'] });
    }
  });
  const user = userEvent.setup();
  mount();
  await user.click(await screen.findByRole('combobox', { name: 'Filter organization' }));
  await user.click(await screen.findByRole('option', { name: /example.*Organization/ }));
  await user.click(screen.getByRole('button', { name: 'Storage' }));
  await user.click(screen.getByRole('button', { name: 'GitHub' }));
  expect(await screen.findByText(/Repository discovery rate limit/)).toBeVisible();
  expect(await screen.findByRole('row', { name: /example\/other/ })).toBeVisible();
  await user.click(screen.getByRole('combobox', { name: 'Filter repository' }));
  await user.click(await screen.findByRole('option', { name: /example\/build/ }));
  expect(await screen.findByText(/Repositories checked 1 of 1.*Incomplete coverage/)).toBeVisible();
  expect(screen.queryByRole('row', { name: /example\/other/ })).toBeNull();
  expect(screen.getByText('Check Actions read permissions.')).toBeVisible();
  expect(screen.getByText(/refresh GitHub storage to retry/)).toBeVisible();
  expect(screen.getByText('Artifacts unavailable')).toBeVisible();
  const summary = within(screen.getByRole('region', { name: 'Measured GitHub storage' }));
  expect(summary.queryByRole('img')).toBeNull();
  refreshing = true;
  const button = screen.getByRole('button', { name: 'Refresh GitHub storage' });
  await waitFor(() => expect(button).toBeEnabled());
  await user.click(button);
  expect(screen.getByText('Caches 3 KB')).toBeVisible();
  await act(async () => refresh.release(response(usage)));
  expect(await screen.findByText('Artifacts 2 KB')).toBeVisible();
  expect(screen.queryByText(/Incomplete coverage/)).toBeNull();
  expect(
    summary.getByRole('img', { name: 'Measured storage by type, 5 KB combined' }),
  ).toBeVisible();
});

it('limits concurrent scans and loads additional repositories only on request', async () => {
  const repositories = Array.from({ length: 21 }, (_, index) => 'org/repo-' + index);
  const first = [gate(), gate(), gate(), gate()];
  let reads = 0;
  serve((path) => {
    if (path === '/api/storage/local') return response(local);
    if (path === '/api/storage/github/repositories')
      return response({ repositories, messages: [] });
    if (path.startsWith('/api/storage/github/usage?')) {
      const hold = first[reads++];
      if (hold) return hold.next();
      return response(usage);
    }
  });
  mount();
  await userEvent.click(await screen.findByRole('button', { name: 'Storage' }));
  await userEvent.click(screen.getByRole('button', { name: 'GitHub' }));
  await waitFor(() => expect(reads).toBe(4));
  await act(async () => first.forEach((item) => item.release(response(usage))));
  expect(
    await screen.findByText(/Repositories checked 20 of 21.*Incomplete coverage/),
  ).toBeVisible();
  expect(reads).toBe(20);
  await userEvent.click(screen.getByRole('button', { name: 'Load more repositories' }));
  expect(await screen.findByText('Repositories checked 21 of 21')).toBeVisible();
  expect(reads).toBe(21);
  expect(screen.queryByRole('button', { name: 'Load more repositories' })).toBeNull();
});

const artifact = {
  id: '9007199254740993',
  name: 'release',
  bytes: 126,
  date: '2026-01-01T00:00:00Z',
};
const cache = {
  id: '2',
  name: 'dependencies',
  bytes: 127,
  ref: 'refs/heads/main',
  date: '2026-02-01T00:00:00Z',
};

it('loads details only on expansion, separates duplicate names and removes details on scope change', async () => {
  const slow = gate();
  serve((path) => {
    if (path === '/api/storage/local') return response(local);
    if (path.startsWith('/api/storage/github/repositories')) {
      if (path.includes('&repository='))
        return response({ repositories: ['example/build'], messages: [] });
      return response({ repositories: ['example/build', 'example/other'], messages: [] });
    }
    if (path.startsWith('/api/storage/github/usage?')) return response(usage);
    if (path === '/api/storage/github/items?repository=example%2Fbuild')
      return response({
        artifacts: { items: [artifact], error: null },
        caches: { items: [cache], error: null },
      });
    if (path === '/api/storage/github/items?repository=example%2Fother') return slow.next();
  });
  const user = userEvent.setup();
  mount();
  await user.click(await screen.findByRole('combobox', { name: 'Filter organization' }));
  await user.click(await screen.findByRole('option', { name: /example.*Organization/ }));
  await user.click(screen.getByRole('button', { name: 'Storage' }));
  await user.click(screen.getByRole('button', { name: 'GitHub' }));
  const build = await screen.findByRole('button', { name: 'example/build' });
  expect(requested((path) => path.includes('/storage/github/items'))).toBe(false);
  await user.click(build);
  const first = within(await screen.findByRole('region', { name: 'Items in example/build' }));
  expect(await first.findByText('release')).toBeVisible();
  expect(first.getByText('126 B')).toBeVisible();
  expect(first.getByText('dependencies')).toBeVisible();
  expect(first.getByText('127 B')).toBeVisible();
  expect(first.getByText('refs/heads/main')).toBeVisible();
  expect(first.getByText(/Created/)).toHaveAttribute('dateTime', artifact.date);
  expect(first.getByText(/Last accessed/)).toHaveAttribute('dateTime', cache.date);
  expect(requested((path) => path.includes('/items?repository=example%2Fother'))).toBe(false);
  await user.click(screen.getByRole('button', { name: 'example/other' }));
  expect(
    await screen.findByRole('status', { name: 'Loading items in example/other' }),
  ).toBeVisible();
  await act(async () =>
    slow.release(
      response({
        artifacts: { items: [{ ...artifact, bytes: 341 }], error: 'Rate limit reached.' },
        caches: { items: [], error: 'Check Actions read permissions.' },
      }),
    ),
  );
  const second = within(await screen.findByRole('region', { name: 'Items in example/other' }));
  expect(await second.findByText('release')).toBeVisible();
  expect(second.getByText('341 B')).toBeVisible();
  expect(first.queryByText('341 B')).toBeNull();
  expect(second.getByText(/Incomplete.*Rate limit/)).toBeVisible();
  expect(second.getByText(/Check Actions read/)).toBeVisible();
  expect(second.queryByText('No caches')).toBeNull();
  await user.click(second.getByRole('button', { name: 'Refresh items' }));
  expect(second.getByText('Refreshing items…')).toBeVisible();
  await act(async () =>
    slow.release(
      response({
        artifacts: { items: [], error: null },
        caches: { items: [], error: null },
      }),
    ),
  );
  expect(await second.findByText('No caches')).toBeVisible();
  expect(second.queryByRole('button', { name: 'Refresh items' })).toBeNull();
  await user.click(screen.getByRole('combobox', { name: 'Filter repository' }));
  await user.click(await screen.findByRole('option', { name: /example\/build/ }));
  expect(await screen.findByText(/Repositories checked 1 of 1/)).toBeVisible();
  expect(screen.queryByText('341 B')).toBeNull();
  expect(screen.queryByRole('region', { name: 'Items in example/other' })).toBeNull();
});

it('filters only items strictly older than the selected age without changing inventory or selecting rows', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(1775001600000);
  serve((path) => {
    if (path === '/api/storage/local') return response(local);
    if (path === '/api/storage/github/repositories')
      return response({ repositories: ['org/a'], messages: [] });
    if (path === '/api/storage/github/usage?repository=org%2Fa') return response(usage);
    if (path === '/api/storage/github/items?repository=org%2Fa')
      return response({
        artifacts: {
          items: [
            { ...artifact, date: '2026-03-25T00:00:00Z' },
            { ...artifact, id: '4', name: 'bundle', date: '2026-03-24T23:59:59.999Z' },
            { ...artifact, id: '5', name: 'unknown', date: null },
          ],
          error: null,
        },
        caches: {
          items: [
            { ...cache, date: '2026-03-02T00:00:00Z' },
            { ...cache, id: '6', name: 'toolchain', date: '2026-01-01T00:00:00Z' },
            { ...cache, id: '7', name: 'legacy', date: '2025-12-31T23:59:59.999Z' },
          ],
          error: null,
        },
      });
  });
  const user = userEvent.setup();
  mount();
  await user.click(await screen.findByRole('button', { name: 'Storage' }));
  await user.click(screen.getByRole('button', { name: 'GitHub' }));
  await user.click(await screen.findByRole('button', { name: 'org/a' }));
  const age = await screen.findByRole('combobox', { name: 'Item age' });
  expect(age).toHaveValue('0');
  expect(screen.getByText('unknown')).toBeVisible();
  await user.selectOptions(age, '7');
  expect(screen.queryByText('unknown')).toBeNull();
  expect(screen.queryByText('release')).toBeNull();
  expect(screen.getByText('bundle')).toBeVisible();
  expect(screen.getByText('dependencies')).toBeVisible();
  await user.selectOptions(age, '30');
  expect(screen.queryByText('dependencies')).toBeNull();
  expect(screen.getByText('No matching artifacts')).toBeVisible();
  expect(screen.getByText('toolchain')).toBeVisible();
  await user.selectOptions(age, '90');
  expect(screen.queryByText('toolchain')).toBeNull();
  expect(screen.getByText('legacy')).toBeVisible();
  expect(screen.getByText('Artifacts 2 KB')).toBeVisible();
  expect(screen.queryByRole('checkbox', { checked: true })).toBeNull();
  await user.selectOptions(age, '0');
  expect(screen.getByText('release')).toBeVisible();
});

it('offers a failed summary retry and keeps readable usage on a later refresh failure', async () => {
  let rejected = true;
  serve((path) => {
    if (path === '/api/storage/local') return response(local);
    if (path === '/api/storage/github/repositories')
      return response({ repositories: ['org/a'], messages: [] });
    if (path.startsWith('/api/storage/github/usage?')) {
      if (rejected) return response({ error: 'Request interrupted.' }, 500);
      return response(usage);
    }
  });
  mount();
  await userEvent.click(await screen.findByRole('button', { name: 'Storage' }));
  await userEvent.click(screen.getByRole('button', { name: 'GitHub' }));
  const first = await screen.findByRole('alert');
  expect(within(first).getByText('Request interrupted.')).toBeVisible();
  rejected = false;
  await userEvent.click(within(first).getByRole('button', { name: 'Retry' }));
  expect(await screen.findByText('Artifacts 2 KB')).toBeVisible();
  rejected = true;
  await userEvent.click(screen.getByRole('button', { name: 'Refresh GitHub storage' }));
  expect(await screen.findByRole('button', { name: 'Update failed' })).toBeVisible();
  expect(screen.getByText(/Repositories checked 1 of 1.*Incomplete coverage/)).toBeVisible();
  expect(screen.getByText('Artifacts 2 KB')).toBeVisible();
});
