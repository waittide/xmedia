use super::{
    Task, Update,
    client::{Client, Kind},
    connections::{encode, list, str_at},
};
use anyhow::Result;
use axum::http::Method;
use cpui::{IconName as Icon, Ui};
use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Panel {
    #[default]
    Libraries,
    Accounts,
    Profile,
}
impl Panel {
    fn path(self) -> &'static str {
        match self {
            Self::Libraries => "/system/overview",
            Self::Accounts => "/users",
            Self::Profile => "/auth/me",
        }
    }
}
pub struct Request {
    panel: Panel,
    change: Option<(Method, String, Value)>,
}
impl Request {
    pub fn load(panel: Panel) -> Task {
        Task::Manage(Box::new(Self {
            panel,
            change: None,
        }))
    }
    fn change(panel: Panel, method: Method, url: String, body: Value) -> Task {
        Task::Manage(Box::new(Self {
            panel,
            change: Some((method, url, body)),
        }))
    }
}
pub async fn execute(c: &Client, request: Request) -> Result<Update> {
    let panel = request.panel;
    let changed = request.change.is_some();
    if let Some((method, path, payload)) = request.change {
        c.request(method, &path, (!payload.is_null()).then_some(payload))
            .await?;
    }
    let mut me = c.json("/auth/me").await?;
    strip_private(&mut me);
    let mut data = if panel == Panel::Profile {
        Value::Null
    } else {
        c.json(panel.path()).await?
    };
    if panel == Panel::Accounts
        && let Some(rows) = data.as_array_mut()
    {
        for row in rows {
            strip_private(row);
        }
    }
    Ok(Update::Management(panel, me, data, changed))
}
fn strip_private(user: &mut Value) {
    if let Some(v) = user.as_object_mut() {
        v.remove("api_key");
        v.remove("preferences");
    }
}
#[derive(Default)]
pub struct Manage {
    pub active: bool,
    panel: Panel,
    me: Value,
    data: Value,
    notice: String,
    edit: String,
    name: String,
    path: String,

