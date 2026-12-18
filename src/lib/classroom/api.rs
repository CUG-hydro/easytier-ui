use super::{Access, invalid, valid_code};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::{
    fs, io,
    path::Path,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};
use ureq::{Agent, Error};
use url::{Host, Url};
use zeroize::Zeroizing;

#[derive(serde::Deserialize)]
struct Networks {
    courses: Option<Vec<String>>,
    #[cfg(feature = "mobile")]
    #[serde(default)]
    management: bool,
}

impl Networks {
    fn courses(self) -> io::Result<Vec<String>> {
        let mut codes = self.courses.ok_or_else(|| io::Error::other("课堂组网暂不可用"))?;
        codes.retain(|code| valid_code(code));
        Ok(codes)
    }
}

pub const CONFIG_FILE: &str = "classroom-api.txt";

pub struct Client {
    base: Url,
    http: Agent,
}

impl Client {
    pub fn open(path: &Path) -> io::Result<Self> {
        let base = fs::read_to_string(path).map_err(|err| match err.kind() {
            io::ErrorKind::NotFound => invalid("未配置课堂服务，请联系管理员"),
            _ => err,
        })?;
        Self::new(base.trim())
    }

    pub fn new(address: &str) -> io::Result<Self> {
        let base = Url::parse(address).map_err(|_| invalid("课堂服务网址无效"))?;
        let loopback = match base.host() {
            Some(Host::Ipv4(ip)) => ip.is_loopback(),
            Some(Host::Ipv6(ip)) => ip.is_loopback(),
            _ => false,
        };
        if !(base.scheme() == "https" || base.scheme() == "http" && loopback)
            || !base.has_host()
            || !base.username().is_empty()
            || base.password().is_some()
            || base.query().is_some()
            || base.fragment().is_some()
        {
            return Err(invalid("课堂服务必须使用 HTTPS"));
        }
        let http = Agent::config_builder()
            .max_redirects(0)
            .max_redirects_will_error(true)
            .timeout_global(Some(Duration::from_secs(15)))
            .build()
            .into();
        Ok(Self { base, http })
    }

    pub fn login(&self, number: &str, password: &str) -> io::Result<Zeroizing<String>> {
        self.sign_in(number, password, false)
    }

    #[cfg(feature = "mobile")]
    pub(crate) fn mobile_login(
        &self,
        number: &str,
        password: &str,
    ) -> io::Result<Zeroizing<String>> {
        self.sign_in(number, password, true)
    }

    fn sign_in(
        &self,
        number: &str,
        password: &str,
        remember_mobile: bool,
    ) -> io::Result<Zeroizing<String>> {
        #[derive(serde::Deserialize)]
        struct Session {
            token: String,
        }
        let number = number.trim();
        if number.is_empty() || password.is_empty() {
            return Err(invalid("请输入工号和教师密码"));
        }
        let mut body = json!({"number": number, "password": password});
        if remember_mobile {
            body["remember_mobile"] = true.into();
        }
        let session: Session = self.request("/teacher/login", None, Some(body))?;
        let token = Zeroizing::new(session.token);
        if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(invalid("课堂服务返回的登录信息无效"));
        }
        Ok(token)
    }

    pub fn logout(&self, token: &str) -> io::Result<()> {
        let _: Value = self.request("/teacher/logout", Some(token), Some(json!({})))?;
        Ok(())
    }

    pub fn list(&self, token: &str) -> io::Result<Vec<String>> {
        self.request::<Networks>("/courses", Some(token), None)?.courses()
    }

    #[cfg(feature = "mobile")]
    pub(crate) fn mobile_networks(
        &self,
        token: &str,
        use_default: bool,
    ) -> io::Result<Vec<String>> {
        let result: Networks = self.request("/courses", Some(token), None)?;
        if !result.management {
            return result.courses();
        }
        let mut codes = vec!["management".into()];
        if !use_default && result.courses.is_some() {
            codes.extend(result.courses()?);
        }
        Ok(codes)
    }

    #[cfg(feature = "mobile")]
    pub(crate) fn mobile_profile(&self, code: &str, token: &str) -> io::Result<String> {
        if code != "management" {
            return self.teach(code, token)?.mobile_profile();
        }
        let profile: super::Management =
            self.request("/teach", Some(token), Some(json!({"code": code})))?;
        profile.config()
    }

    pub fn create(&self, token: &str, password: &str) -> io::Result<String> {
        #[derive(serde::Deserialize)]
        struct Course {
            code: String,
        }
        let (path, body) = if password.is_empty() {
            ("/courses", json!({}))
        } else {
            if password.chars().count() < 8 || password.len() > 128 {
                return Err(invalid("课程密码至少 8 个字符，最多 128 字节"));
            }
            ("/courses/protected", json!({"password": password}))
        };
        let result: Course = self.request(path, Some(token), Some(body))?;
        checked_code(&result.code)?;
        Ok(result.code)
    }

    pub fn teach(&self, code: &str, token: &str) -> io::Result<Access> {
        self.access("/teach", code, Some(token), json!({"code": code}))
    }

    pub fn join(&self, code: &str, password: &str) -> io::Result<Access> {
        if password.len() > 128 {
            return Err(invalid("课程密码最多 128 字节"));
        }
        self.access("/join", code, None, json!({"code": code, "password": password}))
    }

    fn access(
        &self,
        path: &str,
        code: &str,
        token: Option<&str>,
        body: Value,
    ) -> io::Result<Access> {
        checked_code(code)?;
        let access: Access = self.request(path, token, Some(body))?;
        if access.code != code {
            return Err(invalid("课堂服务返回了不同的课程号"));
        }
        Ok(access)
    }

    pub fn active(&self, code: &str) -> io::Result<bool> {
        #[derive(serde::Deserialize)]
        struct CourseStatus {
            active: bool,
        }
        checked_code(code)?;
        let status: CourseStatus = self.request("/status", None, Some(json!({"code": code})))?;
        Ok(status.active)
    }

    pub fn close(&self, code: &str, token: &str) -> io::Result<()> {
        checked_code(code)?;
        let _: Value = self.request("/close", Some(token), Some(json!({"code": code})))?;
        Ok(())
    }

    fn request<T: DeserializeOwned>(
        &self,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> io::Result<T> {
        let address = format!("{}{path}", self.base.as_str().trim_end_matches('/'));
        let auth = token.map(teacher_auth).transpose()?;
        let mut response = match body {
            Some(body) => {
                let mut request = self.http.post(&address);
                if let Some(auth) = auth.as_deref() {
                    request = request.header("Authorization", auth);
                }
                request.send_json(body)
            }
            None => {
                let mut request = self.http.get(&address);
                if let Some(auth) = auth.as_deref() {
                    request = request.header("Authorization", auth);
                }
                request.call()
            }
        }
        .map_err(|err| service_error(path, err))?;
        response
            .body_mut()
            .with_config()
            .limit(128 * 1024)
            .read_json()
            .map_err(|err| service_error(path, err))
    }
}

