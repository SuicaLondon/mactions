//! Keeps this Mac's account and device names out of the job logs that GitHub stores.
//!
//! A runner folder sits inside the home folder, so nearly every job log names the macOS
//! account. The official runner runs the script named by `ACTIONS_RUNNER_HOOK_JOB_STARTED` as
//! the first step of each job, and an `::add-mask::` line printed there makes the runner
//! replace that text with `***` in everything it uploads afterwards.
use super::{
    commands::run,
    service::{process_start, service_pid, service_variable, Moment},
    Native,
};
use crate::{
    core::Runner,
    local_files::{open_at, open_directory},
};
use anyhow::{ensure, Context, Result};
use std::{
    ffi::{CStr, CString},
    fs,
    io::{self, Read, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

pub(super) const HOOK_VARIABLE: &str = "ACTIONS_RUNNER_HOOK_JOB_STARTED";
/// The runner prints the hook's path before any mask exists, so the hook cannot live in a home
/// folder. macOS provides this folder to every account.
pub(super) const SHARED_FOLDER: &str = "/Users/Shared";
const SCRIPT_NAME: &str = "mask-job-logs.sh";
/// In a runner's folder, why its last start could not write the hook. The start and the
/// dashboard can be separate processes, so the reason has to outlive the one that met it.
const FAILURE_NOTE: &str = ".masking-error";
/// The most that is read of that note, in bytes. Every code mactions writes is far shorter.
const NOTE_LIMIT: u64 = 1024;
/// The largest `.env` that mactions reads, in bytes. A runner's own holds a few short lines.
const DOT_ENV_LIMIT: u64 = 1024 * 1024;
/// More than any hook mactions writes. A longer file in the hook's place is not read.
const SCRIPT_LIMIT: u64 = 64 * 1024;

/// Words for a Mac or its job. A name made only of these says nothing about its owner, and
/// masking one would replace ordinary log text.
const GENERIC_WORDS: &[&str] = &[
    "actions",
    "admin",
    "administrator",
    "agent",
    "air",
    "apple",
    "bot",
    "build",
    "builder",
    "cd",
    "ci",
    "deploy",
    "dev",
    "developer",
    "dhcp",
    "gh",
    "github",
    "guest",
    "host",
    "imac",
    "ip",
    "jenkins",
    "lan",
    "local",
    "localhost",
    "m1",
    "m2",
    "m3",
    "m4",
    "m5",
    "mac",
    "macbook",
    "macos",
    "master",
    "mini",
    "node",
    "pro",
    "qa",
    "root",
    "runner",
    "server",
    "service",
    "shared",
    "studio",
    "swift",
    "test",
    "tester",
    "user",
    "work",
    "worker",
    "xcode",
];

/// Why a start could not write the hook. The note holds one of these codes and the dashboard
/// shows the advice for it. A job can write to a runner's folder, so nothing that the note or
/// the system says is ever shown.
#[derive(Clone, Copy)]
enum Failure {
    /// macOS gave no usable name and home folder for the account.
    Account,
    /// The hook folder was missing and could not be created, or other accounts could change it.
    Folder,
    /// The hook folder or its disk takes no new files.
    ReadOnly,
    /// macOS refused to create or replace the hook.
    Denied,
    /// The disk is full, or the account is over its quota.
    Full,
    /// Anything else that stopped the write.
    Other,
}

impl Failure {
    const ALL: [Self; 6] = [
        Self::Account,
        Self::Folder,
        Self::ReadOnly,
        Self::Denied,
        Self::Full,
        Self::Other,
    ];

    /// What the note holds for this failure.
    fn code(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Folder => "folder",
            Self::ReadOnly => "read-only",
            Self::Denied => "denied",
            Self::Full => "full",
            Self::Other => "other",
        }
    }

    /// What the owner has to do before a restart can help, where `folder` is the hook folder.
    fn advice(self, folder: &Path) -> String {
        let folder = folder.display();
        match self {
            Self::Account => "macOS gave no usable name and home folder for this account. Check the account in System Settings, then restart this runner.".into(),
            Self::Folder => format!(
                "Make {folder} a folder that only this account can change, then restart this runner."
            ),
            Self::ReadOnly => format!(
                "{folder} takes no new files from this account. Make it writable, then restart this runner."
            ),
            Self::Denied => format!(
                "macOS refused the change in {folder}. Check the permissions and locks on that folder and on the script in it, then restart this runner."
            ),
            Self::Full => format!(
                "The disk that holds {folder} is full, or this account is over its quota there. Free some space, then restart this runner."
            ),
            Self::Other => format!(
                "Check that this account can create and replace files in {folder}, then restart this runner."
            ),
        }
    }
}

/// Sorts a failed write by the kind of error the system reported, never by its text.
impl From<io::ErrorKind> for Failure {
    fn from(kind: io::ErrorKind) -> Self {
        match kind {
            io::ErrorKind::PermissionDenied => Self::Denied,
            io::ErrorKind::ReadOnlyFilesystem => Self::ReadOnly,
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::Full,
            _ => Self::Other,
        }
    }
}

/// The names by which a job log identifies the Mac that ran it.
#[derive(Clone)]
pub(super) struct Identity {
    pub(super) account: String,
    pub(super) home: String,
    /// The host name up to its first dot, which the runner prints as "Machine name".
    pub(super) hostname: String,
    /// The Bonjour and computer names, which tools such as Xcode print.
    pub(super) device_names: Vec<String>,
}

impl Identity {
    fn current() -> Result<Self> {
        let (account, home) = account()?;
        let device_names = ["LocalHostName", "ComputerName"]
            .iter()
            .filter_map(|key| {
                let output = run(
                    Command::new("/usr/sbin/scutil").args(["--get", key]),
                    None,
                    Duration::from_secs(5),
                )
                .ok()?;
                output.ok.then(|| output.text.trim().to_owned())
            })
            .collect();
        Ok(Self {
            account,
            home,
            hostname: hostname(),
            device_names,
        })
    }

    /// The home folder path, which is specific enough to mask whatever the account is called.
    fn paths(&self) -> Vec<String> {
        let home = self.home.trim_end_matches('/');
        let mut paths = vec![];
        if home.starts_with('/') && home.len() > 1 {
            paths.push(home.to_owned());
            // Runner paths are canonical, so a home folder behind a symlink has a second form.
            if let Ok(resolved) = fs::canonicalize(home) {
                paths.push(resolved.to_string_lossy().into_owned());
            }
        }
        maskable(paths)
    }

    /// The bare names worth masking: distinctive ones that the runner has not already printed.
    /// It prints the host name as "Machine name" before the hook runs, so a mask for that name
    /// would hide nothing and still cost the job outputs that contain it.
    fn names(&self) -> Vec<String> {
        let names = std::iter::once(&self.account).chain(&self.device_names);
        maskable(
            names
                .filter(|name| distinctive(name) && !name.eq_ignore_ascii_case(&self.hostname))
                .cloned()
                .collect(),
        )
    }
}

/// Drops repeats, and text that the runner could not mask as one value.
fn maskable(candidates: Vec<String>) -> Vec<String> {
    let mut masks: Vec<String> = vec![];
    for candidate in candidates {
        // The runner also masks each line of a value on its own, which could be anything.
        if !candidate.chars().any(char::is_control) && !masks.contains(&candidate) {
            masks.push(candidate);
        }
    }
    masks
}

/// True when a name says nothing about who owns the Mac, such as `Mac-mini` or `runner-2`.
pub(super) fn generic(name: &str) -> bool {
    let mut words = GENERIC_WORDS.to_vec();
    // Longest first, so removing `mac` does not leave the `book` of `macbook` behind.
    words.sort_by_key(|word| std::cmp::Reverse(word.len()));
    let mut rest = name.to_lowercase();
    for word in words {
        rest = rest.replace(word, " ");
    }
    !rest.chars().any(char::is_alphabetic)
}

/// GitHub replaces a masked value wherever it occurs, even inside another word, and drops job
/// outputs that contain one. A short or generic name would do that to ordinary text.
fn distinctive(name: &str) -> bool {
    name.chars().count() >= 5 && !generic(name)
}

/// The hook's text. The runner starts it with `bash -e` and fails the job when the hook fails,
/// so the hook turns that option off and always exits 0.
fn script(paths: &[String], names: &[String]) -> String {
    let mut text = String::from(
        "#!/bin/sh\n\
         # Written by mactions each time one of its runners starts; edits are overwritten.\n\
         # GitHub Actions runs this file as the first step of every job on those runners.\n\
         # Each add-mask line makes the runner show *** instead of that text in the job log.\n\
         set +e\n\
         echo 'mactions: from this step on, *** in this log can also stand for the home folder path, the account name or a name of this Mac.'\n\
         # With step debug logging on, the runner prints its folder paths before any hook runs.\n\
         if [ -n \"$RUNNER_DEBUG\" ]; then\n\
         \x20 echo 'mactions: step debug logging is on. Before this step the runner printed its folder paths, which name this account, and no mask covers those lines.'\n\
         fi\n",
    );
    for path in paths {
        text.push_str(&format!("{}\n", add_mask(path)));
    }
    if !names.is_empty() {
        // The runner drops a job output or an environment URL that contains a masked value.
        text.push_str(
            "# A name inside the repository's own name is public already. Masking it would only\n\
             # make the runner drop job outputs such as ghcr.io/OWNER/app.\n\
             repository=$(printf '%s' \"$GITHUB_REPOSITORY\" | /usr/bin/tr '[:upper:]' '[:lower:]')\n",
        );
    }
    for name in names {
        text.push_str(&format!(
            "case \"$repository\" in *{}*) ;; *) {} ;; esac\n",
            quoted(&name.to_lowercase()),
            add_mask(name)
        ));
    }
    text.push_str("exit 0\n");
    text
}

/// A shell command that registers one mask with the runner.
fn add_mask(value: &str) -> String {
    // The runner decodes percent sequences in a command's value, so a literal % is encoded.
    let command = format!("::add-mask::{}", value.replace('%', "%25"));
    format!("printf '%s\\n' {}", quoted(&command))
}

/// `text` as one literal word of a shell command.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Where this account's hook lives under the shared folder.
fn hook_folder(shared: &Path) -> PathBuf {
    // SAFETY: geteuid has no preconditions and cannot fail.
    shared.join(format!("mactions-{}", unsafe { libc::geteuid() }))
}

/// Confirms that only this account can change the hook folder, creating it when asked. Every
/// account can write to the shared folder, so anything less would let another account run its
/// own script inside this account's jobs.
fn trusted_hook_folder(shared: &Path, create: bool) -> Result<PathBuf> {
    // SAFETY: geteuid has no preconditions and cannot fail.
    let uid = unsafe { libc::geteuid() };
    let parent = fs::symlink_metadata(shared)
        .ok()
        .filter(fs::Metadata::is_dir)
        .with_context(|| format!("{} is not a folder", shared.display()))?;
    // The sticky bit stops other accounts from renaming or removing this account's folder.
    ensure!(
        (parent.uid() == 0 || parent.uid() == uid)
            && (parent.mode() & 0o022 == 0 || parent.mode() & 0o1000 != 0),
        "other accounts can replace what is in {}",
        shared.display()
    );
    let folder = hook_folder(shared);
    if create {
        // This fails when something already has the name, which the check below then judges.
        let _ = fs::DirBuilder::new().mode(0o700).create(&folder);
    }
    // Not following links: a link placed here by another account must not pass as the folder.
    match fs::symlink_metadata(&folder) {
        Ok(found) => ensure!(
            found.is_dir() && found.uid() == uid && found.mode() & 0o022 == 0,
            "{} is not a folder that only this account can change",
            folder.display()
        ),
        // Before the first start creates the folder, it is enough that this account could.
        Err(_) => ensure!(
            !create && can_add_to(shared),
            "this account cannot create {}",
            folder.display()
        ),
    }
    Ok(folder)
}

/// True when this account may create entries in `folder`.
fn can_add_to(folder: &Path) -> bool {
    let Ok(path) = CString::new(folder.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `path` is a NUL-terminated string that lives until the call returns.
    unsafe { libc::access(path.as_ptr(), libc::W_OK | libc::X_OK) == 0 }
}

/// Writes the hook and returns its path.
fn install(shared: &Path, identity: &Identity) -> Result<PathBuf, Failure> {
    let folder = trusted_hook_folder(shared, true).map_err(|_| Failure::Folder)?;
    let path = folder.join(SCRIPT_NAME);
    let text = script(&identity.paths(), &identity.names());
    let written = if can_add_to(&folder) {
        write_private(&folder, SCRIPT_NAME, &text, 0o700)
            .map_err(|error| Failure::from(error.kind()))
    } else {
        // A folder this account owns can still refuse it, for example in mode 0500.
        Err(Failure::ReadOnly)
    };
    let in_place = || private_text(&folder, SCRIPT_NAME, SCRIPT_LIMIT);
    match written {
        // The script in place already says this, so a failed write does not turn masking off.
        Err(_) if in_place().as_deref() == Some(text.as_str()) => Ok(path),
        written => written.map(|()| path),
    }
}

/// The text of the file `name` in `folder`, when this account owns it, no other account can
/// write to it, it has no second name and it holds at most `limit` bytes. A job can put
/// anything into a runner's folder, so a link is not followed and a pipe is not waited on.
fn private_text(folder: &Path, name: &str, limit: u64) -> Option<String> {
    let file = open_at(&open_directory(folder).ok()?, name, false).ok()?;
    let found = file.metadata().ok()?;
    // SAFETY: geteuid has no preconditions and cannot fail.
    let uid = unsafe { libc::geteuid() };
    let private =
        found.is_file() && found.uid() == uid && found.nlink() == 1 && found.mode() & 0o022 == 0;
    if !private || found.len() > limit {
        return None;
    }
    let mut text = String::new();
    // The limit holds even when the file grows after the check.
    file.take(limit).read_to_string(&mut text).ok()?;
    Some(text)
}

/// Puts `text` at `name` in `folder` in one step, as a new file with `mode`.
fn write_private(folder: &Path, name: &str, text: &str, mode: u32) -> std::io::Result<()> {
    // A new file on every write, private from the moment it exists, so no other account can
    // hold it open for writing.
    let mut file = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(mode))
        .tempfile_in(folder)?;
    file.write_all(text.as_bytes())?;
    // A rename swaps the file in one step, so a job starting now still reads a whole script.
    // It replaces a link or a pipe that has the name and writes through neither.
    file.persist(folder.join(name))
        .map_err(|failed| failed.error)?;
    Ok(())
}

/// True when the hook in `folder` registers every mask that `identity` calls for now. A hook
/// written before the Mac or its host name was renamed can lack one, and a file there that is
/// not this account's own counts as registering none.
fn masks_all(folder: &Path, identity: &Identity) -> bool {
    let (paths, names) = (identity.paths(), identity.names());
    private_text(folder, SCRIPT_NAME, SCRIPT_LIMIT).is_some_and(|hook| {
        paths
            .iter()
            .chain(&names)
            .all(|value| hook.contains(&add_mask(value)))
    })
}

/// Why this runner's last start left masking off, when the note is one that the start could
/// have written: this account's own small file holding exactly one code. Anything else there
/// counts as no note, and no text from it reaches a warning.
fn noted_failure(runner_folder: &Path) -> Option<Failure> {
    let code = private_text(runner_folder, FAILURE_NOTE, NOTE_LIMIT)?;
    Failure::ALL
        .into_iter()
        .find(|failure| failure.code() == code)
}

/// Whether a runner's `.env` names the job hook. `Some(false)` also stands for no file, and
/// `None` for something there that mactions cannot read as the runner reads its settings,
/// which must not pass for a file without a hook.
fn dot_env_names_hook(runner_folder: &Path) -> Option<bool> {
    let path = runner_folder.join(".env");
    // The runner follows a link here, so this does too. A link can lead to a pipe or a
    // terminal, and the open neither waits for one nor adopts it.
    let opened = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(&path);
    let Ok(file) = opened else {
        // Only a name that nothing has counts as no file. A link to nothing has the name,
        // and the runner does not start on one.
        let absent =
            fs::symlink_metadata(&path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound);
        return absent.then_some(false);
    };
    let found = file.metadata().ok()?;
    if !found.is_file() || found.len() > DOT_ENV_LIMIT {
        return None;
    }
    let mut bytes = vec![];
    // One byte past the limit shows a file that grew after the check.
    file.take(DOT_ENV_LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > DOT_ENV_LIMIT {
        return None;
    }
    // The runner reads a file that begins with a UTF-16 or UTF-32 byte order mark in that
    // encoding, so the lines it finds there are not the ones found here.
    let marks: [&[u8]; 3] = [&[0xff, 0xfe], &[0xfe, 0xff], &[0, 0, 0xfe, 0xff]];
    if marks.iter().any(|mark| bytes.starts_with(mark)) {
        return None;
    }
    // The runner reads bytes that are not UTF-8 as replacement characters and ends a line at
    // either a line feed or a carriage return.
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.trim_start_matches('\u{feff}').split(['\r', '\n']);
    Some(lines.any(|line| {
        line.split_once('=')
            .is_some_and(|(key, _)| key == HOOK_VARIABLE)
    }))
}

/// When a runner's `.env` last changed. A change time moves on every edit, rename and
/// replacement, and unlike a modification time it cannot be set back.
fn dot_env_changed(runner_folder: &Path) -> Option<Moment> {
    let changed = |found: fs::Metadata| (found.ctime(), found.ctime_nsec());
    let path = runner_folder.join(".env");
    // A link changes when it is replaced, and the file behind it when that is edited.
    [fs::symlink_metadata(&path), fs::metadata(&path)]
        .into_iter()
        .flatten()
        .map(changed)
        .max()
        // Only the folder records that a file was removed from it.
        .or_else(|| fs::metadata(runner_folder).ok().map(changed))
}

/// This account's name and home folder from the user database. One hook serves every runner of
/// the account, so it must not follow a redirected `HOME`.
fn account() -> Result<(String, String)> {
    let mut record = std::mem::MaybeUninit::<libc::passwd>::uninit();
    let mut text: [libc::c_char; 4096] = [0; 4096];
    let mut found = std::ptr::null_mut();
    // SAFETY: each pointer refers to a live local of the stated size, and getpwuid_r writes
    // only within them.
    let status = unsafe {
        libc::getpwuid_r(
            libc::geteuid(),
            record.as_mut_ptr(),
            text.as_mut_ptr(),
            text.len(),
            &mut found,
        )
    };
    ensure!(
        status == 0 && !found.is_null(),
        "Could not read this account's user record"
    );
    // SAFETY: a non-null result means getpwuid_r filled the record, and its strings are
    // NUL-terminated inside `text`, which outlives both borrows.
    let (name, home) = unsafe {
        let record = record.assume_init();
        (
            CStr::from_ptr(record.pw_name),
            CStr::from_ptr(record.pw_dir),
        )
    };
    Ok((name.to_str()?.to_owned(), home.to_str()?.to_owned()))
}

/// The host name up to its first dot, as the runner reads it for its "Machine name" line. Empty
/// when macOS reports none.
fn hostname() -> String {
    let mut buffer = [0u8; 256];
    // SAFETY: the pointer and length describe `buffer`, and gethostname writes within it.
    if unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) } != 0 {
        return String::new();
    }
    let end = buffer
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(buffer.len());
    let name = String::from_utf8_lossy(&buffer[..end]);
    name.split('.').next().unwrap_or_default().to_owned()
}

