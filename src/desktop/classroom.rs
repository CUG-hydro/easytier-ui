use super::{connection_poll_delay, theme};
use easytier_ui::{
    classroom::{
        self, Access, LocalAddress, Member,
        api::{Client, Lease},
    },
    connection::{Connection, Status},
    remote::Targets,
};
use eframe::egui::{self, RichText};
use std::{io, path::PathBuf, sync::mpsc, thread, time::Instant};
use tempfile::NamedTempFile;
use zeroize::{Zeroize, Zeroizing};

pub(super) struct Panel {
    config: PathBuf,
    form: Form,
    session: Option<Session>,
    confirm_close: Option<String>,
    pending: Option<mpsc::Receiver<io::Result<Reply>>>,
    error: Option<String>,
}

#[derive(Default)]
struct Form {
    teacher: bool,
    course: String,
    number: String,
    teacher_password: Zeroizing<String>,
    token: Zeroizing<String>,
    password: Zeroizing<String>,
    courses: Option<Vec<String>>,
}

struct Session {
    course: String,
    teacher: bool,
    cidr: Option<String>,
    lease: Option<Lease>,
    _profile: NamedTempFile,
}

enum Action {
    Login(String, Zeroizing<String>),
    Logout,
    List,
    Create(Zeroizing<String>),
    Teach(String),
    Join(String, Zeroizing<String>),
    Close(String),
}

enum Reply {
    LoggedIn(Zeroizing<String>),
    LoggedOut,
    List(Vec<String>),
    Created(String),
    Access(Access, bool),
    Closed(String),
}

impl Action {
    fn run(self, client: Client, token: &str) -> io::Result<Reply> {
        Ok(match self {
            Self::Login(number, password) => Reply::LoggedIn(client.login(&number, &password)?),
            Self::Logout => {
                client.logout(token)?;
                Reply::LoggedOut
            }
            Self::List => Reply::List(client.list(token)?),
            Self::Create(password) => Reply::Created(client.create(token, &password)?),
            Self::Teach(code) => Reply::Access(client.teach(&code, token)?, true),
            Self::Join(code, password) => Reply::Access(client.join(&code, &password)?, false),
            Self::Close(code) => {
                client.close(&code, token)?;
                Reply::Closed(code)
            }
        })
    }
}

impl Panel {
    pub(super) fn new(config: PathBuf) -> Self {
        Self {
            config,
            form: Form::default(),
            session: None,
            confirm_close: None,
            pending: None,
            error: None,
        }
    }

    pub(super) fn active(&self) -> bool {
        self.session.is_some() || self.pending.is_some()
    }

