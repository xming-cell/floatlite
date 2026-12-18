//! Windows 凭据管理器读写。密钥只保存在这里，绝不写入配置、历史或日志。
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Security::Credentials::{
    CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_FLAGS,
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
};

use crate::platform::win::wide;

pub(crate) const TARGET: &str = "FloatLite/AI-API-Key";
const MAX_KEY_BYTES: usize = 4096;
const HRESULT_NOT_FOUND: i32 = 0x8007_0490u32 as i32;

pub(crate) fn validate_key(key: &str) -> Result<String, String> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return Err("请填写密钥".to_string());
    }
    if trimmed.len() > MAX_KEY_BYTES {
        return Err("密钥过长".to_string());
    }
    if !trimmed.bytes().all(|byte| (0x21..=0x7e).contains(&byte)) {
        return Err("密钥只能包含可见 ASCII 字符，不能包含空格或控制字符".to_string());
    }
    Ok(trimmed.to_string())
}

pub(crate) fn set(key: &str) -> Result<(), String> {
    let key = validate_key(key)?;
    let mut target = wide(TARGET);
    let mut blob = key.as_bytes().to_vec();
    let credential = CREDENTIALW {
        Flags: CRED_FLAGS(0),
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        Comment: PWSTR::null(),
        LastWritten: Default::default(),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        AttributeCount: 0,
        Attributes: std::ptr::null_mut(),
        TargetAlias: PWSTR::null(),
        UserName: PWSTR::null(),
    };
    let result = unsafe { CredWriteW(&credential, 0) };
    blob.fill(0);
    result.map_err(|err| format!("写入 Windows 凭据管理器失败（{}）", err.code().0))
}

pub(crate) fn get() -> Result<Option<String>, String> {
    let target = wide(TARGET);
    let mut raw: *mut CREDENTIALW = std::ptr::null_mut();
    let result = unsafe { CredReadW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None, &mut raw) };
    if let Err(err) = result {
        if err.code().0 == HRESULT_NOT_FOUND {
            return Ok(None);
        }
        return Err(format!("读取 Windows 凭据管理器失败（{}）", err.code().0));
    }
    if raw.is_null() {
        return Ok(None);
    }
    let extracted = (|| {
        let credential = unsafe { &*raw };
        let size = credential.CredentialBlobSize as usize;
        if size > MAX_KEY_BYTES {
            return Err("已保存的密钥过长，请重新设置".to_string());
        }
        let blob = if size == 0 || credential.CredentialBlob.is_null() {
            Vec::new()
        } else {
            unsafe { std::slice::from_raw_parts(credential.CredentialBlob, size).to_vec() }
        };
        let stored = String::from_utf8(blob)
            .map_err(|_| "已保存的密钥不是有效的文本，请重新设置".to_string())?;
        validate_key(&stored).map(Some)
    })();
    unsafe { CredFree(raw as *const std::ffi::c_void) };
    extracted
}

pub(crate) fn delete() -> Result<bool, String> {
    let target = wide(TARGET);
    let result = unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None) };
    match result {
        Ok(()) => Ok(true),
        Err(err) if err.code().0 == HRESULT_NOT_FOUND => Ok(false),
        Err(err) => Err(format!("删除 Windows 凭据失败（{}）", err.code().0)),
    }
}

pub(crate) fn status() -> Result<bool, String> {
    get().map(|key| key.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_visible_ascii_and_trims_outer_spaces() {
        let key = validate_key("  sk-abc_123  ").unwrap();
        assert_eq!(key, "sk-abc_123");
    }

    #[test]
    fn rejects_empty_long_or_illegal_keys_without_echoing_them() {
        assert!(validate_key("   ").is_err());
        assert!(validate_key(&"x".repeat(MAX_KEY_BYTES + 1)).is_err());
        let error = validate_key("sk-secret\nInjected: 1").unwrap_err();
        assert!(!error.contains("sk-secret"));
        assert!(validate_key("sk secret").is_err());
    }
}
