# Validation

## Repeatable checks

Run these checks against the current checkout rather than relying on historical test counts:

```sh
npm ci
npm run format
npm run check:all
```

Build the frontend before compiling Rust, which embeds `web/dist`. See [architecture](architecture.md) for module boundaries and the [README](../README.md) for development startup and packaging.

Root installation activates pre-commit and pre-push hooks. The complete check includes ESLint rule tests, formatting, strict types for all nested TS scripts and JavaScript configuration, frontend tests, the production build, rustfmt, Clippy, Rust tests, and installer/Homebrew distribution checks. [Tooling](agents/tooling.md) describes staged formatting and the Codex Stop hook.

## Installation and update checks

```sh
npm run test:install
npm run test:homebrew
cargo test installation::
```

The installer check uses an isolated temporary HOME, locally generated archive/checksum fixtures, and fake manager commands. It covers installer flags, PATH/service command dispatch, archive integrity, macOS compatibility, unsafe archive paths/links, and conflicting installation ownership. It makes no real GitHub request and installs no real launchd service. The Homebrew checks validate compatibility manifests, final archive checksums, licensed source archives, generated formula behavior, and Ruby syntax; they do not install a tap or run `brew services`.

Rust installation tests cover local-default settings, owned service/source validation, stable-release and checksum parsing, archive safety, operation locks, persistent update status, activation, and rollback. Their service/activation fixtures do not establish successful real login, reboot, or network authorization. See the remaining native checks below.

