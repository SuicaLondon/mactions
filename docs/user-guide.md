# User guide

A small native manager for self-hosted GitHub Actions runners on macOS, with on-demand GitHub workflow activity and job history. Use the CLI directly or the embedded web UI. Both use the same management core.

## Install for your account

The distribution targets Apple Silicon and macOS 13 or later. Use a `v0.2.0` or later release for the installer command; Homebrew additionally requires its separate tap. These entry points are not available in the older `v0.1.0` release. Native macOS 13, fresh-Mac, and reboot validation remains listed in [validation](validation.md).

```sh
curl -fsSL https://github.com/SuicaLondon/mactions/releases/latest/download/install.sh | sh
```

Run as your current macOS account, without `sudo`. The installer downloads a stable release, verifies SHA-256 and the compatibility manifest, retains the bundled GitHub CLI, installs a command in `~/.local/bin`, and adds that directory to the supported shell configuration. It registers the manager's login service, starts it when a GUI login session is available, and opens the dashboard. Over SSH without a GUI login session, the service starts at the next login. First-time GitHub authorization and runner registration remain separate steps.

Download the installer to pass options or inspect it first:

```sh
curl -fsSL https://github.com/SuicaLondon/mactions/releases/latest/download/install.sh -o install.sh
sh install.sh --no-open
```

| Option                  | Behavior                                                                   |
| ----------------------- | -------------------------------------------------------------------------- |
| `--no-open`             | Install and start without opening a browser.                               |
| `--no-start`            | Install and register the login service without starting or opening it now. |
| `--version X.Y.Z`       | Select a stable release for a new installation.                            |
| `--archive FILE.tar.gz` | Install a downloaded bundle using its adjacent `FILE.tar.gz.sha256`.       |

On macOS 12, select an older release that still supports it, such as `--version 0.3.0`.

The installer keeps application releases under `~/.local/share/mactions/releases/VERSION`, with `current` and, after an update, `previous` links. Runner data remains in `~/.mactions`. It refuses conflicting manual or Homebrew installations. Rerunning the default installer for an owned installation delegates to `mactions update`; explicit archive/version options do not replace an existing managed installation.

Homebrew installation, after the tap is published:

```sh
brew install SuicaLondon/tap/mactions
brew services start mactions
mactions open
```

