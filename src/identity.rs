//! Live installation identity checks, before any app profile mutation.
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Read, Write},
    mem,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{ffi::OsStrExt, net::UnixStream},
    },
    path::Path,
    time::{Duration, Instant},
};

pub const SOCKET_PATH: &str = "/data/adb/device_faker_ext/identity/service.sock";
const MAX_FRAME: usize = 16_384;
const DEADLINE: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub uid: u32,
    pub signers: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Observed {
    pub package: String,
    pub user: u32,
    pub uid: u32,
    pub signers: Vec<String>,
    pub history: Vec<String>,
}

pub fn valid_package(package: &str) -> bool {
    package.len() <= 255
        && package.contains('.')
        && package.split('.').all(|part| {
            let mut bytes = part.bytes();
            bytes
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
                && bytes.all(|c| c.is_ascii_alphanumeric() || c == b'_')
        })
}

fn digests(values: &[String], allow_empty: bool) -> bool {
    (allow_empty || !values.is_empty())
        && values.len() <= 32
        && values.iter().all(|value| {
            value.len() == 64
                && value
                    .bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        })
        && values.windows(2).all(|pair| pair[0] < pair[1])
}

pub fn target_key(key: &str) -> Result<(&str, u32)> {
    let (package, user) = key
        .rsplit_once('@')
        .ok_or_else(|| anyhow::anyhow!("identity requires an explicit Android user"))?;
    ensure!(valid_package(package), "invalid identity package");
    let parsed: u32 = user
        .parse()
        .map_err(|_| anyhow::anyhow!("invalid identity user"))?;
    ensure!(
        parsed <= 21473 && parsed.to_string() == user,
        "invalid identity user"
    );
    Ok((package, parsed))
}

/// Configuration accepts a legacy bare package as user 0. Installation bindings
/// still use `target_key` and must always identify the Android user explicitly.
#[allow(dead_code)] // Used by the guardian's editor and diagnostic entry points.
pub fn config_target_key(key: &str) -> Result<(&str, u32)> {
    if key.contains('@') {
        target_key(key)
    } else {
        ensure!(valid_package(key), "invalid configuration package");
        Ok((key, 0))
    }
}

pub fn valid_revision(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| {
            if [8, 13, 18, 23].contains(&index) {
                byte == b'-'
            } else {
                byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
            }
        })
}

impl Binding {
    pub fn validate(&self, user: u32) -> Result<()> {
        ensure!(
            self.uid <= i32::MAX as u32
                && self.uid / 100_000 == user
                && (10_000..99_000).contains(&(self.uid % 100_000)),
            "identity UID mismatch"
        );
        ensure!(digests(&self.signers, false), "invalid identity signer set");
        Ok(())
    }

    pub fn permits(&self, package: &str, user: u32, uid: u32, observed: &Observed) -> bool {
        if self.validate(user).is_err()
            || !valid_package(package)
            || observed.package != package
            || observed.user != user
            || observed.uid != uid
            || self.uid != uid
            || !digests(&observed.signers, false)
            || !digests(&observed.history, true)
        {
            return false;
        }
        if observed.signers.len() > 1 {
            // Multi-signer APKs have no rotation history. A subset is never sufficient.
            return observed.history.is_empty() && observed.signers == self.signers;
        }
        // The live system package manager supplies the verified lineage.
        self.signers.len() == 1
            && observed.history.contains(&observed.signers[0])
            && observed.history.contains(&self.signers[0])
    }
}

#[derive(Serialize)]
struct Request<'a> {
    version: u8,
    request_id: &'a str,
    package: &'a str,
    user: u32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Response {
    version: u8,
    request_id: String,
    record: Option<Observed>,
    error: Option<String>,
}