The [v0.1.0 release workflow](https://github.com/SuicaLondon/mactions/actions/runs/37150481955) completed signing/notarization and publishing successfully. Inspection of that arm64 archive found macOS 11.0 as the manager's deployment target and macOS 12.0 for bundled `gh 2.96.0`. Bundles now include `gh 2.108.0`, built for macOS 13.0, making macOS 13 the full bundle's binary floor; packaging rejects executables that need more. These inspections are separate from running the application on macOS 13. Hosted CI checks macOS 15; the native acceptance checks below remain incomplete, and the separate tap still requires publication.

For an optional real manager-service check, first package a local archive, then run:

```sh
npm run package
npm run test:manager -- dist/mactions-0.2.0-macos-arm64.tar.gz
```

This requires an Apple Silicon Mac with a current GUI login session and refuses to run when port 8787 is occupied. It installs the offline archive into a temporary HOME, uses a unique data directory/launchd label, checks actual manager service and network-setting restarts through version/data-directory/PID health, and verifies that uninstall preserves data and fixture credentials. It registers no real runner and makes no GitHub request. Cleanup removes its service and temporary files; launchd may retain an enabled override for the unique, now-absent label. The test is separate from `check:all`; it does not establish reboot/login or fresh-Mac Gatekeeper behavior.

## Homebrew source formula checks

[Homebrew core preparation](homebrew-core.md) documents a separate real source installation into a temporary local tap, followed by `brew test --force`, `brew audit --strict`, and `brew style`. Homebrew resolves Rust/Node build dependencies and the external `gh` runtime dependency. Language dependencies use their lockfiles in the fetch phase; compilation runs offline. The source formula does not bundle or replace `gh`.

The installed formula's functional test uses an isolated HOME/data directory and an unused loopback port. It verifies the offline runner list, HTTP version/data-directory/PID health, and embedded HTML/JavaScript/CSS, then terminates the manager. It starts no login service, registers no real runner, and makes no GitHub request. The generator's fixture tests and this installed functional test are different checks; only executing the Homebrew commands establishes the latter result.

The pull-request CI workflow adds the native source install, functional test, style check, and strict audit after `npm run check:all` on the selected Apple Silicon Mac. It uses an archive of the checked-out commit, a unique temporary tap, normal dependency resolution, isolated cache/trust, and `--skip-link`; its exit handler cleans the test keg and tap without automatic dependency removal. Local `check:all` covers generator fixtures, not this native installation. The new CI step's result must be checked against the relevant commit before reporting success.

A local archive and temporary-tap audit validate the checkout's implementation. They do not establish official acceptance. Some audits apply only in `homebrew/core`; full `--new --online` validation against a public licensed release remains pending, together with public-interest/repository-age gates, the supported-platform CI matrix, and maintainer review. No new public version or official submission is part of this preparation.

## Native integration smoke test

`npm run smoke -- PATH_TO_DARWIN_SVC_TEMPLATE PATH_TO_PLIST_TEMPLATE` uses an isolated temporary HOME and data directory, typed API and runner fixtures, and the official macOS service templates in a real user launchd domain. It exercises creation, local lifecycle, persistent stop state, labels, logs, embedded assets, archive reuse, and ordered deletion. It registers no live GitHub runner and removes its temporary service and files on exit. It also writes the job-log masking script under `/Users/Shared`, as any runner start does, and leaves it there. launchd may retain an override for the unique, now-absent test service.

Use the upstream [service script](https://github.com/actions/runner/blob/main/src/Misc/layoutbin/darwin.svc.sh.template) and [LaunchAgent template](https://github.com/actions/runner/blob/main/src/Misc/layoutbin/actions.runner.plist.template).

Build the release binary first with `npm run build` and `cargo build --release`. The test copies `target/release/mactions` and compares the assets it serves with `web/dist`. Local `check:all` does not run this test. Pull-request CI does. Run it locally for an earlier answer after changing the native adapter, the GitHub transport, or its fixtures.

A server on a loopback port stands in for the GitHub REST API, and a fixture `gh` supplies the sign-in. The release binary finds that server through `MACTIONS_TEST_GITHUB_PORT`, which holds a port number and so cannot name another host. While the variable is set, mactions says so on standard error and sends no sign-in other than the fixed `fixture-token`. Left set by accident, it stops GitHub requests with an error that names it. It cannot send a real sign-in anywhere. It also sets `GH_TOKEN` to a placeholder for each `gh` that it starts, except in `mactions auth`, so a real `gh` answers with the placeholder and neither reads nor renews the sign-in that it stores. The test checks that the fixture sign-in reaches the stand-in, and that creating a runner from a registration token, with no sign-in, reads only the public runner release. With the variable set, every GitHub API request for runners, jobs and the account goes to that port. mactions follows no redirect from the stand-in and downloads no runner package from GitHub, so the test puts its package in the downloads folder first. Without a package there that matches the release's checksum, runner creation stops with an error that names the variable. A value that is not a port number stops every command. Runner creation sends the stand-in one lookup of the runner release, and one fresh read of `gh auth token` decides what it carries. The fixture `gh` prints `fixture-token` when it is signed in and `fixture-signed-out` when it is not, and only the second leads to a lookup without a sign-in. If `gh` prints anything else, fails, takes too long or cannot start, creation stops before it sends a request, even from a registration token. A real `gh` without a sign-in exits with status 1, as it does when it cannot read its configuration or renew a sign-in, so a failure never counts as signed out. Creation also stops when the stand-in answers the lookup with an error. Otherwise the stand-in would answer a lookup that needs no sign-in, and creation would go on. The smoke test's `gh` gives one of the two fixture answers, and the test always has its package, so `cargo test` covers these cases. `native::tests` creates runners in the same stand-in mode. `tests/stand_in.rs` runs the command line with values that are not ports, and with a `gh` that notes the token it was given. Checking for a mactions update still asks GitHub, and `gh` and a runner package make their own connections, `gh` with the placeholder in place of its sign-in. The test never checks for an update, and its `gh` and its package are fixtures.

Pull-request CI runs the test in the `Check (arm64)` job after `npm run check:all`. The step builds the release binary, downloads both templates from one pinned `actions/runner` commit, checks them against the SHA-256 values recorded with that commit in `.github/workflows/ci.yml`, and runs the test. To follow a newer runner release, change the commit and both values together.

The step runs only on GitHub-hosted runners. There the job runs inside the desktop session of the signed-in account, so `gui/<uid>` is a login domain that loads and removes agents, and GitHub discards the machine after the job. On 2026-12-27 a hosted `macos-15` runner with macOS 15.8.3 reported `Aqua` from `launchctl managername`. A self-hosted Mac would keep what the test changes outside its temporary folder. The test's LaunchAgent would load into that Mac's own login session, beside its runner service, and launchd would keep one more override after every run. A job on a self-hosted Mac skips the step, and the smoke test does not run for that commit.

## Historical memory baseline

The [raw measurements](memory-measurements.json) describe an earlier Apple Silicon release build with an empty fleet, before the current onboarding and activity views. They are not measurements of the current UI or a representative runner fleet.

| Scenario                               | Manager RSS | Manager plus transient subprocesses |
| -------------------------------------- | ----------: | ----------------------------------: |
| Idle, empty fleet                      |    2.14 MiB |                            2.14 MiB |
| Repeated empty-fleet HTTP requests     |    2.92 MiB |                            2.92 MiB |
| Create request, missing authentication |    3.41 MiB |                            5.78 MiB |

Run `npm run --silent memory` to repeat the measurement. The harness samples resident set size approximately every 20 ms plus `ps` overhead; short peaks can be missed and shared pages can be counted more than once. The Node.js harness and its `ps` processes are excluded. No official runner or job was started, and browser memory was excluded. The create case measures authentication failure, not download, registration, or startup.

## Remaining release validation

- Complete real GitHub device authorization through SSH/LAN/Tailscale, confirm that the sign-in is renewed after it expires, and verify organization SSO approval against an authorized test organization.
- Exercise real runner registration, interruption of an active job, GitHub's final job conclusion, and remote label changes.
- Run a real job on a managed runner and read GitHub's copy of its log. Confirm that **Set up runner** succeeds, that the home folder path and account name show as `***`, and that GitHub drops a job output containing the home folder path. In a repository whose name contains the account name, confirm that a job output such as `ghcr.io/OWNER/app` and the deployment environment URL survive. With step debug logging on, confirm that the script's notice follows the unmasked folder paths. On a Mac whose host name equals its Bonjour name, change the host name with `scutil --set HostName`, confirm that the details panel asks for a restart, and confirm that a job after the restart masks the Bonjour name. Unit tests cover the script and the service environment, not a real job.
- Test the signed installer on a fresh Apple Silicon Mac without Rust, Node.js, Homebrew, or existing `gh`; verify PATH setup, first authorization, localhost access, and installation over SSH without a GUI login session.
- Verify manager and enabled-runner startup across actual logout/login and reboot; confirm manually stopped runners remain stopped and no pre-login startup is promised.
- Toggle LAN access from the Mac and a remote browser; verify manager reconnection and continued execution of an active runner job.
- Apply a real signed manager update while a runner job is active; verify data/job preservation, expected manager version/data-directory health, and restoration after an intentionally failed manager startup.
- Publish and test the separate Homebrew tap on a supported Mac: install, `brew test mactions`, service startup, upgrade, and manager-only uninstall.
- Test installer reruns, corrupted/incompatible downloads, failed service startup, and uninstall; confirm runner services, data, and GitHub credentials survive.
- Measure successful creation and a representative active multi-runner fleet on an 8 GB Mac.
- Run installation, GitHub authorization, service lifecycle, and update tests on macOS 13–14, and install an older release on macOS 12; the stated minimum is not yet a completed native test matrix. Intel distribution is outside this release.
- Verify Gatekeeper for the signed/notarized release on a fresh Mac with an internet connection.
