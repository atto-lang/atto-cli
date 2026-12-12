//! Native direct-child fixture supervisor. Not a production process-tree sandbox.
//! Only tests can launch a child; no arbitrary executable API is exposed.
#[cfg(test)]
mod tests {
    use std::io::{self, Read, Write};
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
    use std::time::{Duration, Instant};

    const MAX_BYTES: usize = 64 * 1024;
    #[derive(Debug, Eq, PartialEq)]
    enum Failure {
        Invalid,
        Cancelled,
        Timeout,
        OutputLimit,
        Spawn,
        Pipe,
        Exit,
        Termination,
    }
    #[derive(Debug, Eq, PartialEq)]
    struct Output {
        stdout: Vec<u8>,
        stderr: Vec<u8>,
    }
    enum Event {
        Data(usize, Vec<u8>),
        Eof(usize),
        Error,
    }

    fn drain(mut pipe: impl Read, stream: usize, tx: SyncSender<Event>) {
        let mut buf = [0u8; 4096];
        loop {
            match pipe.read(&mut buf) {
                Ok(0) => {
                    let _ = tx.send(Event::Eof(stream));
                    return;
                }
                Ok(n) => {
                    if tx.send(Event::Data(stream, buf[..n].to_vec())).is_err() {
                        return;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    let _ = tx.send(Event::Error);
                    return;
                }
            }
        }
    }

    // Do not block on join/wait after a failed kill. The fixed fixture has no
    // descendants. A general child can retain pipe handles or evade termination.
    fn terminate(child: &mut Child) -> Result<(), Failure> {
        if child
            .try_wait()
            .map_err(|_| Failure::Termination)?
            .is_some()
        {
            return Ok(());
        }
        if child.kill().is_err()
            && child
                .try_wait()
                .map_err(|_| Failure::Termination)?
                .is_none()
        {
            return Err(Failure::Termination);
        }
        let start = Instant::now();
        loop {
            if child
                .try_wait()
                .map_err(|_| Failure::Termination)?
                .is_some()
            {
                return Ok(());
            }
            if start.elapsed() >= Duration::from_secs(2) {
                return Err(Failure::Termination);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn collect(
        child: &mut Child,
        rx: &Receiver<Event>,
        budget: usize,
        timeout: Duration,
        cancel: &AtomicBool,
    ) -> Result<Output, Failure> {
        let start = Instant::now();
        let mut output = [Vec::new(), Vec::new()];
        let mut eof = [false, false];
        let mut total = 0usize;
        let mut exited = false;
        loop {
            if cancel.load(Ordering::Acquire) {
                return Err(Failure::Cancelled);
            }
            if start.elapsed() >= timeout {
                return Err(Failure::Timeout);
            }
            if !exited {
                if let Some(status) = child.try_wait().map_err(|_| Failure::Exit)? {
                    if !status.success() {
                        return Err(Failure::Exit);
                    }
                    exited = true;
                }
            }
            // One event per iteration: continuous output cannot starve deadline checks.
            match rx.try_recv() {
                Ok(Event::Data(stream, bytes)) => {
                    if eof[stream] {
                        return Err(Failure::Pipe);
                    }
                    if bytes.len() > budget - total {
                        return Err(Failure::OutputLimit);
                    }
                    total += bytes.len();
                    output[stream].extend_from_slice(&bytes);
                }
                Ok(Event::Eof(stream)) => {
                    if eof[stream] {
                        return Err(Failure::Pipe);
                    }
                    eof[stream] = true;
                }
                Ok(Event::Error) => return Err(Failure::Pipe),
                Err(TryRecvError::Disconnected) if !eof.iter().all(|v| *v) => {
                    return Err(Failure::Pipe)
                }
                Err(_) => std::thread::sleep(Duration::from_millis(2)),
            }
            if exited && eof.iter().all(|v| *v) {
                if cancel.load(Ordering::Acquire) {
                    return Err(Failure::Cancelled);
                }
                if start.elapsed() >= timeout {
                    return Err(Failure::Timeout);
                }
                let [stdout, stderr] = output;
                return Ok(Output { stdout, stderr });
            }
        }
    }

    fn run_fixture(
        mode: &str,
        budget: usize,
        timeout: Duration,
        cancel: &AtomicBool,
    ) -> Result<Output, Failure> {
        if !matches!(mode, "ok" | "mixed" | "overflow" | "fail" | "hang")
            || budget == 0
            || budget > MAX_BYTES
            || timeout.is_zero()
            || timeout > Duration::from_secs(10)
        {
            return Err(Failure::Invalid);
        }
        if cancel.load(Ordering::Acquire) {
            return Err(Failure::Cancelled);
        }
        let executable = std::env::current_exe().map_err(|_| Failure::Spawn)?;
        let mut child = Command::new(executable)
            .args([
                "--exact",
                "native_process::tests::fixture_child",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env_clear()
            .env("ATTOC_SYNTHETIC_FIXTURE", mode)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| Failure::Spawn)?;
        let (tx, rx) = mpsc::sync_channel(2);
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let a = tx.clone();
        let out_thread = std::thread::spawn(move || drain(stdout, 0, a));
        let err_thread = std::thread::spawn(move || drain(stderr, 1, tx));
        let result = collect(&mut child, &rx, budget, timeout, cancel);
        drop(rx); // release a reader blocked on bounded channel send
        let stopped = if result.is_err() {
            terminate(&mut child)
        } else {
            Ok(())
        };
        // The fixed child has no descendants. After successful termination,
        // readers see closed pipes or the dropped receiver; do not join on a
        // failed kill because a live process may hold the pipes.
        if stopped.is_ok() {
            out_thread.join().map_err(|_| Failure::Pipe)?;
            err_thread.join().map_err(|_| Failure::Pipe)?;
        }
        stopped?;
        result
    }

    #[test]
    #[ignore = "internal subprocess fixture; invoked explicitly by supervisor tests"]
    fn fixture_child() {
        let Ok(mode) = std::env::var("ATTOC_SYNTHETIC_FIXTURE") else {
            return;
        };
        match mode.as_str() {
            "ok" => {
                print!("artifact");
                eprint!("diagnostic");
            }
            "mixed" => {
                print!("{}", "x".repeat(512));
                eprint!("{}", "y".repeat(512));
            }
            "overflow" => {
                print!("{}", "x".repeat(8192));
            }
            "fail" => {
                print!("partial");
                let _ = io::stdout().flush();
                std::process::exit(7);
            }
            "hang" => loop {
                std::thread::sleep(Duration::from_secs(1));
            },
            _ => std::process::exit(8),
        }
        io::stdout().flush().unwrap();
        io::stderr().flush().unwrap();
        std::process::exit(0);
    }

    #[test]
    fn native_success_and_exit_failure() {
        let c = AtomicBool::new(false);
        let t = Duration::from_secs(5);
        let result = run_fixture("ok", 4096, t, &c).unwrap();
        assert!(result.stdout.ends_with(b"artifact"));
        assert!(result.stderr.ends_with(b"diagnostic"));
        assert_eq!(run_fixture("fail", 4096, t, &c), Err(Failure::Exit));
    }

    #[test]
    fn native_combined_budget_and_overflow() {
        let c = AtomicBool::new(false);
        let t = Duration::from_secs(5);
        assert_eq!(run_fixture("mixed", 900, t, &c), Err(Failure::OutputLimit));
        assert_eq!(
            run_fixture("overflow", 1024, t, &c),
            Err(Failure::OutputLimit)
        );
    }

    #[test]
    fn native_timeout_and_cancel() {
        let c = AtomicBool::new(false);
        assert_eq!(
            run_fixture("hang", 4096, Duration::from_millis(150), &c),
            Err(Failure::Timeout)
        );
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(100));
                c.store(true, Ordering::Release);
            });
            assert_eq!(
                run_fixture("hang", 4096, Duration::from_secs(5), &c),
                Err(Failure::Cancelled)
            );
        });
        assert_eq!(
            run_fixture("ok", 4096, Duration::from_secs(5), &c),
            Err(Failure::Cancelled)
        );
        assert_eq!(
            run_fixture("arbitrary", 4096, Duration::from_secs(5), &c),
            Err(Failure::Invalid)
        );
    }
}
