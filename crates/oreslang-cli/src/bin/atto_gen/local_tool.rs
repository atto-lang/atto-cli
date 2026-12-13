use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub fn read_limited(reader: impl Read, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "output exceeds byte limit",
        ));
    }
    Ok(bytes)
}

pub fn read_file(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular file",
        ));
    }
    read_limited(fs::File::open(path)?, limit)
}

pub fn run(command: &mut Command, limit: usize, timeout: Duration) -> io::Result<Output> {
    // Temporary files keep child output out of memory and let the timeout
    // supervise the child independently of when its output handles close.
    let mut stdout = tempfile::tempfile()?;
    let mut stderr = tempfile::tempfile()?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(stdout.try_clone()?)
        .stderr(stderr.try_clone()?)
        .spawn()?;
    let start = Instant::now();
    let result = (|| loop {
        if let Some(status) = child.try_wait()? {
            break Ok(status);
        }
        if start.elapsed() >= timeout {
            break Err(io::Error::new(io::ErrorKind::TimedOut, "tool timed out"));
        }
        if stdout.metadata()?.len() > limit as u64 || stderr.metadata()?.len() > limit as u64 {
            break Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "tool output exceeds byte limit",
            ));
        }
        thread::sleep(Duration::from_millis(20));
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let status = result?;
    stdout.seek(SeekFrom::Start(0))?;
    stderr.seek(SeekFrom::Start(0))?;
    Ok(Output {
        status,
        stdout: read_limited(stdout, limit)?,
        stderr: read_limited(stderr, limit)?,
    })
}
