//! Validate launchd service ownership and inspect runner process trees.
use super::{commands::run, Native};
use crate::core::Runner;
use anyhow::{ensure, Context, Result};
use std::{collections::BTreeSet, fs, path::PathBuf, process::Command, time::Duration};

impl Native {
    pub(super) fn script(&self, r: &Runner, script: &str, args: &[&str]) -> Command {
        let mut cmd = Command::new(r.path.join(script));
        cmd.current_dir(&r.path).args(args);
        // Do not pass the host's GitHub token into runner configuration or future jobs.
        cmd.env_remove("RUNNER_REGISTRATION_TOKEN")
            .env_remove("GH_TOKEN")
            .env_remove("GITHUB_TOKEN")
            .env_remove("GH_ENTERPRISE_TOKEN")
            .env_remove("GITHUB_ENTERPRISE_TOKEN");
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("ACTIONS_RUNNER_INPUT_") {
                cmd.env_remove(key);
            }
        }
        cmd.env_remove("GITHUB_ACTIONS_RUNNER_SERVICE_TEMPLATE");
        cmd
    }

    pub(super) fn service(&self, r: &Runner) -> Result<Option<(PathBuf, String)>> {
        let dot_service = r.path.join(".service");
        let home = PathBuf::from(std::env::var_os("HOME").context("HOME missing")?);
        let path = if dot_service.exists() {
            PathBuf::from(fs::read_to_string(&dot_service)?.trim())
        } else {
            // svc.sh can be interrupted after writing the plist but before .service.
            // Recover only a plist whose working directory is this already-owned runner.
            let directory = home.join("Library/LaunchAgents");
            if !directory.exists() {
                return Ok(None);
            }
            let mut matches = vec![];
            for entry in fs::read_dir(directory)? {
                let path = entry?.path();
                if !path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.starts_with("actions.runner.") && s.ends_with(".plist"))
                {
                    continue;
                }
                if let Ok(value) = plist::Value::from_file(&path) {
                    if value
                        .as_dictionary()
                        .and_then(|d| d.get("WorkingDirectory"))
                        .and_then(plist::Value::as_string)
                        == r.path.to_str()
                    {
                        matches.push(path);
                    }
                }
            }
            ensure!(matches.len() <= 1, "Multiple services point to this managed runner; resolve the duplicate before continuing");
            match matches.pop() {
                Some(path) => path,
                None => return Ok(None),
            }
        };
        ensure!(
            path.parent() == Some(home.join("Library/LaunchAgents").as_path()),
            "Official service path is outside the current user's LaunchAgents directory"
        );
        if !path.exists() {
            return Ok(None);
        }
        let plist = plist::Value::from_file(&path)?;
        let dict = plist.as_dictionary().context("Invalid service plist")?;
        let label = dict
            .get("Label")
            .and_then(plist::Value::as_string)
            .context("Service has no label")?
            .to_string();
        ensure!(
            label.starts_with("actions.runner.")
                && path.file_name().and_then(|s| s.to_str()) == Some(&format!("{label}.plist")),
            "Invalid official service identity"
        );
        ensure!(
            dict.get("WorkingDirectory")
                .and_then(plist::Value::as_string)
                == r.path.to_str(),
            "Service does not belong to this managed runner"
        );
        let expected = r.path.join("runsvc.sh");
        ensure!(
            dict.get("ProgramArguments")
                .and_then(plist::Value::as_array)
                .and_then(|a| a.first())
                .and_then(plist::Value::as_string)
                == expected.to_str(),
            "Service entrypoint does not match this runner"
        );
        Ok(Some((path, label)))
    }

    pub(super) fn service_target(label: &str) -> String {
        format!("gui/{}/{label}", unsafe { libc::getuid() })
    }
    pub(super) fn service_info(&self, label: &str) -> Result<Option<String>> {
        let result = run(
            Command::new("/bin/launchctl").args(["print", &Self::service_target(label)]),
            None,
            Duration::from_secs(10),
        )?;
        if result.ok {
            return Ok(Some(result.text));
        }
        // Do not interpret arbitrary launchctl failures as proof of a stopped service.
        ensure!(
            result.text.contains("Could not find service")
                || result.text.contains("Could not find specified service"),
            "Could not inspect service: {}",
            result.text.trim()
        );
        Ok(None)
    }

    pub(super) fn process_tree(
        &self,
        r: &Runner,
        service_pid: Option<i32>,
    ) -> Result<Vec<(i32, String)>> {
        let output = process_snapshot(
            Command::new("/bin/ps").args(["-axo", "pid=,ppid=,lstart=,command="]),
        )?;
        let mut all = Vec::new();
        for line in output.lines() {
            let fields: Vec<_> = line.split_whitespace().collect();
            if fields.len() < 8 {
                continue;
            }
            if let (Ok(pid), Ok(ppid)) = (fields[0].parse::<i32>(), fields[1].parse::<i32>()) {
                all.push((pid, ppid, fields[2..7].join(" "), fields[7..].join(" ")));
            }
        }
        let prefix = format!("{}/", r.path.display());
        let mut selected = BTreeSet::new();
        if let Some(pid) = service_pid {
            selected.insert(pid);
        }
        for (pid, _, _, cmd) in &all {
            if cmd.contains(&prefix) && (*pid as u32) != std::process::id() {
                selected.insert(*pid);
            }
        }
        loop {
            let before = selected.len();
            for (pid, parent, _, _) in &all {
                if selected.contains(parent) {
                    selected.insert(*pid);
                }
            }
            if selected.len() == before {
                break;
            }
        }
        Ok(all
            .into_iter()
            .filter(|p| selected.contains(&p.0))
            .map(|p| (p.0, p.2))
            .collect())
    }
}