fn ready(stream: &UnixStream, events: libc::c_short, deadline: Instant) -> io::Result<()> {
    loop {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .ok_or(io::ErrorKind::TimedOut)?;
        let millis = remaining.as_millis().clamp(1, i32::MAX as u128) as i32;
        let mut item = libc::pollfd {
            fd: stream.as_raw_fd(),
            events,
            revents: 0,
        };
        let result = unsafe { libc::poll(&mut item, 1, millis) };
        if result > 0 {
            return Ok(());
        }
        if result == 0 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

fn connect(path: &Path, deadline: Instant) -> io::Result<UnixStream> {
    let bytes = path.as_os_str().as_bytes();
    let mut address: libc::sockaddr_un = unsafe { mem::zeroed() };
    if bytes.is_empty() || bytes.len() >= address.sun_path.len() || bytes.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    address.sun_family = libc::AF_UNIX as libc::sa_family_t;
    for (to, from) in address.sun_path.iter_mut().zip(bytes) {
        *to = *from as libc::c_char;
    }
    let raw = unsafe {
        libc::socket(
            libc::AF_UNIX,
            libc::SOCK_STREAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
            0,
        )
    };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    let fd = unsafe { OwnedFd::from_raw_fd(raw) };
    let stream = UnixStream::from(fd);
    let length =
        (mem::offset_of!(libc::sockaddr_un, sun_path) + bytes.len() + 1) as libc::socklen_t;
    if unsafe { libc::connect(raw, (&address as *const libc::sockaddr_un).cast(), length) } != 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(libc::EINPROGRESS) {
            return Err(error);
        }
        ready(&stream, libc::POLLOUT, deadline)?;
        if let Some(error) = stream.take_error()? {
            return Err(error);
        }
    }
    let mut peer: libc::ucred = unsafe { mem::zeroed() };
    let mut size = mem::size_of_val(&peer) as libc::socklen_t;
    if unsafe {
        libc::getsockopt(
            raw,
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut peer as *mut libc::ucred).cast(),
            &mut size,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    if size as usize != mem::size_of_val(&peer) || peer.uid != 0 || peer.pid <= 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(stream)
}

fn send(stream: &mut UnixStream, mut bytes: &[u8], deadline: Instant) -> io::Result<()> {
    while !bytes.is_empty() {
        ready(stream, libc::POLLOUT, deadline)?;
        match stream.write(bytes) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(count) => bytes = &bytes[count..],
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn receive(stream: &mut UnixStream, mut bytes: &mut [u8], deadline: Instant) -> io::Result<()> {
    while !bytes.is_empty() {
        ready(stream, libc::POLLIN, deadline)?;
        match stream.read(bytes) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(count) => bytes = &mut bytes[count..],
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

pub fn lookup(path: &Path, package: &str, user: u32) -> Result<Observed> {
    ensure!(
        valid_package(package) && user <= 21473,
        "invalid identity target"
    );
    let mut random = [0_u8; 16];
    ensure!(
        unsafe {
            libc::getrandom(
                random.as_mut_ptr().cast(),
                random.len(),
                libc::GRND_NONBLOCK,
            )
        } == random.len() as isize,
        "identity nonce unavailable"
    );
    let request_id: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let deadline = Instant::now() + DEADLINE;
    let mut stream = connect(path, deadline)?;
    let request = serde_json::to_vec(&Request {
        version: 1,
        request_id: &request_id,
        package,
        user,
    })?;
    send(&mut stream, &(request.len() as u32).to_be_bytes(), deadline)?;
    send(&mut stream, &request, deadline)?;
    let mut header = [0_u8; 4];
    receive(&mut stream, &mut header, deadline)?;
    let length = u32::from_be_bytes(header) as usize;
    ensure!((1..=MAX_FRAME).contains(&length), "invalid identity frame");
    let mut bytes = vec![0; length];
    receive(&mut stream, &mut bytes, deadline)?;
    let response: Response =
        serde_json::from_slice(&bytes).map_err(|_| anyhow::anyhow!("invalid identity response"))?;
    ensure!(
        response.version == 1 && response.request_id == request_id,
        "identity response mismatch"
    );
    if response.error.is_some() {
        bail!("installation identity unavailable");
    }
    let observed = response
        .record
        .ok_or_else(|| anyhow::anyhow!("missing installation identity"))?;
    ensure!(
        observed.package == package && observed.user == user,
        "identity target mismatch"
    );
    Ok(observed)
}

pub fn authorize_at(
    socket: &Path,
    binding: &Binding,
    package: &str,
    user: u32,
    uid: u32,
) -> Result<()> {
    binding.validate(user)?;
    let observed = lookup(socket, package, user)?;
    ensure!(
        binding.permits(package, user, uid, &observed),
        "application installation identity changed"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn digest(c: char) -> String {
        std::iter::repeat_n(c, 64).collect()
    }
    fn observed() -> Observed {
        Observed {
            package: "io.test.app".into(),
            user: 0,
            uid: 10042,
            signers: vec![digest('b')],
            history: vec![digest('a'), digest('b')],
        }
    }
    #[test]
    fn signer_identity_and_verified_rotation() {
        let binding = Binding {
            uid: 10042,
            signers: vec![digest('a')],
        };
        let current = observed();
        assert!(binding.permits("io.test.app", 0, 10042, &current));
        assert!(!binding.permits("io.other.app", 0, 10042, &current));
        assert!(!binding.permits("io.test.app", 1, 110042, &current));
        assert!(!binding.permits("io.test.app", 0, 10043, &current));
        let mut wrong = current.clone();
        wrong.history = vec![digest('b')];
        assert!(!binding.permits("io.test.app", 0, 10042, &wrong));
        wrong.history = vec![digest('a')];
        assert!(!binding.permits("io.test.app", 0, 10042, &wrong));
        wrong = current;
        wrong.uid = 10043;
        assert!(!binding.permits("io.test.app", 0, 10042, &wrong));
    }
    #[test]
    fn multi_signer_requires_entire_set_without_lineage() {
        let mut record = observed();
        record.signers = vec![digest('a'), digest('b')];
        record.history.clear();
        let binding = Binding {
            uid: 10042,
            signers: record.signers.clone(),
        };
        assert!(binding.permits("io.test.app", 0, 10042, &record));
        assert!(
            !Binding {
                uid: 10042,
                signers: vec![digest('a')]
            }
            .permits("io.test.app", 0, 10042, &record)
        );
        record.history.push(digest('a'));
        assert!(!binding.permits("io.test.app", 0, 10042, &record));
        record = observed();
        assert!(!binding.permits("io.test.app", 0, 10042, &record));
    }
    #[test]
    fn malformed_binding_is_not_a_wildcard() {
        for key in [
            "io.test.app",
            "io.test.app@01",
            "io.test.app@-1",
            "io.test.app@21474",
            "io..app@0",
            "io.test.app@0@0",
        ] {
            assert!(target_key(key).is_err());
        }
        assert_eq!(target_key("io.test.app@999").unwrap(), ("io.test.app", 999));
        for signers in [
            vec![],
            vec!["ABC".into()],
            vec![digest('a'), digest('a')],
            vec![digest('b'), digest('a')],
        ] {
            assert!(
                Binding {
                    uid: 10042,
                    signers
                }
                .validate(0)
                .is_err()
            );
        }
        for uid in [0, 1000, 99000, 110042, u32::MAX] {
            assert!(
                Binding {
                    uid,
                    signers: vec![digest('a')]
                }
                .validate(0)
                .is_err()
            );
        }
    }

    #[test]
    fn framed_live_lookup_rejects_bad_responses_and_bounds_silent_servers() {
        use std::{
            os::unix::net::UnixListener,
            sync::atomic::{AtomicUsize, Ordering},
            thread,
        };
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        // The production protocol deliberately refuses a non-root server.
        if unsafe { libc::geteuid() } != 0 {
            return;
        }
        for case in 0..10 {
            let path = std::env::temp_dir().join(format!(
                "df-identity-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let listener = UnixListener::bind(&path).unwrap();
            let server = thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut header = [0; 4];
                stream.read_exact(&mut header).unwrap();
                let mut request = vec![0; u32::from_be_bytes(header) as usize];
                stream.read_exact(&mut request).unwrap();
                let request: serde_json::Value = serde_json::from_slice(&request).unwrap();
                let mut reply = serde_json::json!({"version":1, "request_id":request["request_id"], "record":observed()});
                match case {
                    1 => reply["request_id"] = serde_json::json!("0".repeat(32)),
                    2 => reply["version"] = serde_json::json!(2),
                    3 => reply["record"]["package"] = serde_json::json!("io.other.app"),
                    4 => reply["error"] = serde_json::json!("unavailable"),
                    5 => {
                        stream.write_all(&16385_u32.to_be_bytes()).unwrap();
                        return;
                    }
                    6 => {
                        stream.write_all(&4_u32.to_be_bytes()).unwrap();
                        stream.write_all(b"{").unwrap();
                        return;
                    }
                    7 => {
                        thread::sleep(Duration::from_millis(750));
                        return;
                    }
                    8 => reply["extra"] = serde_json::json!(true),
                    9 => {
                        reply.as_object_mut().unwrap().remove("record");
                    }
                    _ => (),
                }
                let bytes = serde_json::to_vec(&reply).unwrap();
                stream
                    .write_all(&(bytes.len() as u32).to_be_bytes())
                    .unwrap();
                stream.write_all(&bytes).unwrap();
            });
            let start = Instant::now();
            let result = lookup(&path, "io.test.app", 0);
            assert_eq!(result.is_ok(), case == 0, "case {case}: {result:?}");
            assert!(start.elapsed() < Duration::from_secs(2));
            server.join().unwrap();
            std::fs::remove_file(path).unwrap();
        }
        assert!(
            lookup(
                Path::new("/not-existing-df-identity-socket"),
                "io.test.app",
                0
            )
            .is_err()
        );
    }
}
