use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

pub fn probe_round(
    targets: &[&str],
    per_target_timeout: Duration,
    round_budget: Duration,
    max_addrs: usize,
) -> bool {
    let addrs = collect_v6(targets, max_addrs);
    if addrs.is_empty() {
        return false;
    }

    let (tx, rx) = mpsc::channel::<bool>();
    let mut pending = addrs.len();
    for addr in addrs {
        let tx = tx.clone();
        thread::spawn(move || {
            let ok = TcpStream::connect_timeout(&addr, per_target_timeout).is_ok();
            let _ = tx.send(ok);
        });
    }
    drop(tx);

    let deadline = Instant::now() + round_budget;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        match rx.recv_timeout(left) {
            Ok(true) => return true,
            Ok(false) => {
                pending -= 1;
                if pending == 0 {
                    return false;
                }
            }
            Err(_) => return false,
        }
    }
}

fn collect_v6(targets: &[&str], max_addrs: usize) -> Vec<SocketAddr> {
    let mut out = Vec::new();
    for t in targets {
        if let Ok(iter) = t.to_socket_addrs() {
            for a in iter {
                if a.is_ipv6() && !out.contains(&a) {
                    out.push(a);
                    if out.len() == max_addrs {
                        return out;
                    }
                }
            }
        }
    }
    out
}
