//! OS glue for agent hosts: the process table, which process owns the
//! client end of a loopback connection, which processes are GUI apps, and
//! where an agent works. Another system answers the same five questions:
//! `processes`, `app`, `command_name`, `cwd` and `peer_pid`.

use super::{Pid, Procs};
use std::net::SocketAddr;
use std::path::PathBuf;

/// Every process say can see. Parent and name come from the short BSD
/// info, which needs no privileges, so root-owned links such as `login`
/// keep the chain from a shell up to its terminal intact.
pub fn processes() -> Procs {
    use libproc::processes::{ProcFilter, pids_by_type};
    let Ok(pids) = pids_by_type(ProcFilter::All) else {
        return Procs::new();
    };
    pids.into_iter()
        .filter_map(|pid| {
            let pid = Pid::try_from(pid).ok().filter(|&pid| pid > 0)?;
            let (ppid, name) = mac::short_info(pid)?;
            let proc = super::Proc {
                ppid,
                name,
                started: mac::started(pid),
            };
            Some((pid, proc))
        })
        .collect()
}

/// Bundle id of the regular (Dock) app running as `pid`. Helpers and
/// background agents do not count: key events never target them.
pub fn app(pid: Pid) -> Option<String> {
    use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication};
    objc2::rc::autoreleasepool(|_| {
        let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?;
        if app.activationPolicy() != NSApplicationActivationPolicy::Regular {
            return None;
        }
        app.bundleIdentifier().map(|id| id.to_string())
    })
}

/// The name a process was started as (the file name of its `argv[0]`),
/// which survives symlinks: Claude Code runs as `claude`, while its
/// executable file is named after its version. This user's processes only.
pub fn command_name(pid: Pid) -> Option<String> {
    let args = mac::procargs(pid)?;
    // argc, the executable path, NUL padding, then argv[0].
    let rest = args.get(size_of::<i32>()..)?;
    let rest = &rest[rest.iter().position(|&b| b == 0)?..];
    let rest = &rest[rest.iter().position(|&b| b != 0)?..];
    program(&rest[..rest.iter().position(|&b| b == 0)?])
}

/// The file name of `argv0`, less the `-` a login shell's starts with.
/// A bare version in a `versions` folder (Claude Code's executable) takes
/// the folder above it; a process title keeps its first word.
fn program(argv0: &[u8]) -> Option<String> {
    let argv0 = String::from_utf8_lossy(argv0);
    let mut parts = argv0.rsplit('/');
    let name = parts.next()?.trim_start_matches('-');
    let version = !name.is_empty() && name.chars().all(|c| c.is_ascii_digit() || c == '.');
    let name = match (version, parts.next(), parts.next()) {
        (true, Some("versions"), Some(app)) => app,
        _ => name,
    };
    let name = name.split(' ').next()?;
    (!name.is_empty()).then(|| name.to_string())
}

/// The current working directory of `pid`. This user's processes only.
pub fn cwd(pid: Pid) -> Option<PathBuf> {
    mac::cwd(pid)
}

/// The process holding the client end of a TCP connection from `peer` to
/// `server` on this machine. `likely` is checked first (known agents
/// reconnect far more often than new ones appear), then every process of
/// this user. Of several holding it, the first started: a child forked
/// while it was open holds it too, until it execs.
pub fn peer_pid(peer: SocketAddr, server: SocketAddr, likely: &[Pid]) -> Option<Pid> {
    use libproc::processes::{ProcFilter, pids_by_type};
    let owns = |pid: Pid| mac::has_tcp(pid, peer, server);
    if let Some(pid) = likely.iter().copied().find(|&pid| owns(pid)) {
        return Some(pid);
    }
    // SAFETY: getuid cannot fail.
    let uid = unsafe { libc::getuid() };
    pids_by_type(ProcFilter::ByUID { uid })
        .ok()?
        .into_iter()
        .filter_map(|pid| Pid::try_from(pid).ok())
        .filter(|&pid| pid > 0 && owns(pid))
        .min_by_key(|&pid| mac::started(pid).unwrap_or(u64::MAX))
}

