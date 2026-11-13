use device_faker_host_tests::authenticated_frame;
use std::{
    io::{Read, Write},
    os::{fd::FromRawFd, unix::net::UnixStream},
};
fn drop_privileges() {
    unsafe {
        assert_eq!(libc::setgroups(0, std::ptr::null()), 0);
        assert_eq!(libc::setgid(65534), 0);
        assert_eq!(libc::setuid(65534), 0);
    }
}
fn main() {
    let mode = std::env::args().nth(1).unwrap();
    let mut stream = unsafe { UnixStream::from_raw_fd(0) };
    if mode == "drop" {
        drop_privileges();
    }
    if mode == "midframe" {
        let mut ready = [0];
        stream.read_exact(&mut ready).unwrap();
        assert_eq!(ready, [0xd1]);
        stream.write_all(&16u32.to_le_bytes()).unwrap();
        drop_privileges();
        let _ = stream.write_all(&[7; 16]);
    } else {
        let _ = authenticated_frame::send(&mut stream, &vec![7; 256 * 1024]);
    }
}
