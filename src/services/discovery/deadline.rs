//! Socket deadlines apply to each rustls handshake/read/write, not just HTTP chunks.
use std::{
    io::{self, Read, Write},
    net::TcpStream,
    time::{Duration, Instant},
};

pub(crate) struct DeadlineSocket {
    stream: TcpStream,
    deadline: Instant,
    idle_timeout: Option<Duration>,
}
impl DeadlineSocket {
    pub fn new(stream: TcpStream, deadline: Instant) -> Self {
        Self {
            stream,
            deadline,
            idle_timeout: None,
        }
    }
    pub fn set_idle_timeout(&mut self, timeout: Duration) {
        self.idle_timeout = Some(timeout);
    }
    fn remaining(&self) -> io::Result<Duration> {
        if let Some(timeout) = self.idle_timeout {
            return Ok(timeout);
        }
        self.deadline
            .checked_duration_since(Instant::now())
            .filter(|duration| !duration.is_zero())
            .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "control request deadline"))
    }
}
impl Read for DeadlineSocket {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.stream.set_read_timeout(Some(self.remaining()?))?;
        let read = self.stream.read(buf)?;
        if read > 0
            && let Some(timeout) = self.idle_timeout
        {
            self.deadline = Instant::now() + timeout;
        }
        Ok(read)
    }
}
impl Write for DeadlineSocket {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.stream.set_write_timeout(Some(self.remaining()?))?;
        let written = self.stream.write(buf)?;
        if written > 0
            && let Some(timeout) = self.idle_timeout
        {
            self.deadline = Instant::now() + timeout;
        }
        Ok(written)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}