    pub(super) fn clear_token(&mut self) {
        self.form.number.clear();
        self.form.teacher_password.zeroize();
        self.form.token.zeroize();
        self.form.password.zeroize();
        self.form.courses = None;
        self.confirm_close = None;
        self.error = None;
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, connection: &mut Connection) {
        if let Err(err) = connection.poll() {
            self.session = None;
            self.error = Some(err.to_string());
        }
        self.poll_request(ui, connection);
        self.poll_lease(ui.ctx(), connection);
        if let Some(delay) = connection_poll_delay(connection.status()) {
            ui.ctx().request_repaint_after(delay);
        }
        egui::CentralPanel::default().frame(theme::page()).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("classroom").show(ui, |ui| {
                ui.add_space(8.0);
                theme::centered(ui, 840.0, |ui| self.content(ui, connection));
            });
        });
    }

    fn content(&mut self, ui: &mut egui::Ui, connection: &mut Connection) {
        let pending = self.pending.is_some();
        if let Some(session) = &self.session {
            let (leave, target) = theme::card()
                .inner_margin(24)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.add_enabled_ui(!pending, |ui| session.show(ui, connection)).inner
                })
                .inner;
            if leave {
                if session.teacher {
                    self.confirm_close = Some(session.course.clone());
                } else {
                    self.disconnect(connection);
                }
            } else if let Some(target) = target {
                self.error = None;
                super::handoff::open(ui.ctx(), target, Targets::request_approval);
            }
        } else {
            let teacher = self.form.teacher;
            let action = ui.add_enabled_ui(!pending, |ui| entry(ui, &mut self.form)).inner;
            if teacher != self.form.teacher {
                self.clear_token();
            } else if let Some(action) = action {
                match action {
                    Action::Join(..) | Action::Teach(_)
                        if connection.status() != Status::Stopped =>
                    {
                        self.error = Some("请先在「管理员」页断开当前组网，再加入课程。".into());
                    }
                    Action::Close(code) => self.confirm_close = Some(code),
                    action => self.request(ui, action),
                }
            }
        }
        self.show_close_dialog(ui);
        if pending {
            ui.spinner();
        }
        if let Some(error) = &self.error {
            theme::notice(ui, error);
        }
    }

    fn show_close_dialog(&mut self, ui: &egui::Ui) {
        let Some(code) = self.confirm_close.take() else { return };
        let modal = egui::Modal::new(egui::Id::unique("end-course"))
            .show(ui.ctx(), |ui| confirm_close(ui, &code));
        if modal.inner == Some(true) {
            self.request(ui, Action::Close(code));
        } else if modal.inner.is_none() && !modal.should_close() {
            self.confirm_close = Some(code);
        }
    }

    fn request(&mut self, ui: &egui::Ui, action: Action) {
        let (send, receive) = mpsc::channel();
        let path = self.config.clone();
        let token = self.form.token.clone();
        if matches!(action, Action::Logout) {
            self.clear_token();
        }
        let context = ui.ctx().clone();
        thread::spawn(move || {
            let result = Client::open(&path).and_then(|client| action.run(client, &token));
            let _ = send.send(result);
            context.request_repaint();
        });
        self.error = None;
        self.pending = Some(receive);
    }

    fn poll_request(&mut self, ui: &egui::Ui, connection: &mut Connection) {
        let Some(pending) = &self.pending else { return };
        let result = match pending.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err(io::Error::other("课堂请求未完成")),
        };
        self.pending = None;
        if let Err(err) = &result
            && err.kind() == io::ErrorKind::PermissionDenied
            && !self.form.token.is_empty()
        {
            self.clear_token();
            if self.session.is_some() {
                self.disconnect(connection);
            }
        }
        self.error = result
            .and_then(|reply| self.apply(ui, reply, connection))
            .err()
            .map(|err| err.to_string());
    }

    fn apply(
        &mut self,
        ui: &egui::Ui,
        reply: Reply,
        connection: &mut Connection,
    ) -> io::Result<()> {
        match reply {
            Reply::LoggedIn(token) => {
                self.form.token = token;
                self.request(ui, Action::List);
            }
            Reply::LoggedOut => {}
            Reply::List(courses) => self.form.courses = Some(courses),
            Reply::Created(code) => self.form.courses.get_or_insert_with(Vec::new).insert(0, code),
            Reply::Access(access, teacher) => {
                let profile = access.profile(teacher)?;
                connection.connect(profile.path(), "")?;
                self.session = Some(Session {
                    course: access.code,
                    teacher,
                    cidr: access.cidr,
                    lease: access.p2p.then(|| Lease::new(Instant::now())),
                    _profile: profile,
                });
            }
            Reply::Closed(code) => {
                if let Some(courses) = &mut self.form.courses {
                    courses.retain(|course| course != &code);
                }
                if self.session.as_ref().is_some_and(|session| session.course == code) {
                    self.disconnect(connection);
                }
            }
        }
        Ok(())
    }

    fn poll_lease(&mut self, context: &egui::Context, connection: &mut Connection) {
        let Some(session) = &mut self.session else { return };
        let Some(lease) = &mut session.lease else { return };
        let context = context.clone();
        if let Err(err) =
            lease.poll(&self.config, &session.course, connection, move || context.request_repaint())
        {
            self.session = None;
            self.error = Some(err.to_string());
        }
    }

    fn disconnect(&mut self, connection: &mut Connection) {
        connection.disconnect();
        self.session = None;
        self.error = None;
    }
}

fn confirm_close(ui: &mut egui::Ui, code: &str) -> Option<bool> {
    ui.set_width(360.0);
    theme::title(ui, "结束这门课程？");
    ui.label(RichText::new(code).monospace());
    ui.label("课程号将永久失效，学生无法再加入。此操作无法撤销。");
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("取消").clicked() {
            Some(false)
        } else if ui.button(RichText::new("确认结束").color(theme::WARNING)).clicked() {
            Some(true)
        } else {
            None
        }
    })
    .inner
}

