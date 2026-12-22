//! The running bridge process and its newline-delimited JSON connection.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::install::Launch;

/// The launcher loads every world before running a component, which takes
/// minutes on a small server with a slow disk.
const START_TIMEOUT: Duration = Duration::from_secs(300);

pub(crate) struct Bridge {
    child: Child,
    reader: BufReader<TcpStream>,
    writer: TcpStream,
    next_id: u64,
}

impl Bridge {
    /// Starts `Brigantine Bridge` through the install's launcher and waits
    /// for it to connect back; returns it with its hello message.
    pub(crate) fn start(launch: &Launch) -> Result<(Self, Value), String> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| format!("could not open a local port: {e}"))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let token = format!("{:032x}", rand_token());
        let mut cmd = Command::new(&launch.program);
        cmd.current_dir(&launch.dir)
            .args(&launch.args)
            .args(["Brigantine Bridge", "--", "--port", &port.to_string(), "--token", &token]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(|e| format!("could not start {}: {e}", launch.name()))?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let deadline = Instant::now() + START_TIMEOUT;
        let stream = loop {
            match listener.accept() {
                Ok((s, _)) => break s,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if let Ok(Some(status)) = child.try_wait() {
                        return Err(format!(
                            "the Archipelago launcher exited ({status}) without starting the bridge; see Archipelago's logs/BrigantineBridge*.txt and logs/Launcher*.txt"
                        ));
                    }
                    if Instant::now() > deadline {
                        let _ = child.kill();
                        return Err("the bridge did not start in time".into());
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => return Err(format!("bridge connection failed: {e}")),
            }
        };
        stream.set_nonblocking(false).map_err(|e| e.to_string())?;
        let writer = stream.try_clone().map_err(|e| e.to_string())?;
        let mut bridge = Bridge { child, reader: BufReader::new(stream), writer, next_id: 0 };
        let hello = bridge.read(Duration::from_secs(30))?;
        if hello["type"] != "hello" || hello["token"] != json!(token) {
            bridge.stop();
            return Err("an unexpected program answered on the bridge port".into());
        }
        if let Some(e) = hello["error"].as_str() {
            bridge.stop();
            return Err(e.to_owned());
        }
        Ok((bridge, hello))
    }

    fn read(&mut self, timeout: Duration) -> Result<Value, String> {
        self.reader.get_ref().set_read_timeout(Some(timeout)).map_err(|e| e.to_string())?;
        let mut line = String::new();
        match self.reader.read_line(&mut line) {
            Ok(0) => Err("the bridge closed the connection".into()),
            Ok(_) => serde_json::from_str(&line).map_err(|e| format!("bad reply from the bridge: {e}")),
            Err(e) => Err(format!("no reply from the bridge: {e}")),
        }
    }

    /// Sends one request and waits for its reply.
    pub(crate) fn request(&mut self, mut req: Value, timeout: Duration) -> Result<Value, String> {
        self.next_id += 1;
        req["id"] = json!(self.next_id);
        let mut line = serde_json::to_string(&req).map_err(|e| e.to_string())?;
        line.push('\n');
        self.writer.write_all(line.as_bytes()).map_err(|e| format!("bridge write failed: {e}"))?;
        loop {
            let reply = self.read(timeout)?;
            if reply["id"] == json!(self.next_id) {
                return Ok(reply);
            }
        }
    }

    pub(crate) fn stop(mut self) {
        let _ = self.writer.write_all(b"{\"cmd\":\"quit\"}\n");
        let _ = self.writer.shutdown(std::net::Shutdown::Both);
        std::thread::sleep(Duration::from_millis(200));
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

/// Unpredictable enough to stop another local program from posing as the
/// bridge: time, process id and a stack address, mixed.
fn rand_token() -> u128 {
    use std::hash::{BuildHasher, Hasher};
    let mut out = 0u128;
    for i in 0..2u64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos());
        h.write_u32(std::process::id());
        out = (out << 64) | u128::from(h.finish());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_differ() {
        assert_ne!(rand_token(), rand_token());
    }
}