mod mac {
    use super::{Pid, SocketAddr};
    use libproc::file_info::{ListFDs, ProcFDType, pidfdinfo};
    use libproc::net_info::{InSIAddr, SocketFDInfo, SocketInfoKind};
    use libproc::proc_pid::listpidinfo;
    use std::ffi::{CStr, c_int, c_void};
    use std::net::IpAddr;

    /// `insi_vflag`'s bits, from `sys/proc_info.h`.
    const INI_IPV4: u8 = 0x1;
    const INI_IPV6: u8 = 0x2;

    /// Fill a plain C struct from `proc_pidinfo`.
    fn pidinfo<T: Copy>(pid: Pid, flavor: c_int) -> Option<T> {
        let size = c_int::try_from(size_of::<T>()).ok()?;
        // SAFETY: `T` is a plain C struct from libc for which all-zero bytes
        // are valid, and the kernel writes at most `size` bytes into it.
        unsafe {
            let mut info: T = std::mem::zeroed();
            let written =
                libc::proc_pidinfo(pid, flavor, 0, (&raw mut info).cast::<c_void>(), size);
            (written == size).then_some(info)
        }
    }

    pub(super) fn short_info(pid: Pid) -> Option<(Pid, String)> {
        let info: libc::proc_bsdshortinfo = pidinfo(pid, libc::PROC_PIDT_SHORTBSDINFO)?;
        let comm = info.pbsi_comm.map(|c| c as u8);
        let name = CStr::from_bytes_until_nul(&comm)
            .map(|c| c.to_string_lossy().into_owned())
            .unwrap_or_else(|_| String::from_utf8_lossy(&comm).into_owned());
        Some((Pid::try_from(info.pbsi_ppid).ok()?, name))
    }

    /// Start time in microseconds since the epoch; this user's processes only.
    pub(super) fn started(pid: Pid) -> Option<u64> {
        let info: libc::proc_bsdinfo = pidinfo(pid, libc::PROC_PIDTBSDINFO)?;
        Some(info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec)
    }

    /// Whether `pid` has a TCP socket from `local` to `remote`, address and
    /// port both: another address can use a port that a local client holds.
    pub(super) fn has_tcp(pid: Pid, local: SocketAddr, remote: SocketAddr) -> bool {
        let Some(info) = pidinfo::<libc::proc_bsdinfo>(pid, libc::PROC_PIDTBSDINFO) else {
            return false;
        };
        let Ok(fds) = listpidinfo::<ListFDs>(pid, info.pbi_nfiles as usize) else {
            return false;
        };
        fds.iter()
            .filter(|fd| matches!(ProcFDType::from(fd.proc_fdtype), ProcFDType::Socket))
            .any(|fd| {
                let Ok(socket) = pidfdinfo::<SocketFDInfo>(pid, fd.proc_fd) else {
                    return false;
                };
                if !matches!(
                    SocketInfoKind::from(socket.psi.soi_kind),
                    SocketInfoKind::Tcp
                ) {
                    return false;
                }
                // SAFETY: `soi_kind` says the union holds TCP socket info.
                let tcp = unsafe { socket.psi.soi_proto.pri_tcp }.tcpsi_ini;
                let is = |raw: InSIAddr, at: c_int, want: SocketAddr| {
                    // SAFETY: the union is 16 plain bytes read either way.
                    let raw = unsafe { raw.ina_6 }.s6_addr;
                    ip(tcp.insi_vflag, raw) == Some(want.ip()) && port(at) == want.port()
                };
                is(tcp.insi_laddr, tcp.insi_lport, local)
                    && is(tcp.insi_faddr, tcp.insi_fport, remote)
            })
    }

    /// The current directory from `pid`'s vnode path info.
    pub(super) fn cwd(pid: Pid) -> Option<std::path::PathBuf> {
        use std::os::unix::ffi::OsStrExt;
        let info: libc::proc_vnodepathinfo = pidinfo(pid, libc::PROC_PIDVNODEPATHINFO)?;
        let path: Vec<u8> = info
            .pvi_cdir
            .vip_path
            .as_flattened()
            .iter()
            .map(|&c| c as u8)
            .collect();
        let path = CStr::from_bytes_until_nul(&path).ok()?.to_bytes();
        (!path.is_empty()).then(|| std::ffi::OsStr::from_bytes(path).into())
    }

