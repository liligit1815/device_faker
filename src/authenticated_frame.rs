//! Authenticate the current sender, not the process that created the socket.
use crate::framing::{MAX_FRAME_BYTES, write_frame};
use std::{
    io::{self, Read, Write},
    mem,
    os::{fd::AsRawFd, unix::net::UnixStream},
};
const READY: u8 = 0xd1;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Peer {
    pub pid: u32,
    pub uid: u32,
    pub gid: u32,
}

pub fn send(stream: &mut UnixStream, payload: &[u8]) -> io::Result<()> {
    let mut ready = [0];
    stream.read_exact(&mut ready)?;
    if ready != [READY] {
        return Err(io::Error::other(
            "companion authentication handshake mismatch",
        ));
    }
    write_frame(stream, payload)
}
fn exact(stream: &UnixStream, mut bytes: &mut [u8], peer: &mut Option<Peer>) -> io::Result<()> {
    while !bytes.is_empty() {
        let mut control = [0usize; 32];
        let mut iov = libc::iovec {
            iov_base: bytes.as_mut_ptr().cast(),
            iov_len: bytes.len(),
        };
        let mut message: libc::msghdr = unsafe { mem::zeroed() };
        message.msg_iov = &mut iov;
        message.msg_iovlen = 1;
        message.msg_control = control.as_mut_ptr().cast();
        message.msg_controllen = mem::size_of_val(&control);
        let received =
            unsafe { libc::recvmsg(stream.as_raw_fd(), &mut message, libc::MSG_CMSG_CLOEXEC) };
        if received < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        }
        if received == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let mut credentials = None;
        let mut invalid = message.msg_flags & libc::MSG_CTRUNC != 0;
        unsafe {
            let mut item = libc::CMSG_FIRSTHDR(&message);
            while !item.is_null() {
                if (*item).cmsg_level == libc::SOL_SOCKET
                    && (*item).cmsg_type == libc::SCM_CREDENTIALS
                    && (*item).cmsg_len
                        == libc::CMSG_LEN(mem::size_of::<libc::ucred>() as u32) as usize
                {
                    let value = libc::CMSG_DATA(item).cast::<libc::ucred>().read_unaligned();
                    if credentials.is_some() || value.pid <= 0 {
                        invalid = true;
                    }
                    credentials = Some(Peer {
                        pid: value.pid as u32,
                        uid: value.uid,
                        gid: value.gid,
                    });
                } else {
                    invalid = true;
                    // Close all received descriptors even when ancillary data
                    // was truncated; the kernel closes descriptors not delivered.
                    if (*item).cmsg_level == libc::SOL_SOCKET
                        && (*item).cmsg_type == libc::SCM_RIGHTS
                    {
                        let length = (*item).cmsg_len.saturating_sub(libc::CMSG_LEN(0) as usize);
                        for index in 0..length / mem::size_of::<libc::c_int>() {
                            libc::close(
                                libc::CMSG_DATA(item)
                                    .cast::<libc::c_int>()
                                    .add(index)
                                    .read_unaligned(),
                            );
                        }
                    }
                }
                item = libc::CMSG_NXTHDR(&message, item);
            }
        }
        let current = credentials.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                "missing sender credentials",
            )
        })?;
        if invalid || current.uid != 0 || peer.is_some_and(|expected| expected != current) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "untrusted companion sender",
            ));
        }
        *peer = Some(current);
        bytes = &mut bytes[received as usize..];
    }
    Ok(())
}
pub fn receive(stream: &mut UnixStream) -> io::Result<(Peer, Vec<u8>)> {
    let enabled: libc::c_int = 1;
    if unsafe {
        libc::setsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PASSCRED,
            (&enabled as *const libc::c_int).cast(),
            mem::size_of_val(&enabled) as libc::socklen_t,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    // Zygisk passes existing sockets. Enable credentials before accepting bytes
    // so queued requests cannot inherit the socket creator's stale credentials.
    stream.write_all(&[READY])?;
    let mut peer = None;
    let mut header = [0; 4];
    exact(stream, &mut header, &mut peer)?;
    let length = u32::from_le_bytes(header) as usize;
    if length == 0 || length > MAX_FRAME_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut payload = vec![0; length];
    exact(stream, &mut payload, &mut peer)?;
    Ok((peer.expect("nonempty header authenticated"), payload))
}
