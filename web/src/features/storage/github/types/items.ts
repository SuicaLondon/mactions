export interface StorageEntry {
  id: string;
  name: string;
  bytes: number;
  date: string | null;
  ref?: string | null;
}

export interface StorageListing {
  items: StorageEntry[];
  error: string | null;
}

export interface RepositoryItemsResponse {
  artifacts: StorageListing;
  caches: StorageListing;
}
