//! Windows 本地 SAPI 语音朗读：声音枚举、自动选择与按需加载/释放。
//! 只在主线程 STA 上按需创建 `SpVoice`，不联网、不记录正文，读完或停止即释放。

use std::time::Instant;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Media::Speech::{
    IEnumSpObjectTokens, ISpObjectToken, ISpObjectTokenCategory, ISpVoice, SpObjectTokenCategory,
    SpVoice, SPF_ASYNC, SPF_IS_NOT_XML, SPF_PURGEBEFORESPEAK, SPRS_DONE, SPVOICESTATUS,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};

const DESKTOP_VOICES: &str = "HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech\\Voices";
const ONECORE_VOICES: &str = "HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech_OneCore\\Voices";

/// 一个可用的系统朗读声音。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Voice {
    /// 声音 token 完整 id，作为 `selection.json` 的 `voice_id` 持久化。
    pub(crate) id: String,
    /// 去掉 ` Desktop` 后缀的显示名。
    pub(crate) name: String,
    /// Windows 语言 id（如 0x0804、0x0409）。
    pub(crate) lang_id: u16,
    category: &'static str,
}

impl Voice {
    pub(crate) fn language_label(&self) -> String {
        language_label(self.lang_id)
    }

    pub(crate) fn primary_language(&self) -> u16 {
        self.lang_id & 0x03ff
    }
}

/// 结果卡上可以单独朗读的词典区域。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpeechPart {
    Headword,
    Phonetic,
    Meaning,
}

/// 当前朗读对应的界面位置：整张结果卡正文，或词典的某个区域。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpeechMark {
    Result,
    Part(SpeechPart),
}

/// 语言 id → 菜单里的语言标签；未知语言给出十六进制回退。
pub(crate) fn language_label(lang_id: u16) -> String {
    match lang_id {
        0x0804 | 0x1004 => "中文（简体）".to_string(),
        0x0404 | 0x0C04 | 0x1404 => "中文（繁體）".to_string(),
        0x0409 => "English（United States）".to_string(),
        0x0809 => "English（United Kingdom）".to_string(),
        0x0C09 => "English（Australia）".to_string(),
        0x1009 => "English（Canada）".to_string(),
        other => format!("Language 0x{other:04X}"),
    }
}

/// 解析注册表 `Attributes\Language` 的十六进制字符串（如 "804"、"409"）。
pub(crate) fn parse_language(raw: &str) -> u16 {
    let trimmed = raw.trim();
    let hex = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    u16::from_str_radix(hex, 16).unwrap_or(0)
}

/// 去掉 SAPI 桌面声音自带的 ` Desktop` 后缀。
pub(crate) fn clean_voice_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 8 && trimmed[trimmed.len() - 8..].eq_ignore_ascii_case(" desktop") {
        trimmed[..trimmed.len() - 8].trim().to_string()
    } else {
        trimmed.to_string()
    }
}

/// 待读文本的语言：复用选区的 `mostly_chinese` 判定。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpeechLanguage {
    Chinese,
    English,
}

pub(crate) fn speech_language(text: &str) -> SpeechLanguage {
    if crate::core::selection::mostly_chinese(text) {
        SpeechLanguage::Chinese
    } else {
        SpeechLanguage::English
    }
}

/// 自动选出的声音，以及是否因为手动选择缺失而回退。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VoiceChoice<'a> {
    pub(crate) voice: &'a Voice,
    pub(crate) fallback: bool,
}

/// 选择声音：手动 `preferred` 存在就用它；缺失回退自动（`fallback=true`）；无声音返回 None。
#[cfg(test)]
pub(crate) fn choose_voice<'a>(
    voices: &'a [Voice],
    text: &str,
    preferred: Option<&str>,
) -> Option<VoiceChoice<'a>> {
    choose_voice_with(voices, text, preferred, None)
}

/// 同 `choose_voice`，但可强制按指定语言挑声音（音标喇叭自动选择时固定英文）。
pub(crate) fn choose_voice_with<'a>(
    voices: &'a [Voice],
    text: &str,
    preferred: Option<&str>,
    forced: Option<SpeechLanguage>,
) -> Option<VoiceChoice<'a>> {
    if voices.is_empty() {
        return None;
    }
    if let Some(id) = preferred.map(str::trim).filter(|id| !id.is_empty()) {
        if let Some(voice) = voices.iter().find(|voice| voice.id == id) {
            return Some(VoiceChoice {
                voice,
                fallback: false,
            });
        }
        return Some(VoiceChoice {
            voice: auto_voice(voices, text, forced),
            fallback: true,
        });
    }
    Some(VoiceChoice {
        voice: auto_voice(voices, text, forced),
        fallback: false,
    })
}

fn auto_voice<'a>(voices: &'a [Voice], text: &str, forced: Option<SpeechLanguage>) -> &'a Voice {
    let wanted = match forced.unwrap_or_else(|| speech_language(text)) {
        SpeechLanguage::Chinese => 0x04,
        SpeechLanguage::English => 0x09,
    };
    voices
        .iter()
        .find(|voice| voice.primary_language() == wanted)
        .unwrap_or(&voices[0])
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn take_pwstr(value: PWSTR) -> String {
    if value.0.is_null() {
        return String::new();
    }
    let text = unsafe { value.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(value.0 as *const core::ffi::c_void)) };
    text
}

