import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';

import { mount, response, serve, setupAppTests } from '../../../../test/app-harness';

const access = vi.hoisted(() => vi.fn<() => string | undefined>());
vi.mock('../../session/access', () => ({ startStorageAccess: vi.fn(), storageAccess: access }));
setupAppTests();

function runner(id: number, stopped = true) {
  return {
    id,
    name: 'Mini ' + id,
    stopped,
    installation: 100,
    workspaces: 3500,
    temporary: 0,
    logs: 0,
    incomplete: false,
    projects: [
      { directory: 'api', repository: 'org/api', bytes: 1000, id: id + '-api' },
      { directory: 'web', repository: 'org/web', bytes: 2000, id: id + '-web' },
      { directory: 'old', repository: null, bytes: 500, id: null },
    ],
  };
}

const inventory = {
  volume: { total: 200_000, used: 100_000, available: 100_000 },
  runners: [runner(1), runner(2), { ...runner(3, false), incomplete: true }],
  downloads: 1000,
  archives: [{ kind: 'download', name: 'archive.tar.gz', id: 'archive', bytes: 1000 }],
  downloads_incomplete: false,
  incomplete: false,
};

it('reviews selected workspaces across stopped runners with a shared download, keeping unknown folders out', async () => {
  access.mockReturnValue('host-proof');
  window.history.replaceState(null, '', '#/storage');
  const requests: unknown[] = [];
  serve((path, options) => {
    if (path === '/api/storage/local') return response(inventory);
    if (path === '/api/storage/cleanup') {
      requests.push(JSON.parse(String(options?.body)));
      return response({
        results: [
          { id: '1-api', status: 'skipped', message: 'Runner started.' },
          { id: '2-api', status: 'deleted', message: '' },
          { id: '2-web', status: 'deleted', message: '' },
          { id: 'archive', status: 'deleted', message: '' },
        ],
      });
    }
  });
  mount();
  const user = userEvent.setup();
  const first = await screen.findByRole('button', { name: 'Workspaces on Mini 1' });
  expect(screen.queryByText('org/api')).toBeNull();
  await user.click(first);
  expect(screen.getByText(/old · Unknown repository/)).toBeVisible();
  expect(screen.queryByRole('checkbox', { name: /old/ })).toBeNull();
  const api = screen.getByRole('checkbox', { name: /Mini 1.*org\/api/ });
  expect(api).not.toBeChecked();
  await user.click(api);
  await user.click(screen.getByRole('button', { name: 'Workspaces on Mini 2' }));
  expect(first).toHaveAttribute('aria-expanded', 'true');
  expect(api).toBeVisible();
  expect(api).toBeChecked();
  const group = screen.getByRole('checkbox', { name: 'Select all workspaces on Mini 2' });
  await user.click(screen.getByRole('checkbox', { name: /Mini 2.*org\/api/ }));
  expect(group).toHaveProperty('indeterminate', true);
  await user.click(group);
  expect(group).toBeChecked();
  expect(group).toHaveProperty('indeterminate', false);
  expect(screen.getByRole('checkbox', { name: /Mini 2.*org\/web/ })).toBeChecked();
  const third = screen.getByRole('button', { name: 'Workspaces on Mini 3' });
  expect(third).toHaveAccessibleDescription('Read-only · Incomplete');
  await user.click(third);
  expect(screen.queryByRole('checkbox', { name: /Mini 3/ })).toBeNull();
  await user.click(screen.getByText('Shared downloads'));
  await user.click(screen.getByRole('checkbox', { name: 'archive.tar.gz' }));
  await user.click(screen.getByRole('button', { name: 'Review cleanup' }));
  const review = within(screen.getByRole('dialog'));
  expect(review.getByText(/4 items · Estimated space: 5 KB/)).toBeVisible();
  expect(review.getByText(/Mini 1.*org\/api/)).toBeVisible();
  expect(review.queryByText(/Mini 1.*org\/web/)).toBeNull();
  expect(review.getByText(/Mini 2.*org\/web/)).toBeVisible();
  await user.click(review.getByRole('button', { name: 'Delete selected' }));
  expect(await screen.findByText('Runner started.')).toBeVisible();
  expect(requests).toEqual([
    {
      confirm: true,
      access: 'host-proof',
      items: expect.arrayContaining([
        { kind: 'workspace', id: '1-api' },
        { kind: 'workspace', id: '2-api' },
        { kind: 'workspace', id: '2-web' },
        { kind: 'download', id: 'archive' },
      ]),
    },
  ]);
});

it('keeps the local inventory readable but blocks cleanup after a failed refresh', async () => {
  access.mockReturnValue('host-proof');
  window.history.replaceState(null, '', '#/storage');
  const host = {
    ...runner(1),
    temporary: 10,
    files: [{ kind: 'temporary', id: 'temp', name: 'build.zip', bytes: 10, modified: 1000 }],
  };
  let failed = false;
  serve((path) => {
    if (path !== '/api/storage/local') return;
    if (failed) return response({ error: 'Scan failed' }, 500);
    return response({ ...inventory, runners: [host] });
  });
  mount();
  const user = userEvent.setup();
  await user.click(await screen.findByRole('button', { name: 'Workspaces on Mini 1' }));
  await user.click(screen.getByText('Temporary files and diagnostic logs'));
  const workspace = screen.getByRole('checkbox', { name: /Mini 1.*org\/api/ });
  const file = screen.getByRole('checkbox', { name: /build.zip/ });
  const review = screen.getByRole('button', { name: 'Review cleanup' });
  await user.click(workspace);
  expect(review).toBeEnabled();
  failed = true;
  await user.click(screen.getByRole('button', { name: 'Refresh local storage' }));
  await screen.findByRole('button', { name: 'Update failed' });
  expect(workspace).toBeChecked();
  expect(workspace).toBeDisabled();
  expect(file).toBeDisabled();
  expect(screen.getByRole('checkbox', { name: /Select all workspaces/ })).toBeDisabled();
  expect(screen.getByRole('checkbox', { name: /Select visible files/ })).toBeDisabled();
  expect(review).toBeDisabled();
});
