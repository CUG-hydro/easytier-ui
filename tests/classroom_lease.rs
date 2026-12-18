use super::*;

#[test]
fn lease_closes_on_explicit_status_and_expires_without_confirmation() {
    let start = Instant::now();
    let mut lease = Lease::new(start);
    assert!(lease.due(start).unwrap());
    let (send, receive) = mpsc::channel();
    lease.pending = Some((start, receive));
    lease.next = start + LEASE_CHECK;
    assert!(!lease.due(start).unwrap());
    send.send(Ok(false)).unwrap();
    assert!(lease.due(start + Duration::from_secs(1)).is_err());

    let mut lease = Lease::new(start);
    let (send, receive) = mpsc::channel();
    lease.pending = Some((start, receive));
    lease.next = start + LEASE_CHECK;
    send.send(Err(io::Error::other("offline"))).unwrap();
    assert!(lease.due(start + LEASE_CHECK).unwrap());
    assert!(lease.due(start + LEASE_TTL).is_err());
}

#[test]
fn lease_uses_request_start_and_does_not_accept_late_replies() {
    let start = Instant::now();
    let sent = start + LEASE_CHECK;
    let mut lease = Lease::new(start);
    let (send, receive) = mpsc::channel();
    lease.pending = Some((sent, receive));
    lease.next = sent + LEASE_CHECK;
    send.send(Ok(true)).unwrap();
    assert!(!lease.due(sent + Duration::from_secs(1)).unwrap());
    assert_eq!(lease.expires, sent + LEASE_TTL);
    assert!(lease.due(sent + LEASE_TTL).is_err());
}

const CODE: &str = "0123456789ab4def8123456789abcdef";

fn post_server(
    path: &'static str,
    payload: Value,
    token: Option<&'static str>,
    status: &'static str,
    body: &'static str,
) -> (String, thread::JoinHandle<()>) {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
    };

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let worker = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut reader = BufReader::new(&mut stream);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, format!("POST {path} HTTP/1.1\r\n"));
        let mut authorization = None;
        let mut length = 0;
        loop {
            line.clear();
            assert_ne!(reader.read_line(&mut line).unwrap(), 0);
            if line == "\r\n" {
                break;
            }
            let (name, value) = line.split_once(':').unwrap();
            if name.eq_ignore_ascii_case("authorization") {
                authorization = Some(value.trim().to_owned());
            }
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().unwrap();
            }
        }
        let mut bytes = vec![0; length];
        reader.read_exact(&mut bytes).unwrap();
        assert_eq!(authorization, token.map(|value| format!("Bearer {value}")));
        assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), payload);
        write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });
    (address, worker)
}

#[test]
fn teacher_password_is_only_sent_at_login() {
    const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let credentials = json!({"number": "001", "password": " pass word "});
    let reply = r#"{"token":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"}"#;
    let (url, worker) = post_server("/teacher/login", credentials.clone(), None, "200 OK", reply);
    let session = Client::new(&url).unwrap().login(" 001 ", " pass word ").unwrap();
    worker.join().unwrap();
    assert_eq!(session.as_str(), TOKEN);

    let (url, worker) = post_server("/teacher/logout", json!({}), Some(TOKEN), "200 OK", "{}");
    Client::new(&url).unwrap().logout(&session).unwrap();
    worker.join().unwrap();

    let (url, worker) = post_server("/teacher/login", credentials, None, "401 Unauthorized", "{}");
    let err = Client::new(&url).unwrap().login("001", " pass word ").unwrap_err();
    worker.join().unwrap();
    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
}

#[cfg(feature = "mobile")]
#[test]
fn phone_requests_a_persistent_session_only_at_login() {
    let credentials = json!({"number": "001", "password": "phone-pass", "remember_mobile": true});
    let reply = r#"{"token":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"}"#;
    let (url, worker) = post_server("/teacher/login", credentials, None, "200 OK", reply);
    let session = Client::new(&url).unwrap().mobile_login("001", "phone-pass").unwrap();
    worker.join().unwrap();
    assert_eq!(session.len(), 64);
}

