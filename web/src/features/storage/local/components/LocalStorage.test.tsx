import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it } from 'vitest';

import {
  disconnectedAnswer,
  gate,
  mount,
  requested,
  response,
  serve,
  setupAppTests,
} from '../../../../test/app-harness';

setupAppTests();

const empty = {
  volume: { total: 200_000_000_000, used: 150_000_000_000, available: 50_000_000_000 },
  runners: [],
  downloads: 0,
  archives: [],
  downloads_incomplete: false,
  incomplete: false,
};

it('scans local storage on demand while disconnected and refreshes without hiding results', async () => {
  const scan = gate();
  serve((path) => {
    if (path === '/api/github/connection') return disconnectedAnswer();
    if (path === '/api/storage/local') return scan.next();
  });
  mount();
  const storage = await screen.findByRole('button', { name: 'Storage' });
  expect(requested((path) => path.includes('/storage/'))).toBe(false);
  await userEvent.click(storage);
  expect(window.location.hash).toBe('#/storage');
  expect(screen.queryByRole('searchbox')).toBeNull();
  expect(screen.getByRole('status', { name: 'Scanning local storage' })).toBeVisible();
  await act(async () => scan.release(response(empty)));
  expect(await screen.findByText('No managed runners')).toBeVisible();
  expect(screen.getByText('200 GB total')).toBeVisible();
  expect(screen.getByText('150 GB used')).toBeVisible();
  expect(screen.getByText('50 GB available')).toBeVisible();
  expect(screen.getByText(/Last updated/)).toBeVisible();
  await userEvent.click(screen.getByRole('button', { name: 'Refresh local storage' }));
  expect(screen.getByText('No managed runners')).toBeVisible();
  await act(async () =>
    scan.release(
      response({
        ...empty,
        manager: 700,
        downloads: 2000,
        runners: [
          {
            id: 1,
            name: 'Mac mini',
            installation: 1000,
            workspaces: 5000,
            temporary: 500,
            logs: 100,
            incomplete: false,
          },
        ],
      }),
    ),
  );
  const row = within(await screen.findByRole('row', { name: /Mac mini/ }));
  for (const size of ['1 KB', '5 KB', '500 B', '100 B', '6.6 KB'])
    expect(row.getByText(size)).toBeVisible();
  expect(screen.getByText('Manager data 700 B')).toBeVisible();
  expect(screen.getByText('2 KB')).toBeVisible();
  expect(screen.getByRole('meter', { name: 'mactions disk usage' })).toHaveAttribute(
    'aria-valuenow',
    '9300',
  );
});

it('shows incomplete usage and keeps the last scan if a refresh fails', async () => {
  window.history.replaceState(null, '', '#/storage');
  const scan = gate();
  serve((path) => {
    if (path === '/api/storage/local') return scan.next();
  });
  mount();
  await screen.findByRole('status', { name: 'Scanning local storage' });
  await act(async () =>
    scan.release(response({ ...empty, incomplete: true, downloads_incomplete: true })),
  );
  expect(await screen.findByText(/Incomplete scan/)).toBeVisible();
  expect(document.title).toBe('Storage · mactions');
  await userEvent.click(screen.getByRole('button', { name: 'Refresh local storage' }));
  await act(async () => scan.release(response({ error: 'Disk unavailable' }, 500)));
  expect(await screen.findByRole('button', { name: 'Update failed' })).toBeVisible();
  expect(screen.getByText('50 GB available')).toBeVisible();
  expect(screen.getByText(/Last updated/)).toBeVisible();
  await userEvent.click(screen.getByRole('button', { name: 'Retry' }));
  await act(async () => scan.release(response(empty)));
  await waitFor(() => expect(screen.queryByRole('button', { name: 'Update failed' })).toBeNull());
  expect(screen.queryByText(/Incomplete scan/)).toBeNull();
});

it('ranks runners by total disk usage and keeps logical sizes separate from used capacity', async () => {
  const small = { id: 1, name: 'Small', workspaces: 100, temporary: 0, logs: 0, installation: 50 };
  const large = { ...small, id: 2, name: 'Large', temporary: 500 };
  window.history.replaceState(null, '', '#/storage');
  serve((path) => {
    if (path === '/api/storage/local')
      return response({
        ...empty,
        runners: [small, large],
        volume: { total: 1000, used: 600, available: 100 },
      });
  });
  mount();
  const table = within(await screen.findByRole('table', { name: 'Disk usage by managed runner' }));
  expect(table.getAllByRole('row')[1]).toHaveTextContent('Large');
  expect(table.getByRole('columnheader', { name: 'Runner total' })).toHaveAttribute(
    'aria-sort',
    'descending',
  );
  expect(screen.getByText(/Logical file sizes exceed/)).toBeVisible();
  expect(screen.getByText('mactions 800 B')).toBeVisible();
  const meter = screen.getByRole('meter', { name: 'mactions disk usage' });
  expect(meter).toHaveAttribute('aria-valuenow', '600');
  expect(meter).toHaveAttribute('aria-valuetext', '600 B of 1 KB (capped at used space)');
  expect(screen.getByText('100 B available')).toBeVisible();
  expect(screen.getByText(/Other and reserved/)).toBeVisible();
});
