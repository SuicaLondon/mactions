import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';

import { formatDateTime } from '../../../../shared/lib/date';
import { mount, response, serve, setupAppTests } from '../../../../test/app-harness';

vi.mock('../../session/access', () => ({
  startStorageAccess: vi.fn(),
  storageAccess: () => 'host-proof',
}));
setupAppTests();
afterEach(() => {
  vi.useRealTimers();
});

const files = [
  { kind: 'temporary', id: 'one', name: '_work/_temp/out', bytes: 3000, modified: 1774396800000 },
  { kind: 'log', id: 'two', name: '_diag/Runner_1.log', bytes: 1000, modified: 1772409600000 },
  { kind: 'log', id: 'three', name: 'logs/stdout.log', bytes: 2000, modified: 1767225600000 },
  { kind: 'temporary', id: 'four', name: '_work/_temp/input', bytes: 500, modified: 1767225599999 },
];
const runner = {
  id: 1,
  name: 'Mac mini',
  stopped: true,
  installation: 2000,
  workspaces: 0,
  temporary: 3500,
  logs: 3000,
  incomplete: false,
  files,
};
const usage = {
  volume: { total: 200_000_000_000, used: 150_000_000_000, available: 50_000_000_000 },
  runners: [runner],
  archives: [],
  downloads: 0,
  downloads_incomplete: false,
  incomplete: false,
};

it('excludes files exactly on each modification cutoff without changing selection', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(1775001600000);
  window.history.replaceState(null, '', '#/storage');
  serve((path) => {
    if (path === '/api/storage/local')
      return response({
        ...usage,
        runners: [{ ...runner, files: [...files].reverse(), files_truncated: true }],
      });
  });
  mount();
  const user = userEvent.setup();
  const age = await screen.findByRole('combobox', { name: 'Last modified' });
  expect(age).toHaveValue('0');
  expect(screen.getByText(/Showing the 4 oldest files/)).toBeVisible();
  expect(screen.getByText(formatDateTime(files[0].modified))).toBeVisible();
  expect(screen.getByText('500 B')).toBeVisible();
  expect(screen.getByRole('button', { name: 'Review cleanup' })).toBeDisabled();
  const first = screen.getByRole('checkbox', { name: /Mac mini.*_work\/_temp\/out/ });
  const group = screen.getByRole('checkbox', { name: /Select visible files/ });
  await user.click(first);
  expect(group).toHaveProperty('indeterminate', true);
  for (const [days, count] of [
    ['7', 3],
    ['30', 2],
    ['90', 1],
  ] as const) {
    await user.selectOptions(age, days);
    expect(screen.queryByText(/Partial list/)).toBeNull();
    expect(screen.getAllByRole('checkbox', { name: /Mac mini.*\// })).toHaveLength(count);
    expect(screen.queryByText(files[0].name)).toBeNull();
    expect(group).not.toBeChecked();
    expect(group).toHaveProperty('indeterminate', false);
    expect(screen.getByText('1 selected')).toBeVisible();
    expect(screen.getByText('3 KB estimated')).toBeVisible();
  }
  await user.click(group);
  expect(group).toBeChecked();
  await user.selectOptions(age, '0');
  expect(group).toHaveProperty('indeterminate', true);
  expect(screen.getByText('2 selected')).toBeVisible();
  expect(screen.getByRole('checkbox', { name: /Mac mini.*_work\/_temp\/input/ })).toBeChecked();
  expect(screen.getByRole('checkbox', { name: /Mac mini.*_work\/_temp\/out/ })).toBeChecked();
});

it('reviews visible files across stopped runners and shared downloads while protecting active runners', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(1775001600000);
  window.history.replaceState(null, '', '#/storage');
  const second = {
    ...runner,
    id: 2,
    name: 'Builder',
    files: [{ ...files[3], id: 'second' }],
    files_truncated: true,
    projects: [{ id: 'project', directory: 'app', repository: 'tools/app', bytes: 1000 }],
    workspaces: 1000,
  };
  const active = {
    ...runner,
    id: 3,
    name: 'Running',
    stopped: false,
    files: [{ ...files[3], id: 'active' }],
  };
  const recent = {
    ...runner,
    id: 4,
    name: 'Recent',
    files: [{ ...files[0], id: 'recent' }],
  };
  const archive = {
    kind: 'download',
    id: 'download',
    name: 'actions-runner-osx-x64-2.329.0.tar.gz',
    bytes: 2000,
  };
  const calls: unknown[] = [];
  serve((path, options) => {
    if (path === '/api/storage/local')
      return response({
        ...usage,
        runners: [runner, second, active, recent],
        archives: [archive],
        downloads: 2000,
      });
    if (path === '/api/storage/cleanup') {
      calls.push(JSON.parse(String(options?.body)));
      return response({
        results: ['three', 'four', 'second', 'download', 'project'].map((id) => ({
          id,
          status: 'deleted',
          message: '',
        })),
      });
    }
  });
  mount();
  const user = userEvent.setup();
  await user.click(await screen.findByText('Temporary files and diagnostic logs'));
  expect(screen.getByRole('checkbox', { name: /Select visible files for Recent/ })).toBeVisible();
  await user.selectOptions(await screen.findByRole('combobox', { name: 'Last modified' }), '30');
  expect(screen.getByText(/Partial list/)).toBeVisible();
  expect(screen.queryByRole('checkbox', { name: /Running/ })).toBeNull();
  expect(screen.queryByRole('checkbox', { name: /Select visible files for Recent/ })).toBeNull();
  await user.click(screen.getByRole('checkbox', { name: /Select visible files for Mac mini/ }));
  await user.click(screen.getByRole('checkbox', { name: /Builder.*_work\/_temp\/input/ }));
  await user.click(screen.getByText('Shared downloads'));
  await user.click(screen.getByRole('checkbox', { name: archive.name }));
  await user.click(screen.getByRole('button', { name: 'Workspaces on Builder' }));
  await user.click(screen.getByRole('checkbox', { name: /Builder.*tools\/app/ }));
  await user.click(screen.getByRole('button', { name: 'Review cleanup' }));
  const preview = within(screen.getByRole('dialog'));
  expect(preview.getByText(/5 items · Estimated space: 6 KB/)).toBeVisible();
  expect(preview.getByText(/Mac mini.*logs\/stdout.log/)).toBeVisible();
  expect(preview.getByText(/Builder.*input/)).toBeVisible();
  expect(preview.getByText(archive.name)).toBeVisible();
  expect(preview.queryByText(/Running|Runner_1.log/)).toBeNull();
  expect(calls).toHaveLength(0);
  await user.click(preview.getByRole('button', { name: 'Delete selected' }));
  expect(await screen.findByText('Cleanup results')).toBeVisible();
  expect(calls).toEqual([
    {
      access: 'host-proof',
      confirm: true,
      items: [
        { id: 'three', kind: 'log' },
        { id: 'four', kind: 'temporary' },
        { id: 'second', kind: 'temporary' },
        { id: 'download', kind: 'download' },
        { id: 'project', kind: 'workspace' },
      ],
    },
  ]);
});
