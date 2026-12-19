//! Capture command output without blocking on full pipes or leaking reader threads.
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::time::{Duration, Instant};

pub(crate) fn executable(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|path| path.join(name))
        .find(|path| {
            path.metadata()
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
}

pub(crate) fn command_output_with_timeout(
    command: Command,
    timeout: Duration,
) -> io::Result<Option<Output>> {
    command_output_with_limit(command, timeout, usize::MAX)
}

pub(crate) fn command_output_with_limit(
    mut command: Command,
    timeout: Duration,
    max_bytes: usize,
) -> io::Result<Option<Output>> {
    let deadline = Instant::now() + timeout;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()?;
    let result = collect_output(&mut child, deadline, max_bytes);
    finish_or_reap(&mut child, result)
}

pub(crate) fn command_with_input_timeout(
    mut command: Command,
    input: &[u8],
    timeout: Duration,
) -> io::Result<Option<ExitStatus>> {
    let deadline = Instant::now() + timeout;
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    let result = send_input(&mut child, input, deadline);
    finish_or_reap(&mut child, result)
}

fn finish_or_reap<T>(child: &mut Child, result: io::Result<Option<T>>) -> io::Result<Option<T>> {
    if !matches!(result, Ok(Some(_))) {
        // The private process group also covers shell wrappers whose children
        // might otherwise keep the pipes open after the wrapper exits.
        unsafe { libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL) };
        let _ = child.kill();
        child.wait()?;
    }
    result
}

fn send_input(
    child: &mut Child,
    mut input: &[u8],
    deadline: Instant,
) -> io::Result<Option<ExitStatus>> {
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("missing stdin pipe"))?;
    set_nonblocking(&stdin)?;
    while !input.is_empty() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(None);
        }
        match stdin.write(input) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(count) => input = &input[count..],
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                let mut descriptor = libc::pollfd {
                    fd: stdin.as_raw_fd(),
                    events: libc::POLLOUT,
                    revents: 0,
                };
                let millis = remaining
                    .as_nanos()
                    .div_ceil(1_000_000)
                    .min(i32::MAX as u128);
                let ready = unsafe { libc::poll(&mut descriptor, 1, millis as i32) };
                if ready < 0 {
                    let error = io::Error::last_os_error();
                    if error.kind() != io::ErrorKind::Interrupted {
                        return Err(error);
                    }
                }
            }
            Err(error) => return Err(error),
        }
    }
    drop(stdin);
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(None);
        }
        std::thread::sleep(remaining.min(Duration::from_millis(5)));
    }
}

fn collect_output(
    child: &mut Child,
    deadline: Instant,
    max_bytes: usize,
) -> io::Result<Option<Output>> {
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("missing stdout pipe"))?;
    let mut stderr = child
        .stderr
        .take()
        .ok_or_else(|| io::Error::other("missing stderr pipe"))?;
    set_nonblocking(&stdout)?;
    set_nonblocking(&stderr)?;
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut out_eof = false;
    let mut err_eof = false;
    let mut status = None;
    loop {
        if status.is_none() {
            status = child.try_wait()?;
        }
        if out_eof && err_eof {
            if let Some(status) = status {
                return Ok(Some(Output {
                    status,
                    stdout: out,
                    stderr: err,
                }));
            }
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(None);
        }
        let mut descriptors = [
            libc::pollfd {
                fd: if out_eof { -1 } else { stdout.as_raw_fd() },
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: if err_eof { -1 } else { stderr.as_raw_fd() },
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        // Check child exit at least every 10ms even if it has closed both pipes.
        let millis = remaining.as_nanos().div_ceil(1_000_000).min(10) as i32;
        let ready = unsafe {
            libc::poll(
                descriptors.as_mut_ptr(),
                descriptors.len() as libc::nfds_t,
                millis,
            )
        };
        if ready < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        }
        // Read a bounded chunk from each pipe per iteration so a continuous
        // writer cannot starve the other pipe or the deadline check.
        if !out_eof {
            out_eof = read_chunk(&mut stdout, &mut out)?;
        }
        if !err_eof {
            err_eof = read_chunk(&mut stderr, &mut err)?;
        }
        if out.len() + err.len() > max_bytes {
            return Ok(None);
        }
    }
}

