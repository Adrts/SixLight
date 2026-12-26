use std::net::{SocketAddr, SocketAddrV6};
use std::os::windows::io::{AsRawSocket, FromRawSocket, OwnedSocket, RawSocket};
use std::ptr;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows_sys::Win32::Networking::WinSock::{
    AF_INET6, FD_SET, FD_SETSIZE, FIONBIO, IN6_ADDR, IN6_ADDR_0, INVALID_SOCKET, IPPROTO_TCP,
    SO_ERROR, SOCK_STREAM, SOCKADDR, SOCKADDR_IN6, SOCKADDR_IN6_0, SOCKET, SOCKET_ERROR,
    SOL_SOCKET, TIMEVAL, WSADATA, WSAEINPROGRESS, WSAEINTR, WSAEWOULDBLOCK, WSAGetLastError,
    WSAStartup, connect, getsockopt, ioctlsocket, select, socket,
};

const WINSOCK_VERSION: u16 = 0x0202;

enum ConnectAttempt {
    Connected,
    InProgress(OwnedSocket, Instant),
    Failed,
}

pub fn probe_round(
    targets: &[&str],
    per_target_timeout: Duration,
    round_budget: Duration,
    max_addrs: usize,
) -> bool {
    let round_started = Instant::now();
    if per_target_timeout.is_zero() || round_budget.is_zero() || !ensure_winsock() {
        return false;
    }

    let addrs = collect_v6(targets, max_addrs);
    if addrs.is_empty() {
        return false;
    }

    let mut pending: Vec<(OwnedSocket, Instant)> = Vec::with_capacity(addrs.len());
    for addr in addrs {
        if round_budget
            .saturating_sub(round_started.elapsed())
            .is_zero()
        {
            return false;
        }
        match start_connect(addr) {
            ConnectAttempt::Connected => return true,
            ConnectAttempt::InProgress(sock, started) => pending.push((sock, started)),
            ConnectAttempt::Failed => {}
        }
    }

    while !pending.is_empty() {
        let now = Instant::now();
        let round_left = round_budget.saturating_sub(now.saturating_duration_since(round_started));
        if round_left.is_zero() {
            return false;
        }

        pending.retain(|(_, started)| {
            per_target_timeout.saturating_sub(now.saturating_duration_since(*started))
                > Duration::ZERO
        });
        if pending.is_empty() {
            return false;
        }

        let target_left = pending
            .iter()
            .map(|(_, started)| {
                per_target_timeout.saturating_sub(now.saturating_duration_since(*started))
            })
            .min()
            .unwrap_or(round_left);
        let wait = round_left.min(target_left);
        if wait.is_zero() {
            continue;
        }

        // 与标准库 connect_timeout 一致：writefds 表示可写完成，exceptfds 表示连接失败。
        let mut writefds = build_fd_set(&pending);
        let mut errorfds = writefds;
        let tv = timeval(wait);
        let ret = unsafe { select(0, ptr::null_mut(), &mut writefds, &mut errorfds, &tv) };
        if ret == SOCKET_ERROR {
            if unsafe { WSAGetLastError() } == WSAEINTR {
                continue;
            }
            return false;
        }
        if ret == 0 {
            continue;
        }

        let writable = fd_slice(&writefds);
        let errored = fd_slice(&errorfds);
        let mut failed = Vec::new();
        for (index, (sock, _)) in pending.iter().enumerate() {
            let raw = raw_socket(sock);
            if !writable.contains(&raw) && !errored.contains(&raw) {
                continue;
            }
            if socket_error(raw) == Some(0) {
                return true;
            }
            failed.push(index);
        }
        for index in failed.into_iter().rev() {
            pending.remove(index);
        }
    }

    false
}

fn ensure_winsock() -> bool {
    static READY: OnceLock<bool> = OnceLock::new();
    *READY.get_or_init(|| {
        let mut data = WSADATA::default();
        // 进程退出时由系统统一回收 Winsock；避免与仍在执行的探测线程争用清理。
        unsafe { WSAStartup(WINSOCK_VERSION, &mut data) == 0 }
    })
}

