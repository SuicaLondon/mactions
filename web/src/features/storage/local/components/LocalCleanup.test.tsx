import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';

import { gate, mount, response, serve, setupAppTests } from '../../../../test/app-harness';

const access = vi.hoisted(() => vi.fn<() => string | undefined>());
vi.mock('../../session/access', () => ({ startStorageAccess: vi.fn(), storageAccess: access }));
setupAppTests();

const archives = [
  { kind: 'download', id: 'first', name: 'actions-runner-osx-arm64-2.328.0.tar.gz', bytes: 2000 },
  { kind: 'download', id: 'second', name: 'actions-runner-osx-arm64-2.329.0.tar.gz', bytes: 1000 },
];
const inventory = {
  volume: { total: 200_000_000_000, used: 150_000_000_000, available: 50_000_000_000 },
  runners: [],
  downloads: 3005,
  archives,
  downloads_incomplete: false,
  incomplete: false,
};

it('offers only a read-only download inventory without local authorization', async () => {
  access.mockReturnValue(undefined);
  window.history.replaceState(null, '', '#/storage');
  serve((path) => {
    if (path === '/api/storage/local') return response(inventory);
  });
  mount();
  expect(await screen.findByText(archives[0].name)).toBeVisible();
  expect(screen.getByText('5 B in other or incomplete downloads.')).toBeVisible();
  expect(screen.getByText(/read.only/i)).toBeVisible();
  expect(screen.queryByRole('checkbox')).toBeNull();
  expect(screen.queryByRole('button', { name: 'Review cleanup' })).toBeNull();
});

it('previews only selected archives, cancels safely and retries only failures after refreshing', async () => {
  access.mockReturnValue('host-proof');
  window.history.replaceState(null, '', '#/storage');
  const requests: unknown[] = [];
  let scans = 0;
  const third = {
    kind: 'download',
    id: 'third',
    name: 'actions-runner-osx-x64-2.327.0.tar.gz',
    bytes: 5,
  };
  serve((path, options) => {
    if (path === '/api/storage/local') {
      scans++;
      if (requests.length === 0) return response({ ...inventory, archives: [...archives, third] });
      if (requests.length === 1)
        return response({ ...inventory, archives: [archives[1]], downloads: 1000 });
      return response({ ...inventory, archives: [], downloads: 0 });
    }
    if (path === '/api/storage/cleanup') {
      requests.push(JSON.parse(String(options?.body)));
      if (requests.length === 1)
        return response({
          results: [
            { id: 'first', status: 'deleted', message: '' },
            { id: 'second', status: 'failed', message: 'Download in progress.' },
            { id: 'third', status: 'skipped', message: 'Archive changed.' },
          ],
        });
      return response({ results: [{ id: 'second', status: 'deleted', message: '' }] });
    }
  });
  mount();
  const user = userEvent.setup();
  const review = await screen.findByRole('button', { name: 'Review cleanup' });
  expect(review).toBeDisabled();
  const first = screen.getByRole('checkbox', { name: archives[0].name });
  expect(first).not.toBeChecked();
  await user.click(first);
  await user.click(review);
  const preview = within(screen.getByRole('dialog'));
  expect(preview.getByText(archives[0].name)).toBeVisible();
  expect(preview.queryByText(archives[1].name)).toBeNull();
  expect(preview.getByText(/1 item · Estimated space: 2 KB/)).toBeVisible();
  await user.click(preview.getByRole('button', { name: 'Cancel' }));
  expect(requests).toEqual([]);
  await user.click(screen.getByRole('checkbox', { name: 'Select all completed archives' }));
  await user.click(review);
  const all = within(screen.getByRole('dialog'));
  expect(all.getByText(/3 items · Estimated space: 3 KB/)).toBeVisible();
  expect(requests).toEqual([]);
  await user.click(all.getByRole('button', { name: 'Delete selected' }));
  expect(await screen.findByText('Download in progress.')).toBeVisible();
  expect(screen.getByText('Archive changed.')).toBeVisible();
  expect(screen.getByText('Deleted')).toBeVisible();
  expect(scans).toBe(2);
  expect(requests).toEqual([
    {
      confirm: true,
      access: 'host-proof',
      items: [...archives, third].map(({ kind, id }) => ({ kind, id })),
    },
  ]);
  await user.click(screen.getByRole('button', { name: 'Retry failed' }));
  const retry = within(screen.getByRole('dialog'));
  expect(retry.queryByText(archives[0].name)).toBeNull();
  expect(retry.getByText(archives[1].name)).toBeVisible();
  await user.click(retry.getByRole('button', { name: 'Delete selected' }));
  expect(await screen.findByText('No completed runner archives')).toBeVisible();
  expect(requests[1]).toEqual({
    confirm: true,
    access: 'host-proof',
    items: [{ kind: 'download', id: 'second' }],
  });
  expect(scans).toBe(3);
  expect(screen.getAllByText('Deleted')).toHaveLength(2);
  expect(screen.getByText('Archive changed.')).toBeVisible();
  expect(screen.queryByRole('button', { name: 'Retry failed' })).toBeNull();
});

