//! Classroom profiles and roster, using EasyTier for network membership.
use crate::{
    Snapshot,
    remote::{Targets, local_ip},
};
use serde::Deserialize;
use std::{
    io::{self, Write},
    net::{IpAddr, Ipv4Addr},
};
use tempfile::NamedTempFile;
use uuid::Uuid;

#[cfg(feature = "classroom-api")]
pub mod api;

const TEACHER: &str = "etui-class-teacher";
const STUDENT: &str = "etui-class-student:";
const NETWORK_PREFIXES: [&str; 2] = ["etui-class-", "etui-locked-class-"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Member<'a> {
    Teacher,
    Student(&'a str),
}

#[cfg(feature = "mobile")]
#[derive(Deserialize)]
struct Management {
    network: String,
    relay: String,
    cidr: String,
    key: String,
}

#[cfg(feature = "mobile")]
impl Management {
    fn config(&self) -> io::Result<String> {
        let subnet = self.cidr.strip_suffix("/24").and_then(|ip| ip.parse::<Ipv4Addr>().ok());
        if !subnet.is_some_and(|ip| ip.is_private() && ip.octets()[3] == 0)
            || !valid_relay(&self.relay)
            || self.network.trim().is_empty()
            || self.key.is_empty()
        {
            return Err(invalid("管理网络配置无效"));
        }
        // Only construct a client profile. Never import desktop IP, RPC or forwarding rules.
        let config = toml::toml! {
            hostname = (mobile_hostname())
            dhcp = (self.cidr.as_str())
            listeners = ["tcp://0.0.0.0:0", "udp://0.0.0.0:0"]
            [network_identity]
            network_name = (self.network.as_str())
            network_secret = (self.key.as_str())
            [[peer]]
            uri = (self.relay.as_str())
            [flags]
            bind_device = false
            disable_upnp = true
            relay_network_whitelist = ""
        };
        Ok(config.to_string())
    }
}

fn mobile_hostname() -> String {
    format!("mobile-{}", &Uuid::new_v4().simple().to_string()[..8])
}

#[derive(Deserialize)]
pub struct Access {
    pub code: String,
    network: String,
    relay: String,
    key: String,
    pub cidr: Option<String>,
    #[serde(default)]
    pub p2p: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Device {
    Teacher,
    Student,
    Mobile,
}

impl Access {
    pub fn profile(&self, teacher: bool) -> io::Result<NamedTempFile> {
        let device = if teacher { Device::Teacher } else { Device::Student };
        let mut file = NamedTempFile::new()?;
        file.write_all(self.config(device)?.as_bytes())?;
        Ok(file)
    }

    pub fn mobile_profile(&self) -> io::Result<String> {
        self.config(Device::Mobile)
    }

    fn config(&self, device: Device) -> io::Result<String> {
        let teacher = device == Device::Teacher;
        if !valid_code(&self.code)
            || !NETWORK_PREFIXES
                .iter()
                .any(|prefix| self.network.strip_prefix(prefix).is_some_and(valid_code))
            || !valid_relay(&self.relay)
            || self.key.len() != 44
            || !self.key.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
        {
            return Err(invalid("课堂服务返回了无效的入网配置"));
        }
        let hostname = match device {
            Device::Teacher => TEACHER.into(),
            Device::Student => format!("{STUDENT}{}", &Uuid::new_v4().simple().to_string()[..8]),
            Device::Mobile => mobile_hostname(),
        };
        let bind = device != Device::Mobile && !loopback_relay(&self.relay);
        let mut config = toml::toml! {
            hostname = (hostname)
            dhcp = true
            listeners = []
            [network_identity]
            network_name = (self.network.as_str())
            [[peer]]
            uri = (self.relay.as_str())
            [secure_mode]
            enabled = true
            [flags]
            // A local test gateway must be reached through loopback, not a physical NIC.
            bind_device = (bind)
            disable_upnp = true
            disable_p2p = (!self.p2p)
            disable_tcp_hole_punching = (!self.p2p)
            disable_udp_hole_punching = (!self.p2p)
            p2p_only = false
            need_p2p = (self.p2p && teacher)
            lazy_p2p = (self.p2p && !teacher)
            relay_network_whitelist = ""
        };
        if self.p2p {
            config.insert(
                "listeners".into(),
                toml::Value::Array(vec!["tcp://0.0.0.0:0".into(), "udp://0.0.0.0:0".into()]),
            );
        }
        if let Some(cidr) = &self.cidr {
            let teacher_ip = teacher_ipv4(cidr)?;
            if teacher {
                config.insert("dhcp".into(), false.into());
                config.insert("ipv4".into(), teacher_ip.into());
            } else {
                config.insert("dhcp".into(), cidr.clone().into());
            }
        }
        // Phones use the owner key but DHCP, leaving the teacher desktop at .1.
        let (table, key) = if device != Device::Student {
            ("network_identity", "network_secret")
        } else {
            ("secure_mode", "local_private_key")
        };
        config[table].as_table_mut().unwrap().insert(key.into(), self.key.clone().into());
        Ok(config.to_string())
    }
}

fn teacher_ipv4(cidr: &str) -> io::Result<String> {
    let address = cidr.strip_suffix("/24").and_then(|ip| ip.parse::<Ipv4Addr>().ok());
    match address.map(|ip| ip.octets()) {
        Some([10, 200, subnet, 0]) => Ok(format!("10.200.{subnet}.1/24")),
        _ => Err(invalid("课堂服务返回了无效的网段")),
    }
}

fn valid_code(code: &str) -> bool {
    code.len() == 32 && code.bytes().all(lower_hex)
}

fn lower_hex(b: u8) -> bool {
    b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalAddress {
    Unknown,
    Unassigned,
    Assigned(Ipv4Addr),
    Conflict(Ipv4Addr),
}

/// Use only a fresh snapshot; an address conflict is visible but not usable.
pub fn local_address(view: Option<&Snapshot>) -> LocalAddress {
    let Some(view) = view else { return LocalAddress::Unknown };
    if let Some(ip) = view.local_ipv4_conflict() {
        return LocalAddress::Conflict(ip);
    }
    local_ip(view).map_or(LocalAddress::Unassigned, LocalAddress::Assigned)
}

/// Students enter only when a classroom teacher is reachable. Never list the local device or relay.
pub fn roster(
    view: &Snapshot,
    is_teacher: bool,
) -> Option<Vec<(Member<'_>, Targets, &crate::Peer)>> {
    local_ip(view)?;
    let members: Vec<_> = view
        .visible_peers()
        .filter_map(|peer| {
            Some((parse_member(&peer.hostname)?, Targets::for_peer(view, peer)?, peer))
        })
        .collect();
    (is_teacher || members.iter().any(|(member, _, _)| *member == Member::Teacher))
        .then_some(members)
}

fn parse_member(hostname: &str) -> Option<Member<'_>> {
    if hostname == TEACHER {
        return Some(Member::Teacher);
    }
    let id = hostname.strip_prefix(STUDENT)?;
    (id.len() == 8 && id.bytes().all(lower_hex)).then_some(Member::Student(id))
}

fn valid_relay(relay: &str) -> bool {
    let Some((host, port)) = relay.strip_prefix("tcp://").and_then(|s| s.rsplit_once(':')) else {
        return false;
    };
    let valid_host = match host.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        Some(ip) => ip.parse::<std::net::Ipv6Addr>().is_ok(),
        None => {
            !host.is_empty()
                && host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        }
    };
    valid_host && port.parse::<u16>().is_ok_and(|port| port != 0)
}

fn loopback_relay(relay: &str) -> bool {
    let Some((host, _)) = relay.strip_prefix("tcp://").and_then(|s| s.rsplit_once(':')) else {
        return false;
    };
    let host = host.trim_matches(['[', ']']);
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

#[cfg(test)]
#[path = "../../tests/classroom.rs"]
mod tests;
