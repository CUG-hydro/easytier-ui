//! Convert EasyTier's live route/connection pairs to the same measurements as the desktop.
use crate::inspect::{link_rates, speed, total_rates};
use crate::{Peer, Snapshot};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};
use std::{io, iter};

fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

fn ipv4(value: &Value) -> Option<Ipv4Addr> {
    Some(Ipv4Addr::from(u32::try_from(number(&value["address"]["addr"])?).ok()?))
}

// An address outside the VPN route could reach a different computer on local Wi-Fi.
fn remote_targets(local: &Value, peers: &[Peer]) -> HashMap<Ipv4Addr, usize> {
    let mut claims = HashMap::new();
    let (Some(ip), Some(bits @ 1..=30)) = (ipv4(local), number(&local["network_length"])) else {
        return claims;
    };
    let mask = u32::MAX << (32 - bits);
    let network = u32::from(ip) & mask;
    let broadcast = network | !mask;
    for peer in peers.iter().filter_map(Peer::ipv4) {
        if peer == ip {
            return HashMap::new();
        }
        let addr = u32::from(peer);
        if peer.is_private() && network < addr && addr < broadcast {
            *claims.entry(peer).or_default() += 1;
        }
    }
    claims
}

fn remote(pair: &Value) -> Option<Peer> {
    let route = &pair["route"];
    let id = u32::try_from(number(&route["peer_id"])?).ok()?;
    let ip = ipv4(&route["ipv4_addr"]).map(|ip| ip.to_string()).unwrap_or_default();
    let mut peer = Peer {
        id: Some(id),
        ip,
        hostname: route["hostname"].as_str().unwrap_or_default().trim().to_string(),
        ..Peer::default()
    };
    let cost = number(&route["cost"])?;
    if cost > 1 {
        peer.cost = format!("relay({cost})");
        if let Some(ms) = number(&route["path_latency_latency_first"]).filter(|ms| *ms > 0) {
            peer.latency = format!("{ms} ms");
        }
        return Some(peer);
    }
    if cost != 1 || number(&pair["peer"]["peer_id"]) != Some(id.into()) {
        return None;
    }
    let connections = pair["peer"]["conns"].as_array()?;
    let mut open = connections.iter().filter(|c| c["is_closed"] != true);
    let first = open.next()?;
    peer.cost = "p2p".into();
    let stats = iter::once(first).chain(open).filter_map(|c| c.get("stats"));
    let counter = |key: &str| {
        stats
            .clone()
            .filter_map(|s| number(&s[key]))
            .reduce(u64::saturating_add)
            .map(|n| n.to_string())
            .unwrap_or_default()
    };
    peer.upload = counter("tx_bytes");
    peer.download = counter("rx_bytes");
    if let Some(us) = stats.filter_map(|s| number(&s["latency_us"])).filter(|n| *n > 0).min() {
        peer.latency = format!("{:.1} ms", us as f64 / 1000.0);
    }
    Some(peer)
}

#[derive(Default)]
struct Monitor {
    last: Option<(Instant, Snapshot)>,
}

impl Monitor {
    fn sample(&mut self, info: &Value, now: Instant) -> Value {
        let mut peers: Vec<_> =
            info["peer_route_pairs"].as_array().into_iter().flatten().filter_map(remote).collect();
        peers.sort_by_key(|p| p.ipv4().unwrap_or(Ipv4Addr::BROADCAST));
        let view = Snapshot { peers };
        let rates = self
            .last
            .as_ref()
            .filter(|(then, _)| now.duration_since(*then) < Duration::from_secs(6))
            .map(|(then, old)| link_rates(old, &view, now.duration_since(*then)))
            .unwrap_or_default();
        let (up, down) = total_rates(&rates);
        let (_, direct, relay) = view.route_counts();
        let targets = remote_targets(&info["my_node_info"]["virtual_ipv4"], &view.peers);
        let rows: Vec<_> = view.peers.iter().map(|p| {
            let (tx, rx) = p.id.and_then(|id| rates.get(&id).copied()).unwrap_or_default();
            json!({"name": p.hostname, "ip": p.ip, "direct": p.is_direct(), "latency": p.latency,
                   "up": speed(tx), "down": speed(rx),
                   "remote": p.ipv4().is_some_and(|ip| targets.get(&ip) == Some(&1))})
        }).collect();
        self.last = Some((now, view));
        json!({"peers": rows, "direct": direct, "relay": relay, "up": speed(up), "down": speed(down)})
    }
}

pub(super) fn sample(raw: &str, reset: bool) -> io::Result<String> {
    // Android serializes core calls on one worker. Never compare across VPN sessions.
    thread_local! { static MONITOR: RefCell<Monitor> = RefCell::default(); }
    let data: Value = serde_json::from_str(raw)?;
    let info = data["map"]
        .as_object()
        .and_then(|m| m.values().next())
        .filter(|i| i["running"] == true)
        .ok_or_else(|| io::Error::other("组网状态暂不可用"))?;
    MONITOR.with_borrow_mut(|monitor| {
        if reset {
            monitor.last = None;
        }
        Ok(monitor.sample(info, Instant::now()).to_string())
    })
}

#[cfg(test)]
#[path = "../../../tests/mobile_peers.rs"]
mod tests;