Installing the formula alone does not start the service. `brew services start` starts it now and at login for the current account. Use the installer on macOS 13–14; those versions are outside [Homebrew's supported macOS versions](https://docs.brew.sh/Installation#macos-requirements). Homebrew manager services use the default `~/.mactions` data directory.

## Manager service and network access

```sh
mactions open
mactions service install
mactions service start
mactions service stop
mactions service restart
mactions service status
```

`open` starts the manager if needed and opens its local dashboard. `service install` registers the service; `start` enables it and starts it when a login session is available. `stop` stops the manager and disables its login startup until explicitly started again. Homebrew installations delegate lifecycle commands to `brew services`. These commands control only the manager: runners and active jobs remain independent.

Automatic startup begins when the owning account logs in. Enabled runners retain their own login services and start independently of the dashboard; manually stopped runners stay stopped. Startup before login and setup for another account are deferred to [issue #3](https://github.com/SuicaLondon/mactions/issues/3).

The dashboard uses `http://localhost:8787` and defaults to local access through `127.0.0.1:8787`. In **Settings → Network access**, enable **Allow access from other devices** to listen on `0.0.0.0:8787`. Saving a changed setting restarts the managed dashboard without stopping runners or their jobs. Turning off LAN access from another device closes that connection; reopen the dashboard on the Mac. A manually started dashboard needs a manual restart after saving.

There is no mactions login. Every device that can reach the dashboard can manage runners using the host account's GitHub permissions. Anyone with dashboard access can also see Storage details, including filenames, workspace and repository names, artifact names, and cache keys. Limit access to trusted devices. Storage cleanup requires a local launch on the Mac.

## Update and uninstall

```sh
mactions update --check
mactions update
mactions uninstall
```

Updates are manual. **Settings → Version and updates** shows the installed version and source, checks the latest stable release when opened, and offers an update button. The dashboard briefly disconnects while its manager service restarts, then reconnects after a health check. Update status and the helper's log remain available in Settings. Pending runner mutations block a manager update; wait for them to finish and retry.

Script installations verify the new archive, its compatibility manifest, and both executables before atomically switching `current`. Only an already running manager service restarts. If the replacement manager fails its health check, the updater restores the prior release and restarts it. It keeps the previous release and preserves all runner installations, services, workspaces, logs, and GitHub credentials. The official runner continues to own its own automatic updates.

Homebrew installations delegate updates to `brew upgrade mactions`, then restart an already running manager service. You can also run `brew update`, `brew upgrade mactions`, and `brew services restart mactions` yourself. A Homebrew failure is reported for retry through Homebrew; mactions does not rewrite or roll back Homebrew's files. Manual extracted bundles cannot update themselves; use the installer or Homebrew for managed updates. Browser updates require the managed dashboard opened with `mactions open`.

`uninstall` removes only the manager and its owned login service, command wrapper, and installer PATH entries. Homebrew removal delegates to `brew services stop` and `brew uninstall mactions`. All runner services and data, including `~/.mactions` and GitHub credentials, remain. Delete unwanted runners through mactions before uninstalling the manager.

## Run the release bundle

Keep `mactions` and `libexec/gh` together after extracting the release archive. Users do not need Rust, Node.js, Homebrew, or a separate GitHub CLI. Workflow-specific tools such as Xcode remain the user's responsibility.

```sh
./mactions auth status
./mactions serve
```

Open `http://localhost:8787`. `serve` uses the saved network setting, defaulting to `127.0.0.1:8787`; `./mactions serve --bind ADDRESS:PORT` overrides it for that process. Keep a manually extracted bundle at a fixed path if registering it with `service install`.

The bundled `gh` reuses the current macOS user's normal GitHub CLI configuration and credential storage, including `GH_CONFIG_DIR` and `XDG_CONFIG_HOME`. If authentication is missing or expired, use **Connect GitHub** in the web UI or run `./mactions auth login` on the host Mac. Browser authorization shows a device code and GitHub link: open it on your own computer or phone, including when managing this Mac through SSH, LAN, or Tailscale. No inbound GitHub callback is needed. The bundled `gh` renews this sign-in automatically; if you also use a separate `gh`, it needs version 2.103.0 or later to read it. A permission failure does not require logging in again; check repository Administration or organization Self-hosted runners permissions. Do not run the manager with `sudo`.

Tagged release archives are Developer ID signed and notarized; initial Gatekeeper verification requires an internet connection because a notarization ticket cannot be stapled to a bare CLI. Local `npm run package` output is unsigned. The earlier `v0.1.0` signing/notarization workflow succeeded; this does not establish fresh-Mac or older-macOS validation for `v0.2.0`. Intel releases are outside the current distribution target.

## GitHub connection and Add runner

The first release assumes one operator and has no mactions login, access token, or roles. The GitHub connection is the host account's shared `gh` authorization, not a separate web-user identity. Existing `GH_TOKEN`/`GITHUB_TOKEN` environment credentials take precedence; browser authorization does not overwrite them. `gh` owns credential storage. Its usual system credential store is preferred, with its documented file fallback when unavailable.

**Add runner** starts with the current repository or organization filter as its registration target; the target remains editable. It preserves the registration method, target selection, and creation-progress steps. Back preserves the form. With a GitHub connection, choose a repository or organization from an on-demand searchable list; the chosen target is shown as a summary. Registration-token mode opens the manual target field directly and accepts GitHub URLs. A missing target may require SSO or organization approval; it is not proof that the target does not exist. Automatic creation checks registration permission when you submit the final target step, before allocating a local runner directory. The form preserves entries if GitHub requires SSO or organization approval; complete authorization, then retry. Organization access can be explicitly requested in connection settings.

Select the account button in the header (**GitHub CLI · @login**) to open **GitHub account**. It shows the signed-in account, what mactions can do with it (repository runners, organization runners, workflow runs and logs, organization list), and the token's scopes. Organization runners need the `admin:org` scope; when it is missing, **Grant organization access** starts browser authorization for the same account with that scope. Scopes only allow access: GitHub still requires administrator rights on each repository or organization. Fine-grained tokens do not report scopes, so mactions checks access per target instead.

The runner details side panel contains a collapsed **GitHub access** section showing which capabilities have been confirmed. Read success never implies registration, label-editing, or deletion permission; the real operation verifies write permission. Failed checks retain their explanation without treating every failure as an expired login. Name prefix and custom labels are optional advanced settings; successful creation starts the runner.

Alternatively choose **Registration token**, enter the target and the short-lived token supplied by GitHub's **New self-hosted runner** page. No `gh` login is required. mactions does not persist this token or use it as a general GitHub API credential. The official runner owns its post-registration credentials. If setup needs to register again, supply a fresh token; uncertain prior registrations are preserved for inspection rather than replaced.

Local start, stop, restart, and logs work without GitHub authentication or even an installed `gh`. Viewing remote runner/job state, editing remote labels, and deregistering a runner require suitable GitHub access. Connecting GitHub later adds these capabilities to existing runners without recreating them. Without authentication, public runner-release metadata is fetched directly from GitHub and the archive is still checksum-verified.

## CLI

```sh
./mactions create repo owner/repository --prefix build-mac --labels build,apple-silicon
./mactions create org organization --prefix shared-mac
# Interactive target/token prompts when needed:
./mactions create repo
# Token-only creation; stdin avoids putting a secret in command arguments:
printf '%s' "$RUNNER_REGISTRATION_TOKEN" | ./mactions create repo owner/repository --registration-token-stdin
./mactions list
./mactions list --local
./mactions show 1
./mactions labels 1 build,release
./mactions labels 1 ''
./mactions stop 1
./mactions start 1
./mactions restart 1
./mactions delete 1 --yes
```

Commands return JSON. `list --local` does not query GitHub. No web service is needed for CLI commands. In this release targets are repositories or organizations on `github.com`; GitHub Enterprise Server is not supported.

CLI creation also accepts `--registration-token TOKEN`; interactive token entry hides input. Retry can accept a fresh token with `retry ID --registration-token TOKEN`. Never paste tokens into bug reports.

Names use `<prefix>-N`, with neutral default prefix `mactions`. Installation directories use `actions-runner-N`, where `N` is the highest existing index plus one. Gaps are not filled. Existing directories are never automatically adopted, and a matching GitHub runner name is never replaced.

Only custom labels can be edited. Names, targets, and paths are fixed after creation. GitHub's automatic labels remain read-only.

## Lifecycle

- Creating downloads a SHA-256-verified official runner archive, configures it, installs its official macOS user service, and starts it immediately.
- Starting enables the service for subsequent macOS logins. A reboot requires the owning user to log in before enabled runners start.
- Stopping immediately begins official shutdown and may interrupt an active job. It preserves the installation, workspace, and logs, and persistently disables automatic startup until an explicit start.
- Deleting first verifies shutdown, then removes the GitHub registration, then removes the exact managed service and runner-owned files. Failures preserve remaining files for retry. Shared caches are not deleted.
- Closing a browser does not cancel an operation. Ctrl-C stops the web server after in-flight requests finish and leaves runner services running.

Local process state and GitHub state are separate. Local lifecycle checks remain available independently; the scoped activity inventory supplies GitHub connectivity, busy state, and labels to both the runner list and its open details panel. A running process is not proof that GitHub sees the runner online. `busy`, `online`, and `offline` come from GitHub. Network or permission failures are shown as unknown, not as offline. GitHub determines the final result of an interrupted job.

The web UI refreshes local runner state every 15 seconds while visible and shows progress during mutations. Activity lists and the selected job refresh only while their page is visible. Larger scopes and accumulated pages refresh less frequently according to their read cost; the view shows that interval and provides manual refresh. Job details, steps, and published logs are fetched when opened; hidden or inactive views do not poll. Runner diagnostic logs refresh every 2 seconds while live updates are enabled and the log view is visible. The server does not poll GitHub or watch logs without viewers. Explicit device authorization and manager update/restart helpers can continue after a browser disconnects. Four HTTP workers bound concurrent handling; a cross-process file lock serializes mutations. Long-running operations continue if a browser disconnects.

## Data and recovery

The default data directory for new installations is `~/.mactions`. Set another fixed directory with `--data-dir PATH` before the command. Use the same directory for CLI and web access. New runners require a path without whitespace because the official runner passes temporary script paths to its default shell without quotes. Do not move a configured data directory: service definitions contain absolute paths.

Existing installations at `~/Library/Application Support/mactions` are still detected when `~/.mactions` does not exist. They remain manageable, but creating new runners there is blocked. Migrating requires stopping runners, updating record paths and LaunchAgent paths, and restarting their services; do not simply rename the directory. Other previous locations can be selected explicitly with `--data-dir PATH`.

The official service scripts use shell text substitution. To avoid corrupting their generated plist, custom data paths containing `&`, `<`, `>`, `@`, backslashes, or control characters are rejected before setup.

```text
mactions/
  manager.lock
  manager.json
  manager-logs/stdout.log
  manager-logs/stderr.log
  update.lock
  update.json
  update.log
  records/1.json
  downloads/actions-runner-osx-arm64-VERSION.tar.gz
  actions-runner-1/
    .runner, .credentials, .service, ...
    bin/, externals/, ...
    _work/
    _diag/
    logs/stdout.log
    logs/stderr.log
```

Runner installation, workspace, diagnostic files, and service logs live under the data directory. LaunchAgent plists live in macOS's required `~/Library/LaunchAgents` location. Workflow tools may still write caches or output elsewhere according to their own settings; this release does not relocate them. Live runner installations are independent because the official updater modifies their contents. Only verified download archives are shared by mactions.

Mutation checkpoints are written atomically. If setup fails, use `./mactions retry ID` to resume registration/service installation and start the runner, or `delete ID --yes` to clean it up. A failed stop or delete should be retried with the same action. `retry` means resume creation; it is not a generic undo or retry-delete command.

If registration was interrupted, mactions recovers the ID from `.runner`. If that identity is missing but a matching name exists on GitHub, it preserves files instead of claiming or deleting an unproven registration. Inspect that registration on GitHub before retrying. An authenticated runner list with no matching name permits cleanup/re-registration. Losing GitHub access never counts as proof that registration was removed.

The displayed version is the version initially installed by mactions. The official runner may subsequently update itself. Its updater, job execution, and logs are not replaced by this manager.

## Account and device names in job logs

GitHub keeps a copy of every job log, and anyone who can read the repository's Actions logs can read it. On a public repository that is everyone. A runner folder sits inside your home folder, so an unmasked log contains `/Users/<account>/...` in nearly every job.

mactions masks these names in the job logs of the runners it manages. Masking is on by default, begins at the first step of each job, and has the limits listed below. When mactions starts or restarts a runner, it writes `/Users/Shared/mactions-<uid>/mask-job-logs.sh`, where `<uid>` is your numeric user ID, and names that file in `ACTIONS_RUNNER_HOOK_JOB_STARTED` in the runner's LaunchAgent. The official runner runs it as the first step of each job, shown as **Set up runner**. From that step on, GitHub's copy of the log shows `***` instead of:

- your home folder path, always;
- your account name, when it has at least five characters and is not made up of generic words such as `admin`, `runner`, or `user`;
- this Mac's Bonjour name and computer name, under the same rule.

GitHub replaces a masked value wherever it appears, even inside another word, so mactions leaves short and generic names alone. Such an account name is still hidden wherever it appears as part of the home folder path, and visible anywhere else.

mactions also leaves a name alone when the job publishes it anyway, because a mask would hide nothing and the runner drops job outputs and environment URLs that contain a masked value:

- a name that is part of the repository's name, such as an account named like the repository's owner. The script checks this in each job, so `ghcr.io/OWNER/app` and `https://OWNER.github.io/` survive there, and the name is still masked in jobs for other repositories;
- this Mac's host name, which the runner prints as `Machine name` before the script runs, and a Bonjour or computer name that is the same.

The script lives in `/Users/Shared` because the runner prints the script's path in every job log, before any mask applies. That path shows your numeric user ID and nothing else about you. mactions creates its folder there so that only your account can read or change it, and uses an existing folder only when your account owns it and no other account can change it. Otherwise masking stays off and the runner details panel says why. mactions never puts the script in your home folder.

mactions writes the script again each time a runner starts. If it cannot, for example because that folder is read-only, it keeps using a script that already holds the same text. Otherwise the runner starts without masking. mactions keeps a one-word code for the cause in `.masking-error` in the runner's folder: `folder`, `read-only`, `denied`, `full`, `account`, or `other`. Until a later start succeeds, the details panel says what to fix for that code, such as making the folder writable, removing a lock from the script, or freeing disk space. Fix the cause first, then restart the runner. Jobs can write to the runner's folder, so the panel never shows what that file says. mactions reads it only when it is a plain file of your account that holds exactly one of those codes, and treats anything else as no file. It does not follow a link there, and it replaces whatever has that name when it writes a new code.

The script holds the names mactions read when a runner last started. If you rename the Mac or change its host name later, the script can lack a name it should mask. A Bonjour or computer name that matched the old host name is one example, because mactions left it out while the runner printed it anyway. The details panel then says that the masking script does not cover every current name. Restart one runner to write the script again. One script serves every runner of your account.

A runner created by an earlier version has no mask until you restart it from mactions, so restart each one once. Logging in again or rebooting the Mac does not add the mask. A runner with its own job-started hook, in its `.env` file or its LaunchAgent, keeps that hook, and mactions adds no mask to it. To turn masking off for one runner, add the line `ACTIONS_RUNNER_HOOK_JOB_STARTED=` to its `.env` file and restart it.

A runner reads its LaunchAgent and its `.env` file once, when it starts. The details panel reports what the running runner loaded. It takes the hook from launchd, which keeps the environment it loaded, and it compares the time `.env` last changed with the time the runner started. After `.env` changes or disappears while the runner runs, the panel says that mactions cannot tell whether the logs are masked. Restart the runner to apply the change. If the file is gone, put an empty `.env` file in the runner's folder before you restart, because the runner changes its own folder as it runs and only the file shows that nothing changed since the restart.

mactions reads `.env` only when it is a plain UTF-8 text file of at most 1 MB that your account can read, or a link to one, and it never changes the file. If anything else has that name, such as a link to nothing, a pipe, or a file saved as UTF-16, the panel says that mactions cannot read `.env` instead of reporting the logs as masked. A restart alone does not help then. Fix the file first, then restart the runner.

Masking has limits and side effects:

- GitHub drops a job output whose value contains a masked name and warns "Skip output ... since it may contain secret." It drops a deployment environment URL the same way. A job that passes a path under your home folder to another job through `outputs` loses that value. Pass a path relative to the workspace instead.
- A mask matches the exact text. The same name in other letter case stays visible, for example an all-lowercase copy of your computer name.
- mactions masks only the names listed above. Other values that can identify you or the Mac stay as jobs print them, such as an IP address, a serial number, or a name you gave the runner.
- Files that jobs build still contain the paths. Masking covers log lines, annotations, and job summaries. It does not change artifacts, caches, or binaries.
- Logs already on GitHub keep the names. Delete those logs or runs on GitHub to remove them.
- **Set up job** runs before the script and prints `Machine name: '<host name>'`. Nothing can mask that line. If **Set up job** fails, for example on an action archive it cannot unpack, the error names a path in your home folder. If the first `bash` on the runner's `PATH` is inside your home folder, the **Set up runner** header shows that path as well.
- With step debug logging on, through `ACTIONS_STEP_DEBUG` or a re-run with debug logging, the runner also prints its folder paths before the script runs, starting with `Cleaning runner temp folder: /Users/<account>/...`. Those lines name your account. The runner accepts masks that early only from GitHub, so mactions cannot hide them, and the script adds a line to the log to say so. Keep step debug logging off where others can read the logs, or delete the logs of a debug run afterwards.
- With runner diagnostic logging on, through `ACTIONS_RUNNER_DEBUG`, the runner also uploads its own diagnostic files, and GitHub puts them in the `runner-diagnostic-logs` folder of the log archive that people download. The files are copies from this Mac, so a mask reaches only the lines written after the script ran. The worker's file still shows your home folder path in the lines before that, and none of the script's masks reach the listener's file. The script cannot detect this setting. A re-run with **Enable debug logging** turns on both step debug and runner diagnostic logging, so delete the logs of such a run afterwards where others can download them.
- Do not delete the script while a runner still uses it, because the runner fails every job whose hook file is missing. Starting or restarting a runner writes it again. Deleting a runner or uninstalling the manager leaves the script in place for the runners that remain.

Only a neutral host name fixes the `Machine name` line. Changing it needs administrator rights, which mactions does not have:

```sh
sudo scutil --set HostName mac-runner
```

macOS prefers this setting over the DHCP and Bonjour names. `hostname` and shell prompts show the new name, the names in System Settings stay as they are, and jobs started afterwards print the new name. Then restart one runner from mactions, so that the script masks a Bonjour or computer name that matched the old host name. While the host name still identifies you or the Mac, the runner details panel shows a warning with this command, and `mactions list` reports it in each runner's `privacy_warnings`.

## Storage

Open **Storage** or press `3`. **Local** shows disk usage by managed runner and the shared download cache. **GitHub** groups artifacts and caches by repository using the current scope. Use **Refresh** for an updated scan. Local usage works without GitHub access.

For cleanup, run `mactions open` on the host Mac and use the tab it opens. Stop a runner before selecting its workspaces, temporary files, or diagnostic logs. Shared downloads can be cleared between installations. Review the selected items and estimated space before confirming. Deleted GitHub artifacts cannot be restored. Remote browsers can inspect both views. See [Storage](storage.md) for the age filters, limits, and access rules.

## Runners, Runs, and Job History

Organization and repository filters narrow both **Runners** and **Runs**, and mactions remembers the last view and filters. The default **Managed scopes** covers this Mac's runner registration targets. External self-hosted runners are visible when permitted and remain read-only.

Click a Runner row to inspect its associated Run attempts; its **Details** button opens local management. Open a Run to view all Jobs and declared workflow dependencies, with the originating Runner's Jobs highlighted. Select a Job or Step to load its details and published output. **Job History** compares executions with the same exact Job name in the same repository and workflow, including results and Job or Step durations.

See [activity navigation](activity-navigation.md) for navigation, runner classification, request behavior, and pagination limits. GitHub-backed history does not require a local recording archive or database.

## Workflow output and runner logs

Job details show GitHub's job and step status, conclusions, workflow, branch, commit, actors, runner assignment, attempts, timestamps, and durations. Select a step to automatically load and display its published log, or choose **Full job log** from the Job overview. Step timing appears beside its title, and output uses the remaining workspace height. Published logs are available for local and external jobs when GitHub permits reading the repository's Actions data; runner management access is not required. Downloads larger than 16 MiB are reported explicitly and can be viewed on GitHub. Pending, expired, or unavailable logs are identified clearly. mactions does not promise live streaming: where GitHub cannot supply output during execution, the page shows status and fetches the log after publication. Temporary download archives are removed after the request.

The runner details side panel also exposes local diagnostic and service logs. These are read directly from existing `_diag/Runner_*.log`, `_diag/Worker_*.log`, `logs/stdout.log`, and `logs/stderr.log`. The default follows the latest runner diagnostic file. You can pause updates, turn off automatic scrolling, or choose an existing historical file. Each response is limited to the last 64 KiB. No log copies, archive, or database is created; files removed by the runner are no longer available. Paths outside these managed logs, symlinks, and non-regular files are rejected.

Diagnostic and service logs are not the complete stdout/stderr transcript of workflow steps. Workflow output comes from GitHub's published job logs; mactions does not read the runner's transient upload spool.

The bundled GitHub CLI can also inspect repository history directly:

```sh
gh run list --repo OWNER/REPO
gh run view RUN_ID --repo OWNER/REPO --log
```

`gh run list` returns the latest 20 runs by default; add `--limit 100` or filters such as `--branch` and `--status` when needed. GitHub controls log availability and retention. The release bundle's `./libexec/gh` supports the same commands when a separate `gh` is not installed. No local recording is needed.