impl Native {
    fn identity(&self) -> Result<Identity> {
        match &self.identity {
            Some(identity) => Ok(identity.clone()),
            None => Identity::current(),
        }
    }

    /// Points a runner's service at the masking hook and writes the hook again. An
    /// administrator's own hook stays. A pointer to a hook that cannot be written safely is
    /// removed, because the runner fails every job whose hook file is missing, and the cause
    /// is kept as a code for `hook_warnings`.
    pub(super) fn set_job_hook(&self, r: &Runner, environment: &mut plist::Dictionary) {
        let ours = hook_folder(&self.shared).join(SCRIPT_NAME);
        let current = environment
            .get(HOOK_VARIABLE)
            .and_then(plist::Value::as_string);
        if current.is_some_and(|path| Path::new(path) != ours) {
            return;
        }
        match self
            .identity()
            .map_err(|_| Failure::Account)
            .and_then(|identity| install(&self.shared, &identity))
        {
            Ok(path) => {
                environment.insert(
                    HOOK_VARIABLE.into(),
                    plist::Value::String(path.to_string_lossy().into_owned()),
                );
                // This removes a link that has the name, and never what the link leads to.
                let _ = fs::remove_file(r.path.join(FAILURE_NOTE));
            }
            Err(failure) => {
                environment.remove(HOOK_VARIABLE);
                // Best effort: without the note, the warning only loses its advice.
                let _ = write_private(&r.path, FAILURE_NOTE, failure.code(), 0o600);
            }
        }
    }