fn set_nonblocking(pipe: &impl AsRawFd) -> io::Result<()> {
    let fd = pipe.as_raw_fd();
    // This descriptor belongs to the parent end of a private subprocess pipe.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn read_chunk(pipe: &mut impl Read, output: &mut Vec<u8>) -> io::Result<bool> {
    let mut bytes = [0; 16 * 1024];
    match pipe.read(&mut bytes) {
        Ok(0) => Ok(true),
        Ok(count) => {
            output.extend_from_slice(&bytes[..count]);
            Ok(false)
        }
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
            ) =>
        {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_input_larger_than_pipe_capacity_and_waits_for_eof() {
        let mut command = Command::new("sh");
        command.args(["-c", "test \"$(wc -c)\" -eq 262144"]);
        let status = command_with_input_timeout(command, &[b' '; 262144], Duration::from_secs(2))
            .unwrap()
            .unwrap();
        assert!(status.success());
    }

    #[test]
    fn stalled_stdin_reader_does_not_block_copy_indefinitely() {
        let mut command = Command::new("sleep");
        command.arg("60");
        let status =
            command_with_input_timeout(command, &[b'x'; 262144], Duration::from_millis(100))
                .unwrap();
        assert!(status.is_none());
    }

    #[test]
    fn oversized_output_is_rejected_instead_of_returning_a_truncated_image() {
        let mut command = Command::new("sh");
        command.args(["-c", "printf '%100000s' x"]);
        assert!(
            command_output_with_limit(command, Duration::from_secs(1), 1024)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn drains_both_pipes_while_running() {
        let mut command = Command::new("sh");
        command.args(["-c", "printf '%262144s' x; printf '%262144s' y >&2"]);
        let output = command_output_with_timeout(command, Duration::from_secs(2))
            .unwrap()
            .expect("output larger than pipe capacity must not time out");
        assert!(output.status.success());
        assert_eq!(output.stdout.len(), 262144);
        assert_eq!(output.stderr.len(), 262144);
        assert_eq!(output.stdout.last(), Some(&b'x'));
        assert_eq!(output.stderr.last(), Some(&b'y'));
    }

    #[test]
    fn times_out_and_reaps_stalled_child_even_with_closed_pipes() {
        for close_pipes in [false, true] {
            let path = std::env::temp_dir()
                .join(format!("paintcannon-stalled-{}.pid", std::process::id()));
            let script = format!(
                "printf '%s' \"$$\" > \"$PID_FILE\"; {} exec sleep 60",
                if close_pipes { "exec 1>&- 2>&-;" } else { "" },
            );
            let mut command = Command::new("sh");
            command.env("PID_FILE", &path).args(["-c", &script]);
            let start = Instant::now();
            let result = command_output_with_timeout(command, Duration::from_millis(250));
            let pid: libc::pid_t = std::fs::read_to_string(&path).unwrap().parse().unwrap();
            std::fs::remove_file(path).unwrap();
            assert!(result.unwrap().is_none());
            assert!(start.elapsed() < Duration::from_secs(2));
            // ECHILD proves the subprocess was reaped, not just signalled.
            assert_eq!(
                unsafe { libc::waitpid(pid, std::ptr::null_mut(), libc::WNOHANG) },
                -1
            );
            assert_eq!(
                io::Error::last_os_error().raw_os_error(),
                Some(libc::ECHILD)
            );
        }
    }

    #[test]
    fn preserves_output_and_nonzero_exit_status() {
        let mut command = Command::new("sh");
        command.args(["-c", "printf out; printf err >&2; exit 7"]);
        let output = command_output_with_timeout(command, Duration::from_secs(2))
            .unwrap()
            .unwrap();
        assert_eq!(output.status.code(), Some(7));
        assert_eq!(output.stdout, b"out");
        assert_eq!(output.stderr, b"err");
    }

    #[test]
    fn missing_command_returns_spawn_error() {
        let command = Command::new("/paintcannon-test/no-such-command");
        assert_eq!(
            command_output_with_timeout(command, Duration::from_secs(2))
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
    }
}
