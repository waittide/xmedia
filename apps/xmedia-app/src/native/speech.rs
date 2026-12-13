//! Speech is always delegated to the local operating system. Text is passed as
//! data, never interpolated into a command or script.
use super::{Page, document::Block};

#[derive(Default)]
pub struct Speech {
    #[cfg(target_os = "android")]
    app: Option<cpui::AndroidApp>,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    child: Option<std::process::Child>,
    pub active: bool,
}
impl Speech {
    #[cfg(target_os = "android")]
    pub fn attach(&mut self, android: &cpui::AndroidApp) {
        if self.app.is_none() {
            self.app = Some(android.clone());
        }
    }
    pub fn read(&mut self, page: &Page, rate: f32) -> anyhow::Result<()> {
        self.stop();
        let text = match page {
            Page::Text(text) => text.clone(),
            Page::Document(parts) => parts
                .iter()
                .filter_map(|block| match block {
                    Block::Text(t) | Block::Quote(t) | Block::Heading(t) => Some(t.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        };
        anyhow::ensure!(!text.trim().is_empty(), "本页没有可朗读的文字");
        self.speak(&text, rate)?;
        self.active = true;
        Ok(())
    }
    pub fn stop(&mut self) {
        if !self.active {
            return;
        }
        #[cfg(any(target_os = "android", target_os = "ios"))]
        let _ = self.speak("", 1.);
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.active = false;
    }
    #[cfg(target_os = "android")]
    fn speak(&mut self, text: &str, rate: f32) -> anyhow::Result<()> {
        use jni::objects::{JObject, JValue};
        let app = self
            .app
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Android 朗读服务未就绪"))?;
        // Both pointers are borrowed for the lifetime of AndroidApp.
        let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
        let mut env = vm.attach_current_thread()?;
        let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
        let data = env.new_string(text)?;
        let data = env.auto_local(data);
        env.call_method(
            &activity,
            "speak",
            "(Ljava/lang/String;F)V",
            &[JValue::Object(&data), JValue::Float(rate)],
        )?;
        Ok(())
    }
    #[cfg(target_os = "ios")]
    fn speak(&mut self, text: &str, rate: f32) -> anyhow::Result<()> {
        unsafe extern "C" {
            fn xmedia_speak(text: *const std::ffi::c_char, rate: f32);
        }
        let text = std::ffi::CString::new(text)?;
        // UIKit copies the text synchronously on its main thread.
        unsafe { xmedia_speak(text.as_ptr(), rate) };
        Ok(())
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn speak(&mut self, text: &str, rate: f32) -> anyhow::Result<()> {
        use anyhow::Context;
        use std::{
            io::Write,
            process::{Command, Stdio},
        };
        let speed = ((rate * 175.) as u32).to_string();
        #[cfg(target_os = "macos")]
        let mut cmd = {
            let mut cmd = Command::new("say");
            cmd.args(["-r", &speed]);
            cmd
        };
        #[cfg(windows)]
        let mut cmd = {
            use std::os::windows::process::CommandExt;
            let mut cmd = Command::new("powershell.exe");
            cmd.creation_flags(0x08000000)
                .env("XMEDIA_SPEECH_WPM", &speed)
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    r#"Add-Type -AssemblyName System.Speech
[Console]::InputEncoding=[System.Text.Encoding]::UTF8
$voice=New-Object System.Speech.Synthesis.SpeechSynthesizer
$voice.Rate=[Math]::Min(10, [Math]::Max(-10, [int](([double]$env:XMEDIA_SPEECH_WPM-175)/18)))
$voice.Speak([Console]::In.ReadToEnd())"#,
                ]);
            cmd
        };
        #[cfg(not(any(windows, target_os = "macos")))]
        let mut cmd = {
            let mut cmd = Command::new("espeak-ng");
            let lang = if text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)) {
                "cmn"
            } else {
                "en"
            };
            cmd.args(["--stdin", "-s", &speed, "-v", lang]);
            cmd
        };
        let mut child = cmd
            .stdin(Stdio::piped())
            .spawn()
            .context("无法启动系统语音引擎，Linux 需要 espeak-ng")?;
        let mut input = child.stdin.take().context("语音输入不可用")?;
        let text = text.as_bytes().to_vec();
        std::thread::spawn(move || {
            let _ = input.write_all(&text);
        });
        self.child = Some(child);
        Ok(())
    }
}
impl Drop for Speech {
    fn drop(&mut self) {
        self.stop();
    }
}