    /// The raw `KERN_PROCARGS2` block of `pid`.
    pub(super) fn procargs(pid: Pid) -> Option<Vec<u8>> {
        let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
        let mut size = 0;
        // SAFETY: a null buffer only asks for the size.
        let sized = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                3,
                std::ptr::null_mut(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if sized != 0 || size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size];
        // SAFETY: the kernel writes at most `size` bytes, the buffer's length.
        let read = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                3,
                buf.as_mut_ptr().cast::<c_void>(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        (read == 0).then(|| {
            buf.truncate(size);
            buf
        })
    }

    /// Ports sit in the low 16 bits, in network byte order.
    fn port(raw: c_int) -> u16 {
        u16::from_be(raw as u16)
    }

    /// The address in `raw`, an `insi_laddr` or `insi_faddr`, of a socket
    /// whose `insi_vflag` is `vflag`. IPv4 is `in4in6_addr`, the last 4 of
    /// the 16 bytes, on an IPv6 socket talking to an IPv4 one too. A
    /// connected socket is flagged as one or the other, never both.
    fn ip(vflag: u8, raw: [u8; 16]) -> Option<IpAddr> {
        match vflag & (INI_IPV4 | INI_IPV6) {
            INI_IPV4 => Some(IpAddr::from([raw[12], raw[13], raw[14], raw[15]])),
            INI_IPV6 => Some(IpAddr::from(raw)),
            _ => None,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::net::{Ipv4Addr, Ipv6Addr};

        #[test]
        fn an_address_is_read_as_the_socket_flags_it() {
            // IPv4 is `in4in6_addr`: 12 bytes of padding, then the address.
            let mut v4 = [0xAA; 16];
            v4[12..].copy_from_slice(&[127, 0, 0, 2]);
            assert_eq!(ip(INI_IPV4, v4), Some(Ipv4Addr::new(127, 0, 0, 2).into()));
            let mut v6 = [0; 16];
            v6[15] = 1;
            assert_eq!(ip(INI_IPV6, v6), Some(Ipv6Addr::LOCALHOST.into()));
            // A connected socket is one or the other.
            assert_eq!(ip(0, v4), None);
            assert_eq!(ip(INI_IPV4 | INI_IPV6, v4), None);
        }

        #[test]
        fn a_port_is_read_from_network_byte_order() {
            assert_eq!(port(c_int::from(50_000u16.to_be())), 50_000);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};
    use std::path::Path;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    fn me() -> Pid {
        Pid::try_from(std::process::id()).unwrap()
    }

    fn canonical(path: impl AsRef<Path>) -> PathBuf {
        path.as_ref().canonicalize().unwrap()
    }

    /// What a `Nap` runs, and the name it runs as.
    const NAP: [&str; 2] = ["sleep", "30"];

    /// A `sleep` started in `dir`, killed when dropped.
    struct Nap(Child);

    impl Nap {
        fn start(dir: &Path) -> Self {
            let child = Command::new(NAP[0])
                .args(&NAP[1..])
                .current_dir(dir)
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            let nap = Self(child);
            // A spawn can return while the child still shows this
            // process's arguments; its name changes once exec is done.
            let deadline = Instant::now() + Duration::from_secs(5);
            while processes()
                .get(&nap.pid())
                .is_none_or(|proc| proc.name != NAP[0])
            {
                assert!(Instant::now() < deadline, "sleep never started");
                std::thread::sleep(Duration::from_millis(1));
            }
            nap
        }

        fn pid(&self) -> Pid {
            Pid::try_from(self.0.id()).unwrap()
        }
    }

    impl Drop for Nap {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// A connection from this process to itself on `address`: every end,
    /// which must outlive the lookup, then the client's address and the
    /// server's.
    fn connection(address: &str) -> ((TcpListener, TcpStream, TcpStream), SocketAddr, SocketAddr) {
        let server = TcpListener::bind(address).unwrap();
        let client = TcpStream::connect(server.local_addr().unwrap()).unwrap();
        let (accepted, _) = server.accept().unwrap();
        let from = client.local_addr().unwrap();
        let to = server.local_addr().unwrap();
        ((server, client, accepted), from, to)
    }

    #[test]
    fn cwd_is_where_the_process_works() {
        let here = canonical(std::env::current_dir().unwrap());
        assert_eq!(cwd(me()).map(canonical), Some(here));
        assert_eq!(cwd(-1), None);
    }

    #[test]
    fn the_client_end_of_a_loopback_connection_is_this_process() {
        let (_ends, from, to) = connection("127.0.0.1:0");
        assert_eq!(peer_pid(from, to, &[]), Some(me()));
    }

    #[test]
    fn the_client_end_of_an_ipv6_connection_is_this_process() {
        let (_ends, from, to) = connection("[::1]:0");
        assert_eq!(peer_pid(from, to, &[]), Some(me()));
    }

    /// An IPv6 socket connected to `to`, an IPv4 address of this machine,
    /// through the address that maps it into IPv6.
    fn dual_stack(to: SocketAddr) -> TcpStream {
        let mapped = std::net::Ipv4Addr::LOCALHOST.to_ipv6_mapped();
        TcpStream::connect((mapped, to.port())).unwrap()
    }

    /// A client on an IPv6 socket, as Java's are, reaches an IPv4 server
    /// through the mapped address; the server sees an IPv4 peer.
    #[test]
    fn the_client_end_on_a_dual_stack_socket_is_this_process() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let to = server.local_addr().unwrap();
        let client = dual_stack(to);
        let (_accepted, from) = server.accept().unwrap();
        assert!(client.local_addr().unwrap().is_ipv6() && from.is_ipv4());
        assert_eq!(peer_pid(from, to, &[]), Some(me()));
    }

    /// Another account can connect from another of this machine's
    /// addresses, on a port that a client of this user holds on
    /// 127.0.0.1: the ports are a client's, the connection is not.
    #[test]
    fn the_same_ports_between_other_addresses_are_no_process() {
        let (_ends, from, to) = connection("127.0.0.1:0");
        let elsewhere = |end: SocketAddr| SocketAddr::new([127, 0, 0, 2].into(), end.port());
        assert_eq!(peer_pid(from, to, &[]), Some(me()));
        assert_eq!(peer_pid(elsewhere(from), to, &[]), None, "the peer's");
        assert_eq!(peer_pid(from, elsewhere(to), &[]), None, "the server's");
        assert_eq!(peer_pid(elsewhere(from), to, &[me()]), None, "likely");
    }

    /// An address of this machine's that a socket can bind, other than
    /// 127.0.0.1, if it has one: the address this machine would reach
    /// another network from. Nothing is sent to find it.
    fn second_address() -> Option<std::net::IpAddr> {
        let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
        socket.connect("192.0.2.1:9").ok()?;
        let ip = socket.local_addr().ok()?.ip();
        (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
    }

    /// Each end is held to its own address: the same ports with the two
    /// addresses the other way round are another connection.
    #[tokio::test]
    async fn a_connection_between_two_addresses_is_found_by_each_in_its_place() {
        let Some(other) = second_address() else {
            return;
        };
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let to = server.local_addr().unwrap();
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket.bind(SocketAddr::new(other, 0)).unwrap();
        let _client = socket.connect(to).await.unwrap();
        let (_accepted, from) = server.accept().await.unwrap();
        assert_eq!((from.ip(), to.ip()), (other, [127, 0, 0, 1].into()));
        assert_eq!(peer_pid(from, to, &[]), Some(me()));
        let swapped = (
            SocketAddr::new(to.ip(), from.port()),
            SocketAddr::new(from.ip(), to.port()),
        );
        assert_eq!(peer_pid(swapped.0, swapped.1, &[]), None);
    }

    /// Lets a child started from now on keep `socket`.
    fn inherited(socket: &TcpStream) {
        use std::os::fd::AsRawFd;
        // SAFETY: clears close-on-exec on a socket this test owns, so the
        // child keeps it.
        unsafe { libc::fcntl(socket.as_raw_fd(), libc::F_SETFD, 0) };
    }

    /// A child forked while the connection is open holds it too, as one
    /// does between fork and exec. It is still this process's, which
    /// opened it first.
    #[test]
    fn a_child_that_inherited_the_connection_is_passed_over() {
        let (ends, from, to) = connection("127.0.0.1:0");
        inherited(&ends.1);
        let _child = Nap::start(&std::env::temp_dir());
        assert_eq!(peer_pid(from, to, &[]), Some(me()));
    }

    #[test]
    fn a_closed_connection_is_no_process() {
        let (ends, from, to) = connection("127.0.0.1:0");
        drop(ends);
        // A child a test beside this one is starting holds a copy of the
        // socket from its fork until its exec, so give that moment to pass.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while peer_pid(from, to, &[]).is_some() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(peer_pid(from, to, &[]), None);
    }

    #[test]
    fn a_likely_process_not_holding_the_connection_is_passed_over() {
        let other = Nap::start(&std::env::temp_dir());
        let (_ends, from, to) = connection("127.0.0.1:0");
        assert_eq!(peer_pid(from, to, &[other.pid(), me()]), Some(me()));
        assert_eq!(
            peer_pid(from, to, &[other.pid()]),
            Some(me()),
            "then every process of this user"
        );
    }

    fn parent_id() -> Pid {
        Pid::try_from(std::os::unix::process::parent_id()).unwrap()
    }

    #[test]
    fn processes_hold_this_one_with_its_parent_name_and_start() {
        let procs = processes();
        let this = &procs[&me()];
        assert_eq!(this.ppid, parent_id());
        let exe = std::env::current_exe().unwrap();
        let file = exe.file_name().unwrap().to_str().unwrap();
        assert!(
            !this.name.is_empty() && file.starts_with(&this.name),
            "{:?} for {file}",
            this.name
        );
        assert!(this.started.is_some());
    }

    #[test]
    fn a_process_is_named_by_its_argv0s_file_name() {
        let argv0 = std::env::args().next().unwrap();
        let file = Path::new(&argv0).file_name().unwrap().to_str().unwrap();
        assert_eq!(command_name(me()).as_deref(), Some(file));
        assert_eq!(program(b"/nowhere/-nap").as_deref(), Some("nap"));
        assert_eq!(program(b"-"), None);
    }

    #[test]
    fn a_versioned_executable_takes_its_folders_name() {
        let claude = b"/Users/me/.local/share/claude/versions/2.1.340";
        assert_eq!(program(claude).as_deref(), Some("claude"));
        assert_eq!(program(b"versions/2.1.340").as_deref(), Some("2.1.340"));
        assert_eq!(program(b"/x/bin/2.1.340").as_deref(), Some("2.1.340"));
        assert_eq!(program(b"/x/versions/beta").as_deref(), Some("beta"));
        assert_eq!(program(b"claude").as_deref(), Some("claude"));
        assert_eq!(program(b"/x/claude-code").as_deref(), Some("claude-code"));
    }

    #[test]
    fn a_process_title_keeps_its_first_word() {
        assert_eq!(program(b"claude bg-spare").as_deref(), Some("claude"));
        assert_eq!(program(b"/x/claude bg-spare").as_deref(), Some("claude"));
    }

    #[test]
    fn a_child_shows_its_name_where_it_works_and_that_it_started_later() {
        let dir = tempfile::tempdir().unwrap();
        let nap = Nap::start(dir.path());
        assert_eq!(command_name(nap.pid()).as_deref(), Some(NAP[0]));
        assert_eq!(cwd(nap.pid()).map(canonical), Some(canonical(dir.path())));

        let procs = processes();
        let (proc, this) = (&procs[&nap.pid()], &procs[&me()]);
        assert_eq!(proc.ppid, me());
        assert!(
            this.started.is_some() && proc.started >= this.started,
            "started after this process"
        );
    }

    /// pid 1, the init system, runs as root: another user, unless the
    /// tests do too.
    #[test]
    fn another_users_process_shows_no_start_name_or_directory() {
        // SAFETY: getuid cannot fail.
        if unsafe { libc::getuid() } == 0 {
            return;
        }
        let procs = processes();
        assert!(
            procs.contains_key(&1),
            "its parent and name are still known"
        );
        assert_eq!(procs[&1].started, None);
        assert_eq!(command_name(1), None);
        assert_eq!(cwd(1), None);
    }
}