fn collect_v6(targets: &[&str], max_addrs: usize) -> Vec<SocketAddrV6> {
    // select 的 FD_SET 上限为 FD_SETSIZE；同时保证 max_addrs == 0 时不返回任何地址。
    let limit = max_addrs.min(FD_SETSIZE as usize);
    if limit == 0 {
        return Vec::new();
    }

    let mut out = Vec::new();
    for target in targets {
        // 只接受字面 SocketAddr，不经 ToSocketAddrs/getaddrinfo，域名或主机名不会触发 DNS。
        let Ok(SocketAddr::V6(addr)) = target.parse::<SocketAddr>() else {
            continue;
        };
        if !out.contains(&addr) {
            out.push(addr);
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

fn start_connect(addr: SocketAddrV6) -> ConnectAttempt {
    let raw = unsafe { socket(i32::from(AF_INET6), SOCK_STREAM, IPPROTO_TCP) };
    if raw == INVALID_SOCKET {
        return ConnectAttempt::Failed;
    }
    let sock = unsafe { OwnedSocket::from_raw_socket(raw as RawSocket) };

    let mut nonblocking = 1u32;
    if unsafe { ioctlsocket(raw_socket(&sock), FIONBIO, &mut nonblocking) } == SOCKET_ERROR {
        return ConnectAttempt::Failed;
    }

    let sa = SOCKADDR_IN6 {
        sin6_family: AF_INET6,
        sin6_port: addr.port().to_be(),
        sin6_flowinfo: addr.flowinfo(),
        sin6_addr: IN6_ADDR {
            u: IN6_ADDR_0 {
                Byte: addr.ip().octets(),
            },
        },
        Anonymous: SOCKADDR_IN6_0 {
            sin6_scope_id: addr.scope_id(),
        },
    };

    let started = Instant::now();
    let rc = unsafe {
        connect(
            raw_socket(&sock),
            (&sa as *const SOCKADDR_IN6).cast::<SOCKADDR>(),
            size_of::<SOCKADDR_IN6>() as i32,
        )
    };
    if rc == 0 {
        return ConnectAttempt::Connected;
    }

    let code = unsafe { WSAGetLastError() };
    if code == WSAEWOULDBLOCK || code == WSAEINPROGRESS {
        ConnectAttempt::InProgress(sock, started)
    } else {
        ConnectAttempt::Failed
    }
}

fn raw_socket(sock: &OwnedSocket) -> SOCKET {
    sock.as_raw_socket() as SOCKET
}

fn socket_error(raw: SOCKET) -> Option<i32> {
    let mut value: i32 = 0;
    let mut len = size_of::<i32>() as i32;
    let rc = unsafe {
        getsockopt(
            raw,
            SOL_SOCKET,
            SO_ERROR,
            (&mut value as *mut i32).cast(),
            &mut len,
        )
    };
    if rc == SOCKET_ERROR {
        None
    } else {
        Some(value)
    }
}

fn build_fd_set(pending: &[(OwnedSocket, Instant)]) -> FD_SET {
    let mut set = FD_SET::default();
    for (slot, (sock, _)) in set.fd_array.iter_mut().zip(pending) {
        *slot = raw_socket(sock);
        set.fd_count += 1;
    }
    set
}

fn fd_slice(set: &FD_SET) -> &[SOCKET] {
    let count = (set.fd_count as usize).min(set.fd_array.len());
    &set.fd_array[..count]
}

fn timeval(timeout: Duration) -> TIMEVAL {
    let mut tv = TIMEVAL {
        tv_sec: timeout.as_secs().min(i32::MAX as u64) as i32,
        tv_usec: timeout.subsec_micros() as i32,
    };
    if tv.tv_sec == 0 && tv.tv_usec == 0 && !timeout.is_zero() {
        tv.tv_usec = 1;
    }
    tv
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn collect_v6_only_accepts_literals_and_deduplicates() {
        let targets = [
            "[::1]:443",
            "[::1]:443",
            "[2001:db8::1]:53",
            "127.0.0.1:80",
            "localhost:80",
            "invalid",
        ];
        let out = collect_v6(&targets, 10);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].ip().to_string(), "::1");
        assert_eq!(out[0].port(), 443);
        assert_eq!(out[1].port(), 53);
    }

    #[test]
    fn collect_v6_handles_zero_and_extreme_limits() {
        assert!(collect_v6(&["[::1]:80"], 0).is_empty());
        assert_eq!(collect_v6(&["[::1]:80", "[::1]:81"], 1).len(), 1);

        let owned: Vec<String> = (0..200).map(|i| format!("[2001:db8::{i}]:80")).collect();
        let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
        assert_eq!(collect_v6(&refs, usize::MAX).len(), FD_SETSIZE as usize);
    }

    #[test]
    fn timeval_handles_submicrosecond_and_max_duration() {
        assert_eq!(timeval(Duration::ZERO).tv_sec, 0);
        assert_eq!(timeval(Duration::ZERO).tv_usec, 0);
        assert_eq!(timeval(Duration::from_nanos(1)).tv_usec, 1);
        let max_tv = timeval(Duration::MAX);
        assert_eq!(max_tv.tv_sec, i32::MAX);
        assert!((0..1_000_000).contains(&max_tv.tv_usec));
    }

    #[test]
    fn probe_round_zero_or_empty_inputs_fail_immediately() {
        assert!(!probe_round(
            &[],
            Duration::from_secs(1),
            Duration::from_secs(1),
            4
        ));
        assert!(!probe_round(
            &["[::1]:80"],
            Duration::ZERO,
            Duration::from_secs(1),
            4
        ));
        assert!(!probe_round(
            &["[::1]:80"],
            Duration::from_secs(1),
            Duration::ZERO,
            4
        ));
        assert!(!probe_round(
            &["[::1]:80"],
            Duration::from_secs(1),
            Duration::from_secs(1),
            0
        ));
    }

    #[test]
    fn probe_round_connects_to_local_ipv6_listener() {
        let listener = TcpListener::bind("[::1]:0").expect("bind IPv6 loopback");
        let target = format!("[::1]:{}", listener.local_addr().unwrap().port());
        for _ in 0..4 {
            assert!(probe_round(
                &[target.as_str()],
                Duration::from_secs(2),
                Duration::from_secs(3),
                4
            ));
        }
    }

    #[test]
    fn probe_round_detects_refused_connection_without_waiting_full_budget() {
        let listener = TcpListener::bind("[::1]:0").expect("bind IPv6 loopback");
        let target = format!("[::1]:{}", listener.local_addr().unwrap().port());
        drop(listener);

        let started = Instant::now();
        assert!(!probe_round(
            &[target.as_str()],
            Duration::from_secs(5),
            Duration::from_secs(5),
            4
        ));
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "失败连接应在 5 秒预算耗尽前返回，实际耗时 {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn probe_round_handles_max_duration_budget_without_overflow() {
        let listener = TcpListener::bind("[::1]:0").expect("bind IPv6 loopback");
        let target = format!("[::1]:{}", listener.local_addr().unwrap().port());
        drop(listener);

        assert!(!probe_round(
            &[target.as_str()],
            Duration::MAX,
            Duration::MAX,
            4
        ));
    }
}
