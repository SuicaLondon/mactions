import { render, screen } from '@testing-library/react';
import { expect, it, vi } from 'vitest';

import type { Runner } from '../../../../shared/api/types';
import { RunnerNotice } from './RunnerNotice';

const deviceName =
  "Job logs on GitHub show this Mac's name, Fixtures-MacBook-Pro. To publish a neutral name instead, run as an administrator: sudo scutil --set HostName NAME";

const runner: Runner = {
  id: 1,
  name: 'build-mac-1',
  target: { kind: 'repo', name: 'example/build' },
  labels: [],
  path: '/Users/fixture/.mactions/actions-runner-1',
  version: '2.999.0',
  github_id: 42,
  enabled: true,
  phase: 'ready',
  error: null,
  deregistered: false,
  registration_attempted: true,
  local_status: 'running',
  github_status: 'online',
  busy: false,
  interrupted: false,
  privacy_warnings: [deviceName],
};

it('shows what job logs reveal about the Mac and the command that fixes it', () => {
  render(<RunnerNotice runner={runner} connected locked={false} onAction={vi.fn()} />);
  expect(screen.getByText(deviceName)).toBeVisible();
});

it('gives the reserved lines to a runner error instead', () => {
  render(
    <RunnerNotice
      runner={{ ...runner, error: 'Service did not start a process.' }}
      connected
      locked={false}
      onAction={vi.fn()}
    />,
  );
  expect(screen.getByRole('alert')).toHaveTextContent('Service did not start a process.');
  expect(screen.queryByText(deviceName)).not.toBeInTheDocument();
});