unsafe fn tokens_in(category_id: &str) -> Vec<ISpObjectToken> {
    unsafe {
        let category: ISpObjectTokenCategory =
            match CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_INPROC_SERVER) {
                Ok(category) => category,
                Err(_) => return Vec::new(),
            };
        let category_wide = wide(category_id);
        if category
            .SetId(PCWSTR(category_wide.as_ptr()), false)
            .is_err()
        {
            return Vec::new();
        }
        let tokens: IEnumSpObjectTokens = match category.EnumTokens(PCWSTR::null(), PCWSTR::null())
        {
            Ok(tokens) => tokens,
            Err(_) => return Vec::new(),
        };
        let mut count = 0u32;
        if tokens.GetCount(&mut count).is_err() {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(count as usize);
        for index in 0..count {
            if let Ok(token) = tokens.Item(index) {
                out.push(token);
            }
        }
        out
    }
}

unsafe fn token_metadata(token: &ISpObjectToken) -> Option<(String, String, u16)> {
    unsafe {
        let id = take_pwstr(token.GetId().ok()?);
        let attributes = token.OpenKey(windows::core::w!("Attributes")).ok()?;
        let name = take_pwstr(attributes.GetStringValue(windows::core::w!("Name")).ok()?);
        let language = take_pwstr(
            attributes
                .GetStringValue(windows::core::w!("Language"))
                .ok()?,
        );
        if id.is_empty() || name.is_empty() {
            return None;
        }
        Some((id, clean_voice_name(&name), parse_language(&language)))
    }
}