fn entry(ui: &mut egui::Ui, form: &mut Form) -> Option<Action> {
    if !form.token.is_empty() {
        return theme::card()
            .show(ui, |ui| {
                form.heading(ui);
                form.manage(ui)
            })
            .inner;
    }
    theme::card()
        .corner_radius(14)
        .inner_margin(0)
        .show(ui, |ui| {
            let rail_width = (ui.available_width() * 0.29).clamp(148.0, 236.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let background = ui.painter().add(egui::Shape::Noop);
                let rail = intro(ui, rail_width);
                let body = egui::Frame::new().inner_margin(22).show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        ui.set_min_height(242.0);
                        form.heading(ui);
                        ui.push_id(form.teacher, |ui| {
                            if form.teacher { form.login(ui) } else { form.join(ui) }
                        })
                        .inner
                    })
                    .inner
                });
                let rect = egui::Rect::from_min_max(
                    rail.min,
                    egui::pos2(rail.max.x, body.response.rect.bottom()),
                );
                let corners = egui::CornerRadius { nw: 13, sw: 13, ne: 0, se: 0 };
                ui.painter().set(background, egui::Shape::rect_filled(rect, corners, theme::NAVY));
                let center = egui::pos2(rect.right() - 46.0, rect.bottom() - 47.0);
                theme::network_mark(ui.painter(), center, 28.0, theme::MINT.gamma_multiply(0.55));
                body.inner
            })
            .inner
        })
        .inner
}

fn intro(ui: &mut egui::Ui, width: f32) -> egui::Rect {
    egui::Frame::new()
        .inner_margin(20)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(width - 40.0);
                ui.add_space(7.0);
                ui.label(
                    RichText::new("EASYTIER CLASSROOM").size(10.0).strong().color(theme::MINT),
                );
                ui.label(RichText::new("课堂空间").size(24.0).strong().color(egui::Color32::WHITE));
                ui.add_space(3.0);
                ui.label(
                    RichText::new("加入同一课堂，\n需要时发起远程协助。")
                        .size(13.0)
                        .color(egui::Color32::from_rgb(201, 214, 238)),
                );
            });
        })
        .response
        .rect
}

impl Form {
    fn join(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        theme::hint(ui, "粘贴教师分享的 32 位课程号，按需填写密码。");
        ui.add_space(5.0);
        let code = theme::field(ui, "课程号", "输入课程号", &mut self.course, false);
        let password =
            theme::field(ui, "课程密码", "教师设置了密码才填写", &mut self.password, true);
        submit(ui, "加入课程", &[code, password])
            .then(|| Action::Join(self.course.trim().into(), std::mem::take(&mut self.password)))
    }

    fn login(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        theme::hint(ui, "忘记教师密码？请联系管理员重置。");
        ui.add_space(5.0);
        let number = theme::field(ui, "工号", "输入工号", &mut self.number, false);
        let password =
            theme::field(ui, "教师密码", "输入教师密码", &mut self.teacher_password, true);
        if number.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            password.request_focus();
        }
        submit(ui, "登录", &[password]).then(|| {
            Action::Login(self.number.trim().into(), std::mem::take(&mut self.teacher_password))
        })
    }

    fn manage(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        let logout = ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), ui.spacing().interact_size.y),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                let clicked = ui.button("退出登录").clicked();
                ui.add(egui::Label::new(format!("工号：{}", self.number.trim())).truncate());
                clicked
            },
        );
        if logout.inner {
            return Some(Action::Logout);
        }
        theme::field(ui, "课程密码", "可选，至少 8 个字符", &mut self.password, true);
        let action = ui
            .horizontal(|ui| {
                if ui.add(theme::primary("创建课程")).clicked() {
                    Some(Action::Create(std::mem::take(&mut self.password)))
                } else if ui.button("查询课程").clicked() {
                    Some(Action::List)
                } else {
                    None
                }
            })
            .inner;
        if let Some(courses) = &self.courses {
            if courses.is_empty() {
                theme::hint(ui, "暂无课程");
            }
            for code in courses {
                if let Some(action) = course_row(ui, code) {
                    return Some(action);
                }
            }
        }
        action
    }

    fn heading(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let title = if !self.token.is_empty() {
                "我的课程"
            } else if self.teacher {
                "教师登录"
            } else {
                "加入课堂"
            };
            theme::title(ui, title);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                egui::Frame::new().fill(theme::SURFACE).corner_radius(9).inner_margin(3).show(
                    ui,
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if ui.add(theme::tab("教师", self.teacher)).clicked() {
                            self.teacher = true;
                        }
                        if ui.add(theme::tab("学生", !self.teacher)).clicked() {
                            self.teacher = false;
                        }
                    },
                );
            });
        });
    }
}

fn submit(ui: &mut egui::Ui, label: &str, fields: &[egui::Response]) -> bool {
    ui.add_space(7.0);
    ui.add_sized([ui.available_width(), 40.0], theme::primary(label)).clicked()
        || (ui.is_enabled()
            && fields.iter().any(egui::Response::lost_focus)
            && ui.input(|i| i.key_pressed(egui::Key::Enter)))
}