fn process_snapshot(command: &mut Command) -> Result<String> {
    let output = run(command, None, Duration::from_secs(10))?;
    ensure!(
        output.ok && !output.truncated,
        "Could not read the full process list. Check the runner on this Mac and retry."
    );
    Ok(output.text)
}

pub(super) fn service_pid(text: &str) -> Option<i32> {
    text.lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("pid = ")
                .and_then(|s| s.parse().ok())
        })
        .filter(|pid| *pid > 0)
}

/// The value of `name` in the environment launchd gave a loaded service, read from the text
/// of `launchctl print`. launchd keeps that environment until the service is unloaded.
pub(super) fn service_variable<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.lines()
        .skip_while(|line| line.trim() != "environment = {")
        .skip(1)
        .take_while(|line| line.trim() != "}")
        .find_map(|line| line.trim_start().strip_prefix(name)?.strip_prefix(" => "))
}

/// A point in time as seconds and nanoseconds since 1970, which is how macOS reports both a
/// process's start and a file's change.
pub(super) type Moment = (i64, i64);

/// When a process started, while it still exists.
pub(super) fn process_start(pid: i32) -> Option<Moment> {
    let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    // SAFETY: the pointer and size describe `info`, and proc_pidinfo writes only within it.
    let written = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    (written == size).then(|| {
        // SAFETY: proc_pidinfo returns the full size only after filling the whole record.
        let info = unsafe { info.assume_init() };
        (
            info.pbi_start_tvsec as i64,
            info.pbi_start_tvusec as i64 * 1000,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncated_process_list_cannot_establish_that_a_runner_stopped() {
        let error =
            process_snapshot(Command::new("/usr/bin/head").args(["-c", "3000000", "/dev/zero"]))
                .unwrap_err();
        assert!(error.to_string().contains("full process list"));
    }

    #[test]
    fn launchd_reports_the_environment_a_loaded_service_was_given() {
        // The layout of `launchctl print` for a LaunchAgent, with fixture values.
        let text = "gui/1000/actions.runner.example-build.fixture-1 = {\n\
            \tstate = running\n\
            \tinherited environment = {\n\
            \t\tACTIONS_RUNNER_HOOK_JOB_STARTED => /inherited/not-this.sh\n\
            \t}\n\
            \tdefault environment = {\n\
            \t\tPATH => /usr/bin:/bin:/usr/sbin:/sbin\n\
            \t}\n\
            \tenvironment = {\n\
            \t\tPATH => /usr/bin:/bin\n\
            \t\tACTIONS_RUNNER_HOOK_JOB_STARTED => /Users/Shared/mactions-1000/mask-job-logs.sh\n\
            \t\tACTIONS_RUNNER_SVC => 1\n\
            \t}\n\
            \truns = 1\n\
            \tpid = 4242\n\
            }\n";
        assert_eq!(
            service_variable(text, "ACTIONS_RUNNER_HOOK_JOB_STARTED"),
            Some("/Users/Shared/mactions-1000/mask-job-logs.sh")
        );
        assert_eq!(service_variable(text, "ACTIONS_RUNNER_SVC"), Some("1"));
        // A name that only starts like another one is a different variable.
        assert_eq!(service_variable(text, "ACTIONS_RUNNER"), None);
        assert_eq!(service_variable(text, "runs"), None);
        assert_eq!(service_pid(text), Some(4242));
    }

    #[test]
    fn a_running_process_reports_when_it_started() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let (started, _) = process_start(std::process::id() as i32).unwrap();
        assert!(started <= now && started > now - 3600, "{started} {now}");
        // Process IDs stop well below this one.
        assert_eq!(process_start(i32::MAX), None);
    }
}