const LEASE_CHECK: Duration = Duration::from_secs(10);
const LEASE_TTL: Duration = Duration::from_secs(30);

/// A direct connection can outlive its gateway. A managed client must stop
/// its core when the classroom service closes the course or stops confirming it.
pub struct Lease {
    expires: Instant,
    next: Instant,
    pending: Option<(Instant, Receiver<io::Result<bool>>)>,
}

impl Lease {
    pub fn new(now: Instant) -> Self {
        Self { expires: now + LEASE_TTL, next: now, pending: None }
    }

    fn due(&mut self, now: Instant) -> io::Result<bool> {
        if now >= self.expires {
            return Err(io::Error::other("课堂状态验证超时，已断开课程"));
        }
        if let Some((started, pending)) = self.pending.take() {
            match pending.try_recv() {
                Ok(Ok(true)) => self.expires = started + LEASE_TTL,
                Ok(Ok(false)) => return Err(io::Error::other("课程已结束")),
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => {}
                Err(TryRecvError::Empty) => {
                    self.pending = Some((started, pending));
                    return Ok(false);
                }
            }
        }
        Ok(now >= self.next)
    }

    pub fn poll(
        &mut self,
        path: &Path,
        code: &str,
        connection: &mut crate::connection::Connection,
        wake: impl FnOnce() + Send + 'static,
    ) -> io::Result<()> {
        let now = Instant::now();
        if self.due(now).inspect_err(|_| connection.disconnect())? {
            let (send, receive) = mpsc::channel();
            let path = path.to_owned();
            let code = code.to_owned();
            thread::spawn(move || {
                let _ = send.send(Client::open(&path).and_then(|client| client.active(&code)));
                wake();
            });
            self.pending = Some((now, receive));
            self.next = now + LEASE_CHECK;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../tests/classroom_lease.rs"]
mod tests;

fn checked_code(code: &str) -> io::Result<()> {
    if !valid_code(code) {
        return Err(invalid("请输入教师提供的 32 位课程号"));
    }
    Ok(())
}

fn teacher_auth(token: &str) -> io::Result<Zeroizing<String>> {
    if token.len() < 32 || !token.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(invalid("请先登录教师账号"));
    }
    Ok(format!("Bearer {token}").into())
}

fn service_error(path: &str, error: Error) -> io::Error {
    io::Error::other(match error {
        Error::StatusCode(403) if path == "/join" => "请输入正确的课程密码",
        Error::StatusCode(401) => {
            let message = if path == "/teacher/login" {
                "工号或教师密码错误，请联系管理员确认账号已启用"
            } else {
                "教师登录已失效，请重新登录"
            };
            return io::Error::new(io::ErrorKind::PermissionDenied, message);
        }
        Error::StatusCode(403 | 404) if path == "/teach" => {
            return io::Error::new(io::ErrorKind::NotFound, "课程已结束或无权管理");
        }
        Error::StatusCode(403) => "无权管理该课程",
        Error::StatusCode(429) => "登录请求过多，请稍后再试",
        Error::StatusCode(404 | 503) if path == "/teacher/login" => "服务器尚未启用教师密码登录",
        Error::StatusCode(404) => "课程不存在或已结束",

        Error::StatusCode(503) => "EasyTier Web 网关未启用 TCP 转发",
        _ => "课堂服务请求失败，请检查部署或网络",
    })
}