it.each(['lost connection', 'gateway timeout'])(
  'keeps unverifiable results out of retry after a %s',
  async (failure) => {
    access.mockReturnValue('host-proof');
    window.history.replaceState(null, '', '#/storage');
    serve((path) => {
      if (path === '/api/storage/local') return response(inventory);
      if (path === '/api/storage/cleanup') {
        if (failure === 'gateway timeout') return response({ error: 'Gateway timeout' }, 504);
        throw new TypeError('Lost connection');
      }
    });
    mount();
    await userEvent.click(await screen.findByRole('checkbox', { name: archives[0].name }));
    await userEvent.click(screen.getByRole('button', { name: 'Review cleanup' }));
    await userEvent.click(screen.getByRole('button', { name: 'Delete selected' }));
    expect(await screen.findByText('Unknown')).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Retry failed' })).toBeNull();
    expect(screen.getByRole('alert', { name: 'Storage cleanup needs attention' })).toBeVisible();
  },
);

it('keeps per-item results and retry available after browser Back during cleanup', async () => {
  access.mockReturnValue('host-proof');
  window.history.replaceState(null, '', '#/runners');
  const pending = gate();
  serve((path) => {
    if (path === '/api/storage/local') return response(inventory);
    if (path === '/api/storage/cleanup') return pending.next();
  });
  mount();
  const user = userEvent.setup();
  await user.click(await screen.findByRole('button', { name: 'Storage' }));
  await user.click(await screen.findByRole('checkbox', { name: 'Select all completed archives' }));
  await user.click(screen.getByRole('button', { name: 'Review cleanup' }));
  await user.click(screen.getByRole('button', { name: 'Delete selected' }));
  expect(screen.getByRole('button', { name: 'Deleting…' })).toBeDisabled();
  act(() => window.history.back());
  await screen.findByRole('button', { name: 'Details for build-mac-1' });
  act(() => window.history.forward());
  expect(await screen.findByRole('button', { name: 'Deleting…' })).toBeDisabled();
  act(() => window.history.back());
  await screen.findByRole('button', { name: 'Details for build-mac-1' });
  await act(async () =>
    pending.release(
      response({
        results: [
          { id: 'first', status: 'deleted', message: '' },
          { id: 'second', status: 'failed', message: 'Download in progress.' },
        ],
      }),
    ),
  );
  act(() => window.history.forward());
  const results = within(await screen.findByRole('region', { name: 'Cleanup results' }));
  expect(results.getByText('Deleted')).toBeVisible();
  expect(results.getByText('Download in progress.')).toBeVisible();
  await user.click(results.getByRole('button', { name: 'Retry failed' }));
  const retry = within(screen.getByRole('dialog'));
  expect(retry.getByText(archives[1].name)).toBeVisible();
  expect(retry.queryByText(archives[0].name)).toBeNull();
});

it('blocks local reselection after an unknown deletion until a successful scan', async () => {
  access.mockReturnValue('host-proof');
  window.history.replaceState(null, '', '#/storage');
  const refresh = gate();
  let needsRefresh = false;
  serve((path) => {
    if (path === '/api/storage/local') {
      if (needsRefresh) return refresh.next();
      return response(inventory);
    }
    if (path === '/api/storage/cleanup') {
      needsRefresh = true;
      throw new TypeError('Connection lost');
    }
  });
  mount();
  const user = userEvent.setup();
  const item = await screen.findByRole('checkbox', { name: archives[0].name });
  const group = screen.getByRole('checkbox', { name: 'Select all completed archives' });
  const review = screen.getByRole('button', { name: 'Review cleanup' });
  await user.click(item);
  await user.click(review);
  await user.click(screen.getByRole('button', { name: 'Delete selected' }));
  expect(await screen.findByText('Unknown')).toBeVisible();
  expect(item).toBeDisabled();
  expect(group).toBeDisabled();
  await act(async () => refresh.release(response({ error: 'Request interrupted.' }, 500)));
  await screen.findByRole('button', { name: 'Update failed' });
  expect(item).toBeDisabled();
  expect(group).toBeDisabled();
  expect(review).toBeDisabled();
  needsRefresh = false;
  await user.click(screen.getByRole('button', { name: 'Retry' }));
  await waitFor(() => expect(item).toBeEnabled());
  expect(item).not.toBeChecked();
  expect(group).toBeEnabled();
  expect(review).toBeDisabled();
});
