use super::theme;
use easytier_ui::login::Login;
use eframe::egui;
use std::io;
use zeroize::{Zeroize, Zeroizing};

#[derive(Default)]
pub(super) struct Form {
    password: Zeroizing<String>,
    confirmation: Zeroizing<String>,
    error: Option<String>,
}

impl Form {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, login: &mut io::Result<Login>) -> bool {
        let login = login.as_mut();
        egui::CentralPanel::default()
            .frame(theme::page())
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .show(ui, |ui| {
                        ui.add_space(16.0);
                        theme::centered(ui, 420.0, |ui| {
                            theme::card()
                                .inner_margin(24)
                                .show(ui, |ui| self.fields(ui, login))
                                .inner
                        })
                    })
                    .inner
            })
            .inner
    }

    fn fields(&mut self, ui: &mut egui::Ui, login: Result<&mut Login, &mut io::Error>) -> bool {
        let login = match login {
            Ok(login) => login,
            Err(err) => {
                theme::notice(ui, &format!("无法读取本机登录记录：{err}"));
                return false;
            }
        };
        let setup = login.needs_setup();
        let heading = if setup { "设置管理员密码" } else { "管理员登录" };
        ui.horizontal(|ui| {
            theme::title(ui, heading);
            theme::status(ui, "仅限本机", theme::BLUE);
        });
        let hint = if setup {
            "首次使用，请为本机的组网和设置单独设置密码。"
        } else {
            "请输入本机管理员密码，不是教师或课堂后台密码。"
        };
        theme::hint(ui, hint);
        ui.add_space(9.0);
        let mut input = theme::field(ui, "登录密码", "输入密码", &mut self.password, true);
        if setup {
            let next = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            input = theme::field(ui, "确认密码", "再输入一次", &mut self.confirmation, true);
            if next {
                input.request_focus();
            }
        }
        let action = if setup { "设置并登录" } else { "登录" };
        let enter = input.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        ui.add_space(6.0);
        if ui.add_sized([ui.available_width(), 40.0], theme::primary(action)).clicked() || enter {
            match login.authenticate(&self.password, &self.confirmation) {
                Ok(()) => return true,
                Err(err) => {
                    self.error = Some(err.to_string());
                    if !setup {
                        self.password.zeroize();
                        input.request_focus();
                    }
                }
            }
        }
        if let Some(error) = &self.error {
            theme::notice(ui, error);
        }
        false
    }
}
