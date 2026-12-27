//! Keeps this Mac's account and device names out of the job logs that GitHub stores.
//!
//! A runner folder sits inside the home folder, so nearly every job log names the macOS
//! account. The official runner runs the script named by `ACTIONS_RUNNER_HOOK_JOB_STARTED` as
//! the first step of each job, and an `::add-mask::` line printed there makes the runner
//! replace that text with `***` in everything it uploads afterwards.
use super::{commands::run, Native};
use crate::core::Runner;
use anyhow::{ensure, Context, Result};
use std::{
    ffi::{CStr, CString},
    fs,
    io::Write,
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt, PermissionsExt},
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

    /// The text to replace in job logs. The home folder path is specific enough to mask
    /// whatever the account is called; the bare names are masked only when distinctive.
    pub(super) fn masks(&self) -> Vec<String> {
        let home = self.home.trim_end_matches('/');
        let mut candidates = vec![];
        if home.starts_with('/') && home.len() > 1 {
            candidates.push(home.to_owned());
            // Runner paths are canonical, so a home folder behind a symlink has a second form.
            if let Ok(resolved) = fs::canonicalize(home) {
                candidates.push(resolved.to_string_lossy().into_owned());
            }
        }
        let names = [&self.account, &self.hostname]
            .into_iter()
            .chain(&self.device_names);
        candidates.extend(names.filter(|name| distinctive(name)).cloned());
        let mut masks: Vec<String> = vec![];
        for candidate in candidates {
            // The runner also masks each line of a value on its own, which could be anything.
            if !candidate.chars().any(char::is_control) && !masks.contains(&candidate) {
                masks.push(candidate);
            }
        }
        masks
    }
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
pub(super) fn script(masks: &[String]) -> String {
    let mut text = String::from(
        "#!/bin/sh\n\
         # Written by mactions each time one of its runners starts; edits are overwritten.\n\
         # GitHub Actions runs this file as the first step of every job on those runners.\n\
         # Each add-mask line makes the runner show *** instead of that text in the job log.\n\
         set +e\n\
         echo 'mactions: text that names the account or device of this runner appears as *** in this log.'\n",
    );
    for mask in masks {
        // The runner decodes percent sequences in a command's value, so a literal % is encoded.
        let value = mask.replace('%', "%25").replace('\'', "'\\''");
        text.push_str(&format!("printf '%s\\n' '::add-mask::{value}'\n"));
    }
    text.push_str("exit 0\n");
    text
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
fn install(shared: &Path, identity: &Identity) -> Result<PathBuf> {
    let folder = trusted_hook_folder(shared, true)?;
    let path = folder.join(SCRIPT_NAME);
    // A new file on every start, private from the moment it exists, so no other account can
    // hold it open for writing.
    let mut file = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempfile_in(&folder)?;
    file.write_all(script(&identity.masks()).as_bytes())?;
    // A rename swaps the file in one step, so a job starting now still reads a whole script.
    file.persist(&path).map_err(|failed| failed.error)?;
    Ok(path)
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
    /// removed, because the runner fails every job whose hook file is missing.
    pub(super) fn set_job_hook(&self, environment: &mut plist::Dictionary) {
        let ours = hook_folder(&self.shared).join(SCRIPT_NAME);
        let current = environment
            .get(HOOK_VARIABLE)
            .and_then(plist::Value::as_string);
        if current.is_some_and(|path| Path::new(path) != ours) {
            return;
        }
        match self
            .identity()
            .and_then(|identity| install(&self.shared, &identity))
        {
            Ok(path) => {
                environment.insert(
                    HOOK_VARIABLE.into(),
                    plist::Value::String(path.to_string_lossy().into_owned()),
                );
            }
            Err(_) => {
                environment.remove(HOOK_VARIABLE);
            }
        }
    }

    /// What a runner's job logs still reveal, given the hook its service names. Each entry
    /// states what is published and how to stop it.
    pub(super) fn hook_warnings(&self, r: &Runner, service_hook: Option<&str>) -> Vec<String> {
        let mut warnings = vec![];
        let ours = hook_folder(&self.shared).join(SCRIPT_NAME);
        // The runner loads `.env` over its service environment, so a hook named there wins.
        let overridden = fs::read_to_string(r.path.join(".env")).is_ok_and(|text| {
            text.trim_start_matches('\u{feff}').lines().any(|line| {
                line.split_once('=')
                    .is_some_and(|(key, _)| key == HOOK_VARIABLE)
            })
        });
        if overridden || service_hook.is_some_and(|path| Path::new(path) != ours) {
            warnings.push(format!(
                "mactions does not mask this Mac's account name in this runner's job logs on GitHub, because the runner's own configuration sets {HOOK_VARIABLE}."
            ));
        } else if let Err(reason) = trusted_hook_folder(&self.shared, false) {
            warnings.push(format!(
                "mactions cannot mask this Mac's account name in job logs because {reason}. Restart this runner once that is fixed."
            ));
        } else if r.enabled && service_hook.is_none() {
            // A stopped runner publishes nothing, and its next start adds the hook.
            warnings.push(
                "This runner's job logs on GitHub show this Mac's account name. Restart it to mask the name.".into(),
            );
        } else if r.enabled && !ours.is_file() {
            warnings.push(format!(
                "Jobs on this runner fail at \"Set up runner\" because {} is missing. Restart this runner to restore it.",
                ours.display()
            ));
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