/// 枚举可用声音：桌面 SAPI 优先，其次 OneCore；逐个用 `SetVoice` 验证，去重。
pub(crate) fn list_voices() -> Vec<Voice> {
    unsafe {
        let voice: ISpVoice = match CoCreateInstance(&SpVoice, None, CLSCTX_INPROC_SERVER) {
            Ok(voice) => voice,
            Err(_) => return Vec::new(),
        };
        let mut out: Vec<Voice> = Vec::new();
        for category in [DESKTOP_VOICES, ONECORE_VOICES] {
            for token in tokens_in(category) {
                let Some((id, name, lang_id)) = token_metadata(&token) else {
                    continue;
                };
                if out
                    .iter()
                    .any(|voice| voice.name.eq_ignore_ascii_case(&name) && voice.lang_id == lang_id)
                {
                    continue;
                }
                if voice.SetVoice(&token).is_err() {
                    continue;
                }
                out.push(Voice {
                    id,
                    name,
                    lang_id,
                    category,
                });
            }
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpeakError {
    NoVoices,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpeakInfo {
    pub(crate) voice_id: String,
    pub(crate) fallback: bool,
}

struct ActiveSpeech {
    voice_id: String,
    started: Instant,
}

/// 朗读句柄：持有一次朗读的 `ISpVoice`，停止 / 读完 / 丢弃时释放。
pub(crate) struct Speaker {
    voice: Option<ISpVoice>,
    active: Option<ActiveSpeech>,
}

impl Speaker {
    pub(crate) fn new() -> Self {
        Self {
            voice: None,
            active: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn is_speaking(&self) -> bool {
        self.active.is_some()
    }

    /// 用当前配置朗读一段文本；成功时返回实际使用的声音。
    #[cfg(test)]
    pub(crate) fn speak(
        &mut self,
        text: &str,
        preferred_voice: Option<&str>,
    ) -> Result<SpeakInfo, SpeakError> {
        self.speak_with(text, preferred_voice, None)
    }

    /// 同 `speak`，可强制自动选择所用语言（手动指定的声音仍然优先）。
    pub(crate) fn speak_with(
        &mut self,
        text: &str,
        preferred_voice: Option<&str>,
        forced_language: Option<SpeechLanguage>,
    ) -> Result<SpeakInfo, SpeakError> {
        let text = text.trim();
        self.stop();
        if text.is_empty() {
            return Err(SpeakError::Failed);
        }
        let voices = list_voices();
        if voices.is_empty() {
            return Err(SpeakError::NoVoices);
        }
        let choice = choose_voice_with(&voices, text, preferred_voice, forced_language)
            .ok_or(SpeakError::NoVoices)?;
        unsafe {
            let voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_INPROC_SERVER)
                .map_err(|_| SpeakError::Failed)?;
            let token = tokens_in(choice.voice.category)
                .into_iter()
                .find(|token| {
                    token
                        .GetId()
                        .map(|id| take_pwstr(id) == choice.voice.id)
                        .unwrap_or(false)
                })
                .ok_or(SpeakError::Failed)?;
            voice.SetVoice(&token).map_err(|_| SpeakError::Failed)?;
            let spoken = wide(text);
            let flags = (SPF_ASYNC.0 | SPF_IS_NOT_XML.0) as u32;
            voice
                .Speak(PCWSTR(spoken.as_ptr()), flags, None)
                .map_err(|_| SpeakError::Failed)?;
            self.voice = Some(voice);
        }
        self.active = Some(ActiveSpeech {
            voice_id: choice.voice.id.clone(),
            started: Instant::now(),
        });
        log::info!(
            "tts: start voice={} mode={}",
            choice.voice.id,
            if choice.fallback {
                "fallback"
            } else {
                "selected"
            }
        );
        Ok(SpeakInfo {
            voice_id: choice.voice.id.clone(),
            fallback: choice.fallback,
        })
    }

    /// 停止当前朗读并立即释放语音对象。
    pub(crate) fn stop(&mut self) {
        if let Some(voice) = self.voice.take() {
            unsafe {
                let empty = [0u16];
                let flags = (SPF_PURGEBEFORESPEAK.0 | SPF_ASYNC.0 | SPF_IS_NOT_XML.0) as u32;
                let _ = voice.Speak(PCWSTR(empty.as_ptr()), flags, None);
            }
        }
        if let Some(active) = self.active.take() {
            log::info!(
                "tts: stop voice={} duration_ms={}",
                active.voice_id,
                active.started.elapsed().as_millis()
            );
        }
    }

    /// 轮询是否读完；读完立即释放对象并记日志。返回 true 表示刚刚结束。
    pub(crate) fn poll(&mut self) -> bool {
        let Some(voice) = self.voice.as_ref() else {
            return false;
        };
        let mut status = SPVOICESTATUS::default();
        let ok = unsafe { voice.GetStatus(&mut status, std::ptr::null_mut()) }.is_ok();
        let done = !ok || (status.dwRunningState & (SPRS_DONE.0 as u32)) != 0;
        if !done {
            return false;
        }
        self.voice = None;
        if let Some(active) = self.active.take() {
            log::info!(
                "tts: done voice={} duration_ms={}",
                active.voice_id,
                active.started.elapsed().as_millis()
            );
        }
        true
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(id: &str, name: &str, lang_id: u16) -> Voice {
        Voice {
            id: id.to_string(),
            name: name.to_string(),
            lang_id,
            category: DESKTOP_VOICES,
        }
    }

    #[test]
    fn language_and_voice_names_are_human_readable() {
        assert_eq!(language_label(0x0804), "中文（简体）");
        assert_eq!(language_label(0x0404), "中文（繁體）");
        assert_eq!(language_label(0x0409), "English（United States）");
        assert_eq!(language_label(0x0809), "English（United Kingdom）");
        assert_eq!(language_label(0x0407), "Language 0x0407");
        assert_eq!(parse_language("804"), 0x0804);
        assert_eq!(parse_language("0x409"), 0x0409);
        assert_eq!(parse_language("bogus"), 0);
        assert_eq!(
            clean_voice_name("Microsoft Huihui Desktop"),
            "Microsoft Huihui"
        );
        assert_eq!(clean_voice_name("Microsoft Zira desktop"), "Microsoft Zira");
        assert_eq!(clean_voice_name("Microsoft Kangkang"), "Microsoft Kangkang");
    }

    #[test]
    fn auto_voice_follows_text_language_and_falls_back_to_first() {
        let voices = [
            voice("z", "Microsoft Zira", 0x0409),
            voice("h", "Microsoft Huihui", 0x0804),
        ];
        let zh = choose_voice(&voices, "把面板打开", None).unwrap();
        assert_eq!(zh.voice.id, "h");
        assert!(!zh.fallback);
        let en = choose_voice(&voices, "open the panel", None).unwrap();
        assert_eq!(en.voice.id, "z");
        let english_only = [voice("z", "Microsoft Zira", 0x0409)];
        let fallback_lang = choose_voice(&english_only, "中文", None).unwrap();
        assert_eq!(fallback_lang.voice.id, "z");
        assert!(!fallback_lang.fallback);
    }

    #[test]
    fn manual_voice_is_used_when_present_and_missing_voice_falls_back() {
        let voices = [
            voice("z", "Microsoft Zira", 0x0409),
            voice("h", "Microsoft Huihui", 0x0804),
        ];
        let manual_en = choose_voice(&voices, "中文", Some("z")).unwrap();
        assert_eq!(manual_en.voice.id, "z");
        assert!(!manual_en.fallback);
        let missing = choose_voice(&voices, "中文", Some("gone")).unwrap();
        assert_eq!(missing.voice.id, "h");
        assert!(missing.fallback);
        assert!(choose_voice(&[], "hi", None).is_none());
        assert_eq!(speech_language("hello"), SpeechLanguage::English);
        assert_eq!(speech_language("你好"), SpeechLanguage::Chinese);
    }

    #[test]
    fn empty_text_does_not_start_speech() {
        let mut speaker = Speaker::new();
        assert_eq!(speaker.speak("   ", None), Err(SpeakError::Failed));
        assert!(!speaker.is_speaking());
    }

    #[test]
    #[ignore]
    fn probe_system_voices() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
        }
        for voice in list_voices() {
            eprintln!(
                "voice: {} | {} | {} | {}",
                voice.id,
                voice.name,
                voice.language_label(),
                voice.category
            );
        }
    }
}