fn copy_course(ui: &mut egui::Ui, code: &str) {
    let id = ui.scope_id().with(code);
    let label = if theme::recently_copied(ui, id) {
        RichText::new("已复制").color(theme::SUCCESS)
    } else {
        RichText::new("复制课程号")
    };
    if ui.add_sized([100.0, 32.0], egui::Button::new(label)).clicked() {
        theme::copy(ui, id, code);
    }
}

fn course_row(ui: &mut egui::Ui, code: &str) -> Option<Action> {
    ui.separator();
    ui.label(RichText::new(code).monospace());
    ui.horizontal(|ui| {
        let enter = ui.add(theme::primary("进入课程")).clicked();
        copy_course(ui, code);
        let close = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.button(RichText::new("结束课程").color(theme::WARNING)).clicked()
        });
        if enter {
            Some(Action::Teach(code.into()))
        } else if close.inner {
            Some(Action::Close(code.into()))
        } else {
            None
        }
    })
    .inner
}

impl Session {
    fn show(&self, ui: &mut egui::Ui, connection: &Connection) -> (bool, Option<Targets>) {
        let leave = ui
            .horizontal(|ui| {
                theme::title(ui, "课堂");
                theme::status(ui, if self.teacher { "教师" } else { "学生" }, theme::BLUE);
                if self.lease.is_some() {
                    theme::status(ui, "P2P 优先", theme::BLUE);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.button(if self.teacher { "结束课程" } else { "退出课程" }).clicked()
                })
                .inner
            })
            .inner;
        if self.teacher {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&self.course).monospace());
                copy_course(ui, &self.course);
            });
        }
        let view = connection.snapshot().filter(|_| !connection.refresh_failed());
        self.show_addresses(ui, classroom::local_address(view));
        let rows = view.and_then(|view| classroom::roster(view, self.teacher));
        let Some(rows) = rows else {
            let hint = match connection.status() {
                Status::Authorizing => "请授权启动 EasyTier 特权助手。",
                _ if connection.refresh_failed() => "正在重试读取课堂成员…",
                _ if self.teacher => "正在建立课堂网络…",
                _ => "等待教师上线…",
            };
            empty_roster(ui, hint);
            return (leave, None);
        };
        (leave, show_roster(ui, &rows))
    }

    fn show_addresses(&self, ui: &mut egui::Ui, local: LocalAddress) {
        let (address, color) = match local {
            LocalAddress::Unknown => ("尚未读取".into(), theme::MUTED),
            LocalAddress::Unassigned => ("尚未分配".into(), theme::MUTED),
            LocalAddress::Assigned(ip) => (ip.to_string(), theme::BLUE),
            LocalAddress::Conflict(ip) => (format!("{ip}（地址冲突）"), theme::WARNING),
        };
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            theme::hint(ui, "课程网段");
            ui.label(
                RichText::new(self.cidr.as_deref().unwrap_or("自动分配（旧课程）")).monospace(),
            );
            ui.separator();
            theme::hint(ui, "本机虚拟 IP");
            ui.label(RichText::new(address).monospace().color(color));
        });
    }
}

fn empty_roster(ui: &mut egui::Ui, message: &str) {
    ui.add_space(8.0);
    egui::Frame::new().fill(theme::SURFACE).corner_radius(9).inner_margin(18).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        theme::hint(ui, message);
    });
}

fn show_roster(
    ui: &mut egui::Ui,
    rows: &[(Member<'_>, Targets, &easytier_ui::Peer)],
) -> Option<Targets> {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("在线成员").size(16.0).strong());
        theme::status(ui, &rows.len().to_string(), theme::SUCCESS);
    });
    if rows.is_empty() {
        empty_roster(ui, "等待学生加入…");
        return None;
    }
    theme::hint(ui, "远程协助需要对方在 RustDesk 中确认。");
    ui.add_space(4.0);
    let mut target = None;
    for &(member, route, peer) in rows {
        ui.separator();
        if roster_row(ui, member, route, peer.is_relay()) {
            target = Some(route);
        }
    }
    target
}

fn roster_row(ui: &mut egui::Ui, member: Member<'_>, route: Targets, relay: bool) -> bool {
    let label = match member {
        Member::Teacher => "教师".into(),
        Member::Student(id) => format!("学生 · {id}"),
    };
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 38.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            let assist = ui.button("远程协助").clicked();
            let (path, color) =
                if relay { ("中继", theme::WARNING) } else { ("直连", theme::SUCCESS) };
            theme::status(ui, path, color);
            ui.label(RichText::new(route.peer_ip().to_string()).monospace().color(theme::BLUE));
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(&label).size(14.0)).truncate())
                    .on_hover_text(label);
            });
            assist
        },
    )
    .inner
}