#[cfg(feature = "mobile")]
#[test]
fn management_profile_is_not_a_classroom_or_a_desktop_clone() {
    const TOKEN: &str = "a0123456789abcdef0123456789abcdef";
    let (url, server) = post_server(
        "/teach",
        json!({"code": "management"}),
        Some(TOKEN),
        "200 OK",
        r#"{"network":"private","key":"test-only","relay":"tcp://127.0.0.1:11010",
            "cidr":"10.44.77.0/24","ipv4":"10.44.77.2/24","rpc_portal":"0.0.0.0:1234"}"#,
    );
    let client = Client::new(&url).unwrap();
    assert!(client.teach("management", TOKEN).is_err());
    let profile = client.mobile_profile("management", TOKEN).unwrap();
    let config = profile.parse::<toml::Table>().unwrap();
    assert_eq!(config["network_identity"]["network_secret"].as_str(), Some("test-only"));
    assert_eq!(config["dhcp"].as_str(), Some("10.44.77.0/24"));
    assert!(!config.contains_key("ipv4"));
    assert!(!config.contains_key("secure_mode"));
    assert!(!config.contains_key("rpc_portal"));
    server.join().unwrap();
}

#[test]
fn revoked_network_is_not_a_transient_connection_error() {
    for status in ["403 Forbidden", "404 Not Found"] {
        let (url, worker) = post_server("/teach", json!({"code": CODE}), Some(CODE), status, "{}");
        let error = Client::new(&url).unwrap().teach(CODE, CODE).err().unwrap();
        worker.join().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }
}

#[test]
fn status_requests_renew_or_revoke_the_managed_lease() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(CONFIG_FILE);
    let mut connection = crate::connection::Connection::new(dir.path().join("unused-core"));
    for (status, body, expected) in [
        ("200 OK", r#"{"active":true}"#, Some(true)),
        ("200 OK", r#"{"active":false}"#, Some(false)),
        ("200 OK", r#"{"active":"true"}"#, None),
        ("503 Service Unavailable", "{}", None),
    ] {
        let (address, worker) = post_server("/status", json!({"code": CODE}), None, status, body);
        fs::write(&path, address).unwrap();
        let start = Instant::now() - Duration::from_secs(1);
        let mut lease = Lease::new(start);
        let (send, receive) = mpsc::channel();
        lease.poll(&path, CODE, &mut connection, move || send.send(()).unwrap()).unwrap();
        receive.recv_timeout(Duration::from_secs(10)).unwrap();
        worker.join().unwrap();
        let result = lease.poll(&path, CODE, &mut connection, || panic!("unexpected request"));
        match expected {
            Some(true) => {
                result.unwrap();
                assert!(lease.expires > start + LEASE_TTL);
            }
            Some(false) => assert_eq!(result.unwrap_err().to_string(), "课程已结束"),
            None => {
                result.unwrap();
                assert_eq!(lease.expires, start + LEASE_TTL);
            }
        }
        assert!(lease.pending.is_none());
    }
}

#[test]
fn expired_lease_stops_without_sending_another_request() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(CONFIG_FILE);
    let mut connection = crate::connection::Connection::new(dir.path().join("unused-core"));
    let mut lease = Lease::new(Instant::now() - LEASE_TTL);
    let error = lease
        .poll(&path, CODE, &mut connection, || panic!("expired lease requested status"))
        .unwrap_err();
    assert_eq!(error.to_string(), "课堂状态验证超时，已断开课程");
    assert_eq!(connection.status(), crate::connection::Status::Stopped);
    assert!(lease.pending.is_none());
    assert!(Client::open(&path).is_err());
    assert!(Client::new("http://127.0.0.1:1").unwrap().active("invalid").is_err());
}