    confirm: String,
    password: String,
    current: String,
    admin: bool,
}
impl Manage {
    pub fn update(&mut self, panel: Panel, me: Value, data: Value, changed: bool) {
        *self = Self {
            panel,
            me,
            data,
            active: true,
            notice: if changed {
                "已更新".into()
            } else {
                String::new()
            },
            ..Default::default()
        };
    }
    pub fn show(&mut self, ui: &mut Ui<'_>, local: bool, kind: Kind) -> Option<Task> {
        let mut task = None;
        ui.row().w_fill().gap(6).items_center().children(|ui| {
            ui.text(format!(
                "{} · {}",
                str_at(&self.me, "username"),
                if self.me["role"] == "admin" {
                    "管理员"
                } else {
                    "成员"
                }
            ))
            .w_fill()
            .truncate();
            if ui
                .button("刷新")
                .icon(Icon::Refresh)
                .icon_only()
                .tooltip("刷新")
                .clicked()
            {
                task = Some(Request::load(self.panel));
            }
        });
        let admin = self.me["role"] == "admin";
        let mut tabs = vec![(Panel::Libraries, "媒体库与扫描")];
        if admin && !local {
            tabs.push((Panel::Accounts, "用户管理"));
        }
        if !local {
            tabs.push((Panel::Profile, "个人账号"));
        }
        let mut panel = self.panel;
        if ui.select(&mut panel, &tabs).w_fill().changed() {
            task = Some(Request::load(panel));
        }
        if !self.notice.is_empty() {
            ui.text(&self.notice).muted().w_fill();
        }
        match self.panel {
            Panel::Libraries => {
                for lib in list(&self.data, "libraries")
                    .iter()
                    .filter(|lib| lib["media_kind"] == kind.as_str())
                {
                    let id = str_at(lib, "id");
                    let url = format!("/libraries/{}", encode(id));
                    let mounted = lib["kind"]["type"] == "local_mount";
                    ui.card().w_fill().p(12).gap(6).children(|ui| {
                        ui.text(str_at(lib, "name")).w_fill().font_semibold();
                        ui.text(format!("{} 项", lib["item_count"])).muted();
                        if let Some(root) = lib["kind"]["root_path"].as_str() {
                            ui.text(root).selectable().w_fill().text_sm();
                        }
                        if admin {
                            ui.row().gap(6).children(|ui| {
                                if mounted && ui.button("扫描").clicked() {
                                    task = Some(Request::change(
                                        panel,
                                        Method::POST,
                                        format!("{url}/scan"),
                                        Value::Null,
                                    ));
                                }
                                if ui.button("改名").clicked() {
                                    self.edit = id.into();
                                    self.name = str_at(lib, "name").into();
                                }
                                if mounted
                                    && ui
                                        .button(if self.confirm == id {
                                            "确认移除"
                                        } else {
                                            "移除"
                                        })
                                        .ghost()
                                        .clicked()
                                {
                                    if self.confirm == id {
                                        task = Some(Request::change(
                                            panel,
                                            Method::DELETE,
                                            url,
                                            Value::Null,
                                        ));
                                    } else {
                                        self.confirm = id.into();
                                    }
                                }
                            });
                        }
                    });
                }
                if admin {
                    ui.heading(if self.edit.is_empty() {
                        "挂载已有目录"
                    } else {
                        "修改媒体库名称"
                    });
                    ui.text_input(&mut self.name)
                        .placeholder("媒体库名称")
                        .w_fill();
                    if self.edit.is_empty() {
                        ui.text_input(&mut self.path)
                            .placeholder(if local {
                                "本机可读的绝对路径"
                            } else {
                                "服务器上的绝对路径"
                            })
                            .w_fill();
                        if local
                            && !cfg!(any(target_os = "android", target_os = "ios"))
                            && ui.button("选择目录").icon(Icon::FolderOpen).clicked()
                        {
                            ui.show_file_dialog("mount", cpui::FileDialog::open_folder());
                        }
                        if let Some(path) = ui
                            .file_dialog_result("mount")
                            .and_then(|paths| paths.first())
                        {
                            self.path = path.display().to_string();
                        }
                        if ui
                            .button("添加媒体库")
                            .primary()
                            .disabled(self.name.trim().is_empty() || self.path.trim().is_empty())
                            .clicked()
                        {
                            task = Some(Request::change(
                                panel,
                                Method::POST,
                                "/libraries".into(),
                                json!({"name":self.name.trim(),"media_kind":kind.as_str(),"root_path":self.path.trim()}),
                            ));
                        }
                    } else {
                        if ui.button("保存名称").primary().clicked() {
                            task = Some(Request::change(
                                panel,
                                Method::PATCH,
                                format!("/libraries/{}", encode(&self.edit)),
                                json!({"name":self.name.trim()}),
                            ));
                        }
                        if ui.button("取消").clicked() {
                            self.edit.clear();
                            self.name.clear();
                        }
                    }
                }
            }
            Panel::Profile => {
                ui.heading("修改密码");
                ui.text_input(&mut self.current)
                    .password()
                    .placeholder("当前密码")
                    .w_fill();
                ui.text_input(&mut self.password)
                    .password()
                    .placeholder("新密码")
                    .w_fill();
                if ui
                    .button("更新密码")
                    .primary()
                    .disabled(self.current.is_empty() || self.password.is_empty())
                    .clicked()
                {
                    task = Some(Request::change(
                        panel,
                        Method::POST,
                        "/auth/password".into(),
                        json!({"current_password":std::mem::take(&mut self.current),"new_password":std::mem::take(&mut self.password)}),
                    ));
                }
            }
            Panel::Accounts => {
                for user in self.data.as_array().map(Vec::as_slice).unwrap_or_default() {
                    let id = str_at(user, "id");
                    let url = format!("/users/{}", encode(id));
                    let enabled = user["is_active"] == true;
                    ui.card().p(12).w_fill().gap(6).children(|ui| {
                        ui.text(format!(
                            "{} · {}",
                            str_at(user, "username"),
                            str_at(user, "display_name")
                        ))
                        .w_fill();
                        if user["id"] != self.me["id"] {
                            ui.row().gap(6).children(|ui| {
                                if ui.button("编辑").clicked() {
                                    self.edit = id.into();
                                    self.name = str_at(user, "display_name").into();
                                    self.admin = user["role"] == "admin";
                                    self.password.clear();
                                }
                                if ui.button(if enabled { "停用" } else { "启用" }).clicked() {
                                    task = Some(Request::change(
                                        panel,
                                        Method::PATCH,
                                        url.clone(),
                                        json!({"is_active":!enabled}),
                                    ));
                                }
                                if ui
                                    .button(if self.confirm == id {
                                        "确认删除"
                                    } else {
                                        "删除"
                                    })
                                    .ghost()
                                    .clicked()
                                {
                                    if self.confirm == id {
                                        task = Some(Request::change(
                                            panel,
                                            Method::DELETE,
                                            url,
                                            Value::Null,
                                        ));
                                    } else {
                                        self.confirm = id.into();
                                    }
                                }
                            });
                        }
                    });
                }
                let new = self.edit.is_empty();
                ui.heading(if new { "新建用户" } else { "编辑用户" });
                ui.text_input(&mut self.name)
                    .placeholder(if new { "用户名" } else { "显示名称" })
                    .w_fill();
                ui.text_input(&mut self.password)
                    .password()
                    .placeholder(if new {
                        "初始密码"
                    } else {
                        "重置密码，留空不修改"
                    })
                    .w_fill();
                super::style::switch(ui, "管理员", &mut self.admin);
                if ui
                    .button("保存")
                    .primary()
                    .disabled(self.name.trim().is_empty() || new && self.password.is_empty())
                    .clicked()
                {
                    let mut payload = json!({"role":if self.admin{"admin"}else{"member"}});
                    payload[if new { "username" } else { "display_name" }] =
                        json!(self.name.trim());
                    if !self.password.is_empty() {
                        payload["password"] = json!(std::mem::take(&mut self.password));
                    }
                    task = Some(Request::change(
                        panel,
                        if new { Method::POST } else { Method::PATCH },
                        if new {
                            "/users".into()
                        } else {
                            format!("/users/{}", encode(&self.edit))
                        },
                        payload,
                    ));
                }
                if !new && ui.button("取消").clicked() {
                    task = Some(Request::load(panel));
                }
            }
        }
        task
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn local_overview() {
        let dir = tempfile::tempdir().unwrap();
        let client = Client::open(dir.path().to_owned()).await.unwrap();
        let Update::Management(_, me, data, _) = execute(
            &client,
            Request {
                panel: Panel::Libraries,
                change: None,
            },
        )
        .await
        .unwrap() else {
            panic!()
        };
        assert!(me.get("api_key").is_none());
        assert!(data["libraries"].is_array());
    }
}
