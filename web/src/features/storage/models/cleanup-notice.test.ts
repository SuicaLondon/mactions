import { expect, it } from 'vitest';

import { cleanupNotice } from './cleanup-notice';

const deleted = { id: '1', status: 'deleted', message: '' } as const;

it('reports success when all reviewed items were deleted', () => {
  expect(cleanupNotice(42, [deleted])).toMatchObject({ id: 42, state: 'success' });
});

it.each(['failed', 'skipped', 'unknown'] as const)(
  'flags a mixed result containing a %s item',
  (status) => {
    const other = { id: '2', status, message: 'Check the results.' };
    expect(cleanupNotice(42, [deleted, other])).toMatchObject({ id: 42, state: 'error' });
  },
);
