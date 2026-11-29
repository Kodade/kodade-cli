use std::path::PathBuf;
use std::process::Command;

pub fn cwd_of(pid: i32) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let output = Command::new("lsof")
            .args(["-a", "-p", &pid.to_string(), "-d", "cwd", "-Fn"])
            .output()
            .ok()?;
        parse_lsof_cwd(&String::from_utf8_lossy(&output.stdout))
    }
}

pub fn command_of(pid: i32) -> Option<String> {
    let output = Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "args="])
        .output()
        .ok()?;
    parse_ps_args(&String::from_utf8_lossy(&output.stdout))
}

pub fn start_identity(pid: i32) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let end = stat.rfind(')')?;
        let ticks = stat[end + 2..].split_whitespace().nth(19)?;
        Some(ticks.to_owned())
    }
    #[cfg(target_os = "macos")]
    {
        let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
        let read = unsafe {
            libc::proc_pidinfo(
                pid,
                libc::PROC_PIDTBSDINFO,
                0,
                info.as_mut_ptr().cast(),
                size,
            )
        };
        if read != size {
            return None;
        }
        let info = unsafe { info.assume_init() };
        Some(format!(
            "{}:{}",
            info.pbi_start_tvsec, info.pbi_start_tvusec
        ))
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = pid;
        None
    }
}

pub fn process_basename(command: &str) -> Option<String> {
    let first = command.split_whitespace().next()?;
    let name = std::path::Path::new(first).file_name()?.to_str()?;
    Some(name.trim_start_matches('-').to_owned())
}

pub fn shell_command(args: &[String]) -> String {
    args.iter()
        .map(|arg| shell_quote(arg))
        .collect::<Vec<_>>()
        .join(" ")
}

fn shell_quote(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', "'\\''"))
}

#[cfg(any(not(target_os = "linux"), test))]
fn parse_lsof_cwd(output: &str) -> Option<PathBuf> {
    output
        .lines()
        .find_map(|line| line.strip_prefix('n'))
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
}

fn parse_ps_args(output: &str) -> Option<String> {
    let trimmed = output.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_process_has_a_stable_kernel_start_identity() {
        let pid = std::process::id() as i32;
        let first = start_identity(pid).expect("kernel process identity");
        assert!(!first.is_empty());
        assert_eq!(start_identity(pid).as_deref(), Some(first.as_str()));
        assert!(start_identity(-1).is_none());
    }

    #[test]
    fn parses_lsof_cwd_field() {
        let sample = "p4321\nfcwd\nn/Users/keith/src/repo\n";
        assert_eq!(
            parse_lsof_cwd(sample),
            Some(PathBuf::from("/Users/keith/src/repo"))
        );
        assert_eq!(parse_lsof_cwd("p4321\nfcwd\n"), None);
        assert_eq!(parse_lsof_cwd(""), None);
    }

    #[test]
    fn parses_ps_args_line() {
        assert_eq!(
            parse_ps_args("/bin/zsh -l\n"),
            Some("/bin/zsh -l".to_owned())
        );
        assert_eq!(parse_ps_args("   \n"), None);
    }

    #[test]
    fn basename_strips_path_and_login_dash() {
        assert_eq!(process_basename("-zsh").as_deref(), Some("zsh"));
        assert_eq!(process_basename("/bin/zsh -l").as_deref(), Some("zsh"));
        assert_eq!(
            process_basename("node /usr/local/bin/claude").as_deref(),
            Some("node")
        );
        assert_eq!(process_basename("").as_deref(), None);
    }

    #[test]
    fn shell_command_single_quotes_each_argument() {
        assert_eq!(shell_command(&["claude".into()]), "'claude'");
        assert_eq!(
            shell_command(&["echo".into(), "a b".into()]),
            "'echo' 'a b'"
        );
        assert_eq!(shell_command(&["it's".into()]), "'it'\\''s'");
    }
}
