import { expect, it } from 'vitest';

import { startStorageAccess, storageAccess } from './access';

it('removes the local launch credential before routing and keeps it in this tab on refresh', () => {
  const key = 'k'.repeat(43);
  startStorageAccess();
  expect(storageAccess()).toBeUndefined();
  history.replaceState(null, '', '#storage-access=' + key);
  startStorageAccess();
  expect(location.hash).toBe('');
  expect(storageAccess()).toBe(key);
  history.replaceState(null, '', '#/storage');
  startStorageAccess();
  expect(location.hash).toBe('#/storage');
  expect(storageAccess()).toBe(key);
  expect(localStorage.length).toBe(0);
});