    /// What a runner's job logs still reveal, read from its service. `loaded` is what
    /// `launchctl print` says about the service, or `None` when launchd has not loaded it, and
    /// `service_file` is the service's plist.
    pub(super) fn service_warnings(
        &self,
        r: &Runner,
        service_file: &Path,
        loaded: Result<Option<String>>,
    ) -> Vec<String> {
        match loaded {
            // launchd keeps the environment it loaded, so its copy says what a running runner
            // was given, whatever the plist says by now.
            Ok(Some(loaded)) => self.hook_warnings(
                r,
                service_variable(&loaded, HOOK_VARIABLE),
                // A process whose start cannot be read counts as older than any change.
                service_pid(&loaded).map(|pid| process_start(pid).unwrap_or_default()),
            ),
            // Nothing runs, and the next start begins from the plist.
            Ok(None) => {
                let hook = plist::Value::from_file(service_file)
                    .ok()
                    .and_then(|service| {
                        service
                            .as_dictionary()?
                            .get("EnvironmentVariables")?
                            .as_dictionary()?
                            .get(HOOK_VARIABLE)?
                            .as_string()
                            .map(str::to_owned)
                    });
                self.hook_warnings(r, hook.as_deref(), None)
            }
            Err(_) => vec![
                "mactions cannot tell whether this runner masks its job logs, because it could not inspect the runner's service. Check the runner on this Mac, then retry.".into(),
            ],
        }
    }

