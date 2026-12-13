//! The plugin service owns authentication. Forms and challenges live only in
//! the open account view and must not be included in a catalog snapshot.
use super::*;
use crate::native::{connections::encode, style};
use base64::Engine;
use std::time::{Duration, Instant};

const REDIRECT: &str = "https://localhost/oauth/callback";
const METHODS: [(&str, &str); 5] = [
    ("qr_code", "扫码"),
    ("otp", "短信"),
    ("password", "密码"),
    ("oauth", "授权"),
    ("cookie", "Cookie"),
];
pub(super) fn button(row: &Value) -> &'static str {
    if row["auth"].is_object() {
        "登录"
    } else {
        "设置"
    }
}
pub(super) fn supports(row: &Value) -> bool {
    let auth = &row["auth"];
    METHODS.iter().any(|(key, _)| auth[key] == true)
        || auth["has_profile"] == true
        || auth["has_logout"] == true
        || !list(row, "settings_schema").is_empty()
}
fn web_url(raw: &str) -> bool {
    url::Url::parse(raw).is_ok_and(|u| {
        matches!(u.scheme(), "https" | "http")
            && u.has_host()
            && u.username().is_empty()
            && u.password().is_none()
    })
}
fn qr_bitmap(data: &str) -> Option<Bitmap> {
    if data.is_empty() || data.len() > 4096 {
        return None;
    }
    let code = qrcode::QrCode::new(data.as_bytes()).ok()?;
    let side = code.width();
    let scale = (600 / (side + 8)).max(1);
    let width = (side + 8) * scale;
    let mut rgba = vec![255u8; width * width * 4];
    for y in 0..side {
        for x in 0..side {
            if code[(x, y)] == qrcode::Color::Dark {
                for dy in 0..scale {
                    for dx in 0..scale {
                        let index = (((y + 4) * scale + dy) * width + (x + 4) * scale + dx) * 4;
                        rgba[index..index + 3].fill(0);
                    }
                }
            }
        }
    }
    Bitmap::from_rgba(width as u32, width as u32, rgba)
}
async fn bitmap(c: &Client, k: Kind, id: &str, raw: &str) -> Option<Bitmap> {
    let bytes = if raw.starts_with("data:image/") && raw.len() < 4 * 1024 * 1024 {
        let (_, data) = raw.split_once(";base64,")?;
        base64::engine::general_purpose::STANDARD
            .decode(data)
            .ok()?
            .into()
    } else if web_url(raw) {
        let endpoint = match k {
            Kind::Comic => "image-proxy",
            Kind::Video => "poster-proxy",
            _ => "cover-proxy",
        };
        c.get(&format!(
            "/{}/online/{endpoint}?url={}&source_id={}",
            k.as_str(),
            encode(raw),
            encode(id)
        ))
        .await
        .ok()?
    } else {
        return None;
    };
    document::decode(bytes).ok()
}
struct Reply {
    data: Value,
    challenge: Option<Bitmap>,
}
async fn request(c: &Client, k: Kind, id: &str, action: &str, body: Value) -> Result<Reply> {
    let path = format!("/plugins/{}", encode(id));
    if action == "settings" {
        let response = c
            .request(Method::PUT, &format!("{path}/settings"), Some(body))
            .await?;
        let source: Value = serde_json::from_slice(&response)?;
        return Ok(Reply {
            data: json!({"source":source,"ok":true,"message":"设置已保存"}),
            challenge: None,
        });
    }
    let data = post(c, &format!("{path}/auth"), body).await?;
    let challenge = match action {
        "qr_create" => bitmap(c, k, id, str_at(&data, "qr_image"))
            .await
            .or_else(|| qr_bitmap(str_at(&data, "qr_url"))),
        "password_captcha" => bitmap(c, k, id, str_at(&data, "captcha_image")).await,
        _ => None,
    };
    Ok(Reply { data, challenge })
}
fn callback(input: &str, expected: &str) -> Result<Value> {
    let mut code = input.trim().to_string();
    let mut state = expected.to_string();
    if let Ok(url) = url::Url::parse(&code) {
        code.clear();
        for (k, v) in url.query_pairs() {
            match k.as_ref() {
                "code" => code = v.into_owned(),
                "state" => state = v.into_owned(),
                _ => (),
            }
        }
    }
    ensure!(!code.is_empty(), "请输入授权码或完整回调地址");
    ensure!(
        expected.is_empty() || state == expected,
        "此次授权已失效，请重新授权"
    );
    Ok(json!({"action":"oauth_exchange","code":code,"state":state,"redirect_uri":REDIRECT}))
}
fn fields(ui: &mut Ui<'_>, schema: &[Value], values: &mut Value, logged_in: bool) {
    for field in schema {
        if logged_in && field["hide_when_logged_in"] == true {
            continue;
        }
        let name = str_at(field, "label");
        let ty = str_at(field, "type");
        let key = str_at(field, "key");
        if ty == "group" {
            ui.text(name).font_medium().w_fill();
            fields(ui, list(field, "items"), values, logged_in);
        } else if !key.is_empty() {
            if values[key].is_null() {
                values[key] = field["default_value"].clone();
            }
            if ty == "switch" {
                let mut on = values[key] == true;
                if style::switch(ui, name, &mut on) {
                    values[key] = json!(on);
                }
            } else {
                ui.text(name).w_fill().font_medium();
                let mut text = str_at(values, key).to_owned();
                let changed = if ty == "select" {
                    let options = list(field, "options")
                        .iter()
                        .map(|v| (str_at(v, "value").to_owned(), str_at(v, "label")))
                        .collect::<Vec<_>>();
                    ui.select(&mut text, &options)
                        .aria_label(name)
                        .w_fill()
                        .changed()
                } else {
                    let secret = ty == "password";
                    let masked = secret && text == xmedia_source::crud::MASKED_SECRET_PLACEHOLDER;
                    if masked {
                        text.clear();
                    }
                    let hint = if masked {
                        "已设置，留空保持不变"
                    } else {
                        str_at(field, "placeholder")
                    };
                    let input = ui
                        .text_input(&mut text)
                        .placeholder(hint)
                        .aria_label(name)
                        .w_fill();
                    if secret {
                        input.password().changed()
                    } else {
                        input.changed()
                    }
                };
                if changed {
                    values[key] = Value::String(text);
                }
            }
        }
        for key in ["description", "footer"] {
            let value = str_at(field, key);
            if !value.is_empty() {
                ui.text(value).muted().text_size(13).w_fill();
            }
        }
    }
}
#[derive(Default)]
pub(super) struct Account {
    id: String,
    method: &'static str,
    requested: &'static str,
    pending: Option<Pending<Reply>>,
    status: Value,
    settings: Value,
    message: String,
    error: bool,
    username: String,
    password: String,
    code: String,
    country: String,
    phone: String,
    cookie: String,
    challenge: Option<Bitmap>,
    key: String,
    next_poll: Option<Instant>,
    code_until: Option<Instant>,
    oauth: String,
    state: String,
    callback: String,
    confirm: bool,
}
impl Account {
    pub(super) fn logged_in(&self) -> Option<bool> {
        self.status["logged_in"].as_bool()
    }
    pub(super) fn invalidates_home(&self) -> bool {
        !self.error
            && (matches!(self.requested, "settings" | "login" | "logout")
                || self.requested == "qr_poll" && self.logged_in() == Some(true))
    }
    pub(super) fn login_available(&self) -> bool {
        !self.method.is_empty()
    }
    pub(super) fn open(&mut self, row: &Value, ui: &Ui<'_>, worker: &Worker, k: Kind) {
        let method = METHODS
            .iter()
            .find(|(key, _)| row["auth"][key] == true)
            .map_or("", |m| m.0);
        *self = Self {
            id: str_at(row, "id").to_string(),
            method,
            settings: row["settings_values"].clone(),
            country: "86".into(),
            ..Default::default()
        };
        if row["auth"].is_object() {
            self.send(ui, worker, k, json!({"action":"status"}));
        }
    }
    fn send(&mut self, ui: &Ui<'_>, worker: &Worker, k: Kind, body: Value) {
        if self.pending.is_some() {
            return;
        }
        let action = match str_at(&body, "action") {
            "status" => "status",
            "qr_create" => "qr_create",
            "qr_poll" => "qr_poll",
            "password_captcha" => "password_captcha",
            "otp_send" => "otp_send",
            "logout" => "logout",
            "oauth_start" => "oauth_start",
            "" => "settings",
            _ => "login",
        };
        self.requested = action;
        let id = self.id.clone();
        self.error = false;
        self.message.clear();
        if action != "qr_poll" {
            self.next_poll = None;
        }
        self.pending = Some(worker.background(ui.waker(), move |c| async move {
            request(&c, k, &id, action, body).await
        }));
    }
    pub(super) fn poll(&mut self) -> Option<Value> {
        let result = self.pending.as_ref()?.poll()?;
        self.pending = None;
        let Ok(Reply {
            mut data,
            challenge,
        }) = result
        else {
            self.error = true;
            self.message = "请求失败，请检查网络和插件配置后重试。".into();
            self.next_poll = None;
            return None;
        };
        self.error = data["ok"] != true;
        self.message = str_at(&data, "message").to_owned();
        if self.requested == "status" && !self.error {
            self.message.clear();
        }
        if self.error {
            self.next_poll = None;
            if self.message.is_empty() {
                self.message = "请求失败，请重试".into();
            }
        } else {
            if data["profile"].is_object() {
                self.status = data["profile"].take();
            }
            match self.requested {
                "status" => (),
                "logout" => {
                    self.status = json!({"logged_in":false});
                    self.confirm = false;
                    self.message = "已退出登录".into();
                }
                "settings" => self.settings = data["source"]["settings_values"].clone(),
                "qr_create" => {
                    self.key = str_at(&data, "qr_key").into();
                    self.challenge = challenge;
                    if self.challenge.is_some() && !self.key.is_empty() {
                        self.next_poll = Some(Instant::now() + Duration::from_secs(2));
                    } else if self.challenge.is_none() {
                        self.message = "无法加载二维码，请重新获取".into();
                    }
                }
                "qr_poll" => match str_at(&data, "status") {
                    "confirmed" => {
                        self.status["logged_in"] = json!(true);
                        self.challenge = None;
                        self.key.clear();
                        self.next_poll = None;
                    }
                    "scanned" | "waiting" => {
                        self.next_poll = Some(Instant::now() + Duration::from_secs(2));
                        if data["status"] == "scanned" {
                            self.message = "请在手机上确认".into();
                        }
                    }
                    _ => {
                        self.next_poll = None;
                        self.challenge = None;
                        self.message = "二维码已失效，请重新获取".into();
                    }
                },
                "password_captcha" => {
                    self.key = str_at(&data, "captcha_id").into();
                    self.challenge = challenge;
                    if self.challenge.is_none() {
                        self.message = "无法加载验证码".into();
                    }
                }
                "otp_send" => {
                    self.code_until = Some(
                        Instant::now()
                            + Duration::from_secs(
                                data["cooldown_secs"].as_u64().unwrap_or(60).min(3600),
                            ),
                    );
                    self.message = "验证码已发送".into();
                }
                "oauth_start" => {
                    let link = str_at(&data, "oauth_url");
                    if web_url(link) {
                        self.oauth = link.into();
                        self.state = str_at(&data, "oauth_state").into();
                    } else {
                        self.error = true;
                        self.message = "无效授权地址".into();
                    }
                }
                _ => {
                    self.status["logged_in"] = json!(true);
                    self.message = "登录成功".into();
                    self.challenge = None;
                    self.oauth.clear();
                    self.state.clear();
                }
            }
        }
        (data["source"]["id"] == self.id).then(|| data["source"].take())
    }
    fn form(&mut self, ui: &mut Ui<'_>, auth: &Value, open: &mut Option<String>) -> Option<Value> {
        let options = METHODS
            .iter()
            .copied()
            .filter(|(key, _)| auth[key] == true)
            .collect::<Vec<_>>();
        if options.is_empty() {
            return None;
        }
        if options.len() > 1
            && ui
                .select(&mut self.method, &options)
                .w_fill()
                .aria_label("登录方式")
                .changed()
        {
            self.next_poll = None;
            if self.requested == "qr_poll" {
                self.pending = None;
            }
            self.challenge = None;
            self.key.clear();
            self.code.clear();
            self.message.clear();
            self.password.clear();
            self.cookie.clear();
        }
        match self.method {
            "qr_code" => {
                if let Some(image) = &self.challenge {
                    let side = (ui.window_size().0 - 80.).clamp(128., 220.);
                    ui.row().w_fill().center().children(|ui| {
                        ui.image(image).size(side, side).alt("登录二维码");
                    });
                    ui.text("请使用对应应用扫码登录").muted().w_fill();
                }
                if let Some(next) = self.next_poll {
                    if Instant::now() >= next && self.pending.is_none() {
                        self.next_poll = None;
                        return Some(json!({"action":"qr_poll","key":self.key}));
                    }
                    ui.request_repaint_after(next.saturating_duration_since(Instant::now()));
                }
                if ui
                    .button(if self.challenge.is_some() {
                        "刷新二维码"
                    } else {
                        "获取二维码"
                    })
                    .w_fill()
                    .primary()
                    .clicked()
                {
                    return Some(json!({"action":"qr_create"}));
                }
            }
            "otp" => {
                ui.row().w_fill().gap(8).children(|ui| {
                    ui.text_input(&mut self.country).aria_label("区号").w(70);
                    ui.text_input(&mut self.phone)
                        .aria_label("手机号")
                        .placeholder("手机号")
                        .w_fill();
                });
                let remaining = self.code_until.map_or(0, |time| {
                    time.saturating_duration_since(Instant::now()).as_secs()
                });
                if remaining > 0 {
                    ui.request_repaint_after(Duration::from_secs(1));
                }
                let send = ui.row().w_fill().gap(8).children(|ui| {
                    ui.text_input(&mut self.code)
                        .aria_label("短信验证码")
                        .placeholder("验证码")
                        .w_fill();
                    ui.button(if remaining > 0 {
                        format!("{remaining} 秒")
                    } else {
                        "获取验证码".to_string()
                    })
                    .disabled(remaining > 0 || self.phone.trim().is_empty())
                    .clicked()
                });
                if send {
                    return Some(
                        json!({"action":"otp_send","phone":self.phone.trim(),"country_code":self.country.trim()}),
                    );
                }
                if ui
                    .button("登录")
                    .w_fill()
                    .primary()
                    .disabled(self.code.is_empty() || self.phone.is_empty())
                    .clicked()
                {
                    return Some(
                        json!({"action":"otp_verify","country_code":self.country.trim(),"phone":self.phone.trim(),"code":std::mem::take(&mut self.code)}),
                    );
                }
            }
            "password" => {
                ui.text_input(&mut self.username)
                    .w_fill()
                    .aria_label("账号")
                    .placeholder("账号");
                ui.text_input(&mut self.password)
                    .w_fill()
                    .password()
                    .revealable()
                    .aria_label("密码")
                    .placeholder("密码");
                let captcha = auth["password_captcha"] == true;
                if captcha {
                    if let Some(image) = &self.challenge {
                        ui.image(image).size(150, 54).alt("图形验证码");
                    }
                    if ui.row().w_fill().gap(8).children(|ui| {
                        ui.text_input(&mut self.code)
                            .w_fill()
                            .aria_label("图形验证码")
                            .placeholder("验证码");
                        ui.button("获取验证码").clicked()
                    }) {
                        return Some(json!({"action":"password_captcha"}));
                    }
                }
                if ui
                    .button("登录")
                    .w_fill()
                    .primary()
                    .disabled(
                        self.username.trim().is_empty()
                            || self.password.is_empty()
                            || captcha && self.code.is_empty(),
                    )
                    .clicked()
                {
                    return Some(
                        json!({"action":"password_login","username":self.username.trim(),"password":std::mem::take(&mut self.password),"captcha_id":captcha.then_some(&self.key),"captcha_code":captcha.then(||std::mem::take(&mut self.code))}),
                    );
                }
            }
            "oauth" => {
                if ui
                    .button(if self.oauth.is_empty() {
                        "获取授权链接"
                    } else {
                        "重新授权"
                    })
                    .w_fill()
                    .clicked()
                {
                    return Some(json!({"action":"oauth_start","redirect_uri":REDIRECT}));
                }
                if !self.oauth.is_empty() {
                    ui.row().w_fill().gap(6).children(|ui| {
                        if ui.button("打开浏览器").w_fill().clicked() {
                            *open = Some(self.oauth.clone());
                        }
                        if ui.button("复制链接").clicked() {
                            ui.copy_text(&self.oauth);
                        }
                    });
                    ui.text_input(&mut self.callback)
                        .password()
                        .aria_label("授权回调")
                        .placeholder("回调地址或授权码")
                        .w_fill();
                    if ui.button("完成授权").primary().w_fill().clicked() {
                        match callback(&std::mem::take(&mut self.callback), &self.state) {
                            Ok(body) => return Some(body),
                            Err(e) => {
                                self.message = e.to_string();
                                self.error = true;
                            }
                        }
                    }
                }
            }
            "cookie" => {
                let hint = str_at(auth, "cookie_hint");
                if !hint.is_empty() {
                    ui.text(hint).text_size(13).muted().w_fill();
                }
                ui.text_input(&mut self.cookie)
                    .aria_label("Cookie")
                    .password()
                    .placeholder("Cookie")
                    .w_fill();
                if ui
                    .button("登录")
                    .w_fill()
                    .primary()
                    .disabled(self.cookie.trim().is_empty())
                    .clicked()
                {
                    return Some(
                        json!({"action":"cookie_login","cookie":std::mem::take(&mut self.cookie)}),
                    );
                }
            }
            _ => (),
        }
        None
    }
    pub(super) fn show(
        &mut self,
        ui: &mut Ui<'_>,
        row: &Value,
        k: Kind,
        worker: &Worker,
        open: &mut Option<String>,
    ) {
        let t = ui.theme();
        let auth = &row["auth"];
        let logged = self.status["logged_in"] == true;
        let mut request = None;
        ui.row().w_fill().items_center().gap(10).children(|ui| {
            ui.icon(if logged { Icon::UserCheck } else { Icon::User })
                .size(24)
                .text_color(t.accent);
            ui.column().w_fill().gap(4).children(|ui| {
                ui.text(title(row)).font_medium().w_fill().truncate();
                if auth.is_object() {
                    let nickname = str_at(&self.status, "nickname");
                    let label = if logged {
                        if nickname.is_empty() {
                            "已登录"
                        } else {
                            nickname
                        }
                    } else if self.status.is_null() {
                        "登录状态未知"
                    } else {
                        "未登录"
                    };
                    let vip = str_at(&self.status, "vip_label");
                    ui.text(format!("{label} {vip}"))
                        .muted()
                        .w_fill()
                        .truncate();
                }
            });
            if self.pending.is_some() && self.requested != "qr_poll" {
                ui.spinner();
            } else if auth.is_object()
                && ui
                    .button("刷新状态")
                    .icon(Icon::Refresh)
                    .icon_only()
                    .tooltip("刷新状态")
                    .large()
                    .ghost()
                    .clicked()
            {
                request = Some(json!({"action":"status"}));
            }
        });
        if !self.message.is_empty() {
            ui.text(&self.message)
                .text_color(if self.error {
                    t.danger
                } else {
                    t.muted_foreground
                })
                .w_fill()
                .line_clamp(3);
        }
        ui.column()
            .w_fill()
            .gap(10)
            .disabled(self.pending.is_some() && self.requested != "qr_poll")
            .children(|ui| {
                if logged {
                    let id = str_at(&self.status, "user_id");
                    if !id.is_empty() {
                        ui.text(format!("用户 ID  {id}")).muted().w_fill();
                    }
                    if self.confirm {
                        ui.text("退出当前插件账号？");
                        ui.row().w_fill().gap(8).children(|ui| {
                            if ui.button("取消").w_fill().clicked() {
                                self.confirm = false;
                            }
                            if ui.button("退出").w_fill().clicked() {
                                request = Some(json!({"action":"logout"}));
                            }
                        });
                    } else if ui.button("退出登录").w_fill().icon(Icon::LogOut).clicked() {
                        self.confirm = true;
                    }
                } else if auth.is_object() {
                    let hint = str_at(auth, "description");
                    if !hint.is_empty() {
                        ui.text(hint).muted().text_size(13).w_fill();
                    }
                    if let Some(body) = self.form(ui, auth, open) {
                        request = Some(body);
                    }
                }
                let schema = list(row, "settings_schema");
                if !schema.is_empty() {
                    ui.text("插件设置").text_color(t.accent).font_medium();
                    fields(ui, schema, &mut self.settings, logged);
                    if ui.button("保存设置").w_fill().clicked() {
                        request = Some(json!({"values":self.settings}));
                    }
                }
            });
        if let Some(body) = request {
            ui.clear_focus();
            self.send(ui, worker, k, body);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn callback_checks_state_and_qr_images_are_generated_locally() {
        let body = callback("https://localhost/oauth/callback?code=abc&state=xyz", "xyz").unwrap();
        assert_eq!(body["code"], "abc");
        assert!(callback("https://localhost/?code=abc&state=other", "xyz").is_err());
        assert!(callback("", "xyz").is_err());
        assert!(qr_bitmap("https://example.org/demo").is_some());
        assert!(!web_url("file:///tmp/example"));
        assert!(web_url("https://example.org/login"));
    }
    #[tokio::test]
    async fn plugin_account_status_settings_and_logout_use_service() {
        let tmp = tempfile::tempdir().unwrap();
        let c = Client::open(tmp.path().to_owned()).await.unwrap();
        let code = r#"export default definePlugin({
            id:'test-account',name:'Demo',domain:'book',version:'1.0.0',baseUrl:'https://example.org',
            settings:[{type:'switch',key:'short',label:'精简',default:false}],
            auth:{password:{login(ctx){ctx.storage.set('active','yes');return {ok:true,profile:{loggedIn:true,nickname:'Demo'}}}},
            getProfile(ctx){return {loggedIn:ctx.storage.get('active')==='yes',nickname:'Demo'}},
            logout(ctx){ctx.storage.clear();return {ok:true}}},
            async search(){return []},async getBookInfo(){return {}},async getToc(){return []},async getChapterContent(){return 'Text'}
        });"#;
        let result = post(
            &c,
            "/plugins/import?domain=book",
            json!({"domain":"book","content":code}),
        )
        .await
        .unwrap();
        let row = &result["sources"][0];
        assert!(supports(row));
        let id = row["id"].as_str().unwrap();
        let call = |action, body| request(&c, Kind::Book, id, action, body);
        let status = call("status", json!({"action":"status"})).await.unwrap();
        assert_eq!(status.data["profile"]["logged_in"], false);
        let login = call(
            "login",
            json!({"action":"password_login","username":"demo","password":"demo"}),
        )
        .await
        .unwrap();
        assert_eq!(login.data["ok"], true);
        assert_eq!(
            call("status", json!({"action":"status"}))
                .await
                .unwrap()
                .data["profile"]["logged_in"],
            true
        );
        let settings = call("settings", json!({"values":{"short":true}}))
            .await
            .unwrap();
        assert_eq!(settings.data["source"]["settings_values"]["short"], true);
        call("logout", json!({"action":"logout"})).await.unwrap();
        assert_eq!(
            call("status", json!({"action":"status"}))
                .await
                .unwrap()
                .data["profile"]["logged_in"],
            false
        );
    }
}
