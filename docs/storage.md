# Storage v1

The web dashboard offers **Storage** alongside Runners and Runs. Choose **Local** for the host Mac or **GitHub** for Actions artifacts and caches. See [Storage v1 on GitHub](https://github.com/SuicaLondon/mactions/issues/9) for the feature specification.

Operators can see what takes up space, select individual items or groups, and review the impact before deleting anything. The two views track different resources. Clearing a local workspace leaves GitHub artifacts and caches intact.

## Local

Show total, used, and available space on the Mac volume containing the [data directory](user-guide.md#data-and-recovery). Show the share used by mactions on a capacity bar. File sizes are logical byte counts. Actual reclaimed space can differ with sparse files or shared blocks. Count each file in one category and show the shared download cache once across all managed runners.

| Resource             | Breakdown                                      | Cleanup                                                                   |
| -------------------- | ---------------------------------------------- | ------------------------------------------------------------------------- |
| Workspaces           | By managed runner and repository               | One repository or all repository workspaces on a stopped runner           |
| Temporary files      | By managed runner                              | Selected files on a stopped runner                                        |
| Diagnostic logs      | By managed runner                              | Selected local logs on a stopped runner                                   |
| Manager data         | Records, configuration, logs and service files | View only                                                                 |
| Runner installations | By managed runner                              | View only                                                                 |
| Download cache       | Shared runner installation archives            | Completed archives when no runner download or installation is in progress |

Show usage for every managed runner, regardless of state. Immediately before cleanup, verify that each affected runner is **stopped**. Skip any runner whose state is idle, busy, transitioning, or uncertain. Storage never stops or restarts a runner. Shared archive cleanup is independent of runner state.

Keep cleanup within the selected managed data. Identify repository workspaces before offering them for deletion. A runner's registration target alone cannot identify every repository it has served. Preserve runner configuration, credentials, and files outside the managed directories. Local diagnostic logs are distinct from [published job logs](activity-navigation.md#details-and-output).

Expand a runner to check the repositories identified by its pipeline mappings. Missing or conflicting mappings leave directories visible without a cleanup option. Removing a workspace deletes its whole pipeline directory, including nested checkouts. The temporary file and diagnostic log list shows the 500 oldest eligible files per runner, oldest first. When fewer than 500 files match the age filter, the list shows every match. Category sizes include all measured files. Refresh after cleanup to inspect more files.

## GitHub

Reuse the current [scope filters](activity-navigation.md#scope-and-views) from Runners and Runs. **Managed scopes** covers this Mac's registration targets. An organization selection covers its discoverable repositories, and a repository selection narrows the view to that repository.

Group results by repository and sort by combined storage size, largest first. Show separate artifact and cache sizes alongside the total. Expand a repository to inspect and select individual artifacts and cache entries.

- **Artifacts** show the size of the artifacts in scope. Omit quota percentages because [GitHub shares the storage allowance with Packages](https://docs.github.com/en/billing/concepts/product-billing/github-actions#how-storage-billing-works), and the selected repositories may cover only part of an account.
- **Caches** show a capacity bar per repository when its actual limit is available. If the limit is unknown, show usage alone.

Choose **Load more repositories** to scan another group of up to 20 repositories. Artifact summaries scan up to 1,000 entries per repository and exclude expired artifacts. Expanded listings scan up to 1,000 entries of each type. The cache summary uses GitHub's reported usage even when the detailed list is incomplete. The combined size is for comparing repositories. Keep it separate from billing and quota calculations. Allow deletion of selected artifacts and cache entries across repositories while preserving workflow runs and their history.

## Loading and refresh

Start work when the operator opens the relevant view. Local shows scan progress and the last update time. GitHub displays repository summaries as they arrive and reveals details on expansion. Mark incomplete results when permissions, scan failures, or request limits leave gaps. Both views offer manual refresh and refresh affected items after cleanup. Neither polls in the background.

## Manual cleanup

1. Start with nothing selected. Allow selection across stopped runners in Local and across repositories in GitHub.
2. Offer **All** or items older than **7**, **30**, or **90 days**. Use the last modification time for local temporary files and diagnostic logs, creation time for artifacts, and last access time for caches. Select workspaces and download archives explicitly. Changing the age filter keeps your selections, including items hidden by the filter.
3. Preview the affected runners or repositories, selected items, item count, and estimated space to reclaim. Warn that [deleted artifacts cannot be restored](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/remove-workflow-artifacts). Require explicit confirmation.
4. Recheck access and eligibility before deletion. Report successes, skips, failures, and unknown outcomes per item. The latest results remain available when you leave the view and return in the same session. Retry only explicit failures. If a partial cleanup changes a workspace, refresh and review the remaining files again. Inspect the directory on the host if its ownership can no longer be verified. If a response is lost between the browser, manager, or GitHub, refresh the inventory and verify the remaining items before selecting them again.

## Access

Operators using the dashboard on the host Mac can clean local files. Deleting GitHub [artifacts](https://docs.github.com/en/rest/actions/artifacts#delete-an-artifact) and [caches](https://docs.github.com/en/rest/actions/cache#delete-a-github-actions-cache-for-a-repository-using-a-cache-id) requires Actions write access to each target repository. Remote browsers, including LAN and Tailscale clients, have read-only access to both Storage views in v1.

Run `mactions open` on the host to enable cleanup in the tab it opens. Opening an ordinary dashboard URL gives read-only Storage access. If the service restarts, open a new tab with `mactions open` to renew access.

The local launcher creates an owner-only, single-use ticket in the Data Directory. Only the most recent pending ticket is valid, for up to 60 seconds. The dashboard removes it from the URL before navigation and exchanges it for a session key. The tab keeps the key in session storage when available. A failed launch or exchange leaves Storage read-only. Only the service listening on port 8787 at 127.0.0.1 or 0.0.0.0 can grant access. Starting another server on a different port leaves existing sessions and pending tickets alone.

Treat the launch URL and key as private. The server checks the key, loopback connection, origin, forwarding headers, and confirmation on each deletion. [Tailscale Serve](https://tailscale.com/docs/features/tailscale-serve) can proxy requests through localhost, so the connection address alone is insufficient. This restriction applies only to Storage. The [runner management controls](user-guide.md#manager-service-and-network-access) retain their existing access rules.

## Beyond v1

- Defer CLI commands, automated cleanup and retention policies, usage history, and cost forecasts.
- Plan separate support for GitHub Packages and container images. Remote cleanup over Tailscale requires authentication and authorization.
- Defer management of npm, pnpm, and Cargo caches, Docker images and volumes, and Xcode DerivedData. Future work includes configurable sharing of compatible dependency and build caches and protecting files in use by active jobs.