    /// What a runner's job logs still reveal. `service_hook` is the hook its service names and
    /// `started` is when the service's process began, if one is running. Each entry states
    /// what is published and how to stop it.
    pub(super) fn hook_warnings(
        &self,
        r: &Runner,
        service_hook: Option<&str>,
        started: Option<Moment>,
    ) -> Vec<String> {
        let mut warnings = vec![];
        let ours = hook_folder(&self.shared).join(SCRIPT_NAME);
        // The runner loads `.env` over its service environment, so a hook named there wins.
        let dot_env_hook = dot_env_names_hook(&r.path);
        // The runner reads `.env` once, as it starts. A file that changed since then no longer
        // says which hook the running runner uses.
        let changed_since_start = started.is_some_and(|started| {
            dot_env_changed(&r.path).is_none_or(|changed| changed >= started)
        });
        if dot_env_hook.is_none() {
            // A restart cannot settle this while the file stays as it is, so this comes before
            // a change since the start.
            warnings.push(
                "mactions cannot tell whether this runner masks its job logs, because it cannot read the runner's .env file. Make .env a plain UTF-8 text file of at most 1 MB that this account can read, then restart this runner."
                    .into(),
            );
        } else if changed_since_start {
            warnings.push(
                if r.path.join(".env").exists() {
                    "mactions cannot tell whether this runner masks its job logs, because the runner's .env file changed after the runner started. Restart this runner to apply the change."
                } else {
                    // The runner changes its own folder as it runs, so without the file a
                    // restart settles this only until the folder changes again.
                    "mactions cannot tell whether this runner masks its job logs, because the runner's .env file is missing and may have been removed after the runner started. Put an empty .env file in the runner's folder, then restart this runner."
                }
                .into(),
            );
        } else if dot_env_hook == Some(true)
            || service_hook.is_some_and(|path| Path::new(path) != ours)
        {
            warnings.push(format!(
                "mactions does not mask this Mac's account name in this runner's job logs on GitHub, because the runner's own configuration sets {HOOK_VARIABLE}."
            ));
        } else if let Err(reason) = trusted_hook_folder(&self.shared, false) {
            warnings.push(format!(
                "mactions cannot mask this Mac's account name in job logs because {reason}. Restart this runner once that is fixed."
            ));
        } else if r.enabled && service_hook.is_none() {
            // A stopped runner publishes nothing, and its next start adds the hook.
            warnings.push(match noted_failure(&r.path) {
                // Restarting cannot help until whatever stopped the last start is fixed.
                Some(failure) => format!(
                    "This runner's job logs on GitHub show this Mac's account name, because mactions could not write its masking script when the runner started. {}",
                    failure.advice(&hook_folder(&self.shared))
                ),
                None => "This runner's job logs on GitHub show this Mac's account name. Restart it to mask the name.".into(),
            });
        } else if r.enabled && !ours.is_file() {
            warnings.push(format!(
                "Jobs on this runner fail at \"Set up runner\" because {} is missing. Restart this runner to restore it.",
                ours.display()
            ));
        } else if r.enabled
            && !self
                .identity()
                .is_ok_and(|identity| masks_all(&hook_folder(&self.shared), &identity))
        {
            // The script holds the names read when a runner last started. One start writes it
            // again for every runner of this account.
            warnings.push(
                "This runner's job logs on GitHub can show a name of this account or this Mac, because the masking script does not cover every name they have now. Restart this runner to write the script again."
                    .into(),
            );
        }
        // The runner prints this name while setting up the job, before any hook can mask it.
        let hostname = match &self.identity {
            Some(identity) => identity.hostname.clone(),
            None => hostname(),
        };
        if !generic(&hostname) {
            warnings.push(format!(
                "Job logs on GitHub show this Mac's name, {hostname}. To publish a neutral name instead, run as an administrator: sudo scutil --set HostName NAME"
            ));
        }
        warnings
    }
}

#[cfg(test)]
mod tests {
    use super::Failure;
    use std::io;

    #[test]
    fn a_failed_write_is_sorted_by_the_kind_of_error_the_system_reported() {
        // A note written by one version is read by the next, so these words stay as they are.
        assert_eq!(
            Failure::ALL.map(Failure::code),
            ["account", "folder", "read-only", "denied", "full", "other"]
        );
        let sorted = [
            (libc::ENOSPC, "full"),
            (libc::EDQUOT, "full"),
            (libc::EROFS, "read-only"),
            (libc::EACCES, "denied"),
            (libc::EPERM, "denied"),
            (libc::EIO, "other"),
        ];
        for (errno, code) in sorted {
            let error = io::Error::from_raw_os_error(errno);
            assert_eq!(Failure::from(error.kind()).code(), code, "{error}");
        }
    }
}
