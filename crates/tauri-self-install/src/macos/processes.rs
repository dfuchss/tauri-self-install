//! Running copies of the app, and starting the installed one.

use std::io;
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{Command, Stdio};

/// Waits (at most a minute, in case the user keeps the app open) until process `$1` ended,
/// then runs the program `$2` with `$3`.
const OPEN_AFTER_EXIT: &str = r#"
tries=0
while /bin/kill -0 "$1" 2>/dev/null; do
    tries=$((tries + 1))
    [ "$tries" -gt 600 ] && exit 1
    /bin/sleep 0.1
done
exec "$2" "$3"
"#;

/// Opens `bundle` once this process has ended. Until then `open` would only bring the running
/// app to the front.
pub(crate) fn open_after_exit(bundle: &Path) -> io::Result<()> {
    run_after_exit(std::process::id(), Path::new("/usr/bin/open"), bundle)
}

fn run_after_exit(pid: u32, program: &Path, argument: &Path) -> io::Result<()> {
    Command::new("/bin/sh")
        .args(["-c", OPEN_AFTER_EXIT, "sh", &pid.to_string()])
        .arg(program)
        .arg(argument)
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // Survives the signals of a terminal the app was started from.
        .process_group(0)
        .spawn()
        .map(|_child| ())
}

/// Whether a process runs an executable of `bundle`, from the list of `ps`.
pub(crate) fn is_running(bundle: &Path) -> Result<bool, String> {
    let output = Command::new("/bin/ps")
        .args(["-axo", "comm="])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|error| format!("Cannot list the running apps: {error}"))?;
    if !output.status.success() {
        return Err(format!("Cannot list the running apps: {}", output.status));
    }
    Ok(lists_executable_in(
        &String::from_utf8_lossy(&output.stdout),
        bundle,
    ))
}

/// Whether a line of `executables` (full paths) lies in `bundle`.
fn lists_executable_in(executables: &str, bundle: &Path) -> bool {
    executables
        .lines()
        .any(|executable| Path::new(executable).starts_with(bundle))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn finds_processes_of_the_bundle_only() {
        let list = "/sbin/launchd\n/Applications/Demo Mail.app/Contents/MacOS/demo\n";
        let running = |bundle: &str| lists_executable_in(list, Path::new(bundle));
        assert!(running("/Applications/Demo Mail.app"));
        assert!(!running("/Applications/Demo.app"));
        assert!(!running("/Applications/Demo Mail.app.previous"));
    }

    #[test]
    fn this_test_is_running() {
        let folder = std::env::current_exe().unwrap();
        assert!(is_running(folder.parent().unwrap()).unwrap());
        assert!(!is_running(Path::new("/nowhere/Demo.app")).unwrap());
    }

    #[test]
    fn the_program_starts_after_the_process_ended() {
        let root = tempfile::tempdir().unwrap();
        // Quotes and dollar signs reach the program as they are.
        let marker = root.path().join("it's $HOME \"here\"");
        let mut process = Command::new("/bin/sleep").arg("60").spawn().unwrap();
        run_after_exit(process.id(), Path::new("/usr/bin/touch"), &marker).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert!(!marker.exists());
        process.kill().unwrap();
        process.wait().unwrap();
        let limit = Instant::now() + Duration::from_secs(20);
        while !marker.exists() {
            assert!(Instant::now() < limit, "the program did not start");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}
