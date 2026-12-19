import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it } from 'vitest';

import {
  gate,
  mount,
  requested,
  response,
  serve,
  setupAppTests,
} from '../../../../test/app-harness';

setupAppTests();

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
  await userEvent.click(screen.getByRole('button', { name: 'GitHub' }));
  const row = within(await screen.findByRole('row', { name: /org\/a/ }));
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
  expect(screen.getByText('Artifacts unavailable')).toBeVisible();
  refreshing = true;
  const button = screen.getByRole('button', { name: 'Refresh GitHub storage' });
  await waitFor(() => expect(button).toBeEnabled());
  await user.click(button);
  expect(screen.getByText('Caches 3 KB')).toBeVisible();
  await act(async () => refresh.release(response(usage)));
  expect(await screen.findByText('Artifacts 2 KB')).toBeVisible();
  expect(screen.queryByText(/Incomplete coverage/)).toBeNull();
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
