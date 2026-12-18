use super::*;

fn direct(tx: u64, rx: u64) -> Value {
    json!({
        "route": {"hostname":"workstation", "peer_id":7, "cost":1,
                  "ipv4_addr":{"address":{"addr":167772162}}},
        "peer": {"peer_id":7, "conns":[
            {"stats":{"tx_bytes":tx,"rx_bytes":rx,"latency_us":12500}},
            {"is_closed":true,"stats":{"tx_bytes":99999,"rx_bytes":99999,"latency_us":1}}
        ]}
    })
}

#[test]
fn only_live_direct_tunnels_contribute_to_rates() {
    let mut monitor = Monitor::default();
    let now = Instant::now();
    let mut relay = direct(0, 0);
    relay["route"] =
        json!({"peer_id":9,"cost":2,"path_latency_latency_first":59,"hostname":"relay"});
    let mut info = json!({"peer_route_pairs":[relay,direct(100,200)]});
    let first = monitor.sample(&info, now);
    assert_eq!(first["direct"], 1);
    assert_eq!(first["relay"], 1);
    assert_eq!(first["up"], "—");
    info["peer_route_pairs"][1] = direct(2500, 800);
    let next = monitor.sample(&info, now + Duration::from_secs(2));
    assert_eq!(next["up"], "1.2 kB/s");
    assert_eq!(next["down"], "300 B/s");
    let rows = &next["peers"];
    assert_eq!(rows[0]["ip"], "10.0.0.2");
    assert_eq!(rows[0]["latency"], "12.5 ms");
    assert_eq!(rows[0]["up"], next["up"]);
    assert_eq!(rows[1]["up"], "—");
    assert_eq!(rows[1]["latency"], "59 ms");
    assert_eq!(monitor.sample(&info, now + Duration::from_secs(12))["down"], "—");
}

#[test]
fn rustdesk_only_targets_unique_hosts_on_the_vpn_subnet() {
    let mut info = json!({
        "my_node_info":{"virtual_ipv4":{"address":{"addr":167772161},"network_length":24}},
        "peer_route_pairs":[direct(0, 0)]
    });
    let mut monitor = Monitor::default();
    let now = Instant::now();
    assert_eq!(monitor.sample(&info, now)["peers"][0]["remote"], true);
    let mut other = direct(1, 1);
    other["route"]["peer_id"] = json!(8);
    other["route"]["cost"] = json!(2);
    info["peer_route_pairs"].as_array_mut().unwrap().push(other);
    let rows = &monitor.sample(&info, now)["peers"];
    assert_eq!(rows[0]["remote"], false);
    assert_eq!(rows[1]["remote"], false);
    for (last, allowed) in [(0, false), (1, false), (3, true), (255, false), (257, false)] {
        info["peer_route_pairs"][1]["route"]["ipv4_addr"]["address"]["addr"] =
            json!(167772160 + last);
        let rows = &monitor.sample(&info, now)["peers"];
        let row = rows.as_array().unwrap().iter().find(|p| p["direct"] == false).unwrap();
        assert_eq!(row["remote"], allowed);
    }
}

#[test]
fn stale_or_mismatched_routes_do_not_claim_p2p() {
    let mut pair = direct(2, 3);
    pair["peer"]["peer_id"] = json!(8);
    assert!(remote(&pair).is_none());
    pair["peer"]["peer_id"] = json!(7);
    pair["peer"]["conns"][0]["is_closed"] = json!(true);
    assert!(remote(&pair).is_none());
    assert!(sample(r#"{"map":{}}"#, false).is_err());
}
