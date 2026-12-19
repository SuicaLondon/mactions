import type { CleanupIdentity } from '../types/cleanup';

export function cleanupKey({ repository, kind, id }: CleanupIdentity) {
  if (repository) return `${repository}:${kind}:${id}`;
  return id;
}
