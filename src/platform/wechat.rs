use std::{
    os::windows::io::{FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    process::Command,
};

use windows::{
    Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        System::{Registry::*, Threading::CreateMutexW},
    },
    core::{PCWSTR, w},
};

use crate::error::{Error, Result};

struct Descriptor(PSECURITY_DESCRIPTOR);

impl Descriptor {
    fn acl(&self) -> Result<*mut ACL> {
        let mut present = windows::core::BOOL(0);
        let mut defaulted = windows::core::BOOL(0);
        let mut acl = std::ptr::null_mut();
        // SAFETY: The descriptor owns a valid self-relative security descriptor until Drop.
        unsafe {
            GetSecurityDescriptorDacl(self.0, &mut present, &mut acl, &mut defaulted)?;
        }
        Ok(acl)
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: Both descriptor constructors allocate with LocalAlloc; exactly this owner frees it.
        unsafe {
            let _ = LocalFree(Some(HLOCAL(self.0.0)));
        }
    }
}

pub(crate) struct MultiInstanceGuard {
    handle: OwnedHandle,
    original: Descriptor,
}

impl MultiInstanceGuard {
    pub fn acquire() -> Result<Self> {
        Self::for_name(w!("XWeChat_App_Instance_Identity_Mutex_Name"))
    }

    fn for_name(name: PCWSTR) -> Result<Self> {
        // SAFETY: The named mutex is opened with its documented API and immediately assigned an owner.
        let raw = unsafe { CreateMutexW(None, false, name)? };
        // SAFETY: raw is a newly owned kernel handle, never an HWND.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw.0) };
        let mut original = PSECURITY_DESCRIPTOR::default();
        // SAFETY: GetSecurityInfo returns an allocated descriptor; output parameters are valid.
        unsafe {
            GetSecurityInfo(
                raw,
                SE_KERNEL_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                None,
                None,
                Some(&mut original),
            )
            .ok()?;
        }
        let original = Descriptor(original);
        let mut denied = PSECURITY_DESCRIPTOR::default();
        // SAFETY: The SDDL uses the existing implementation's mutex access mask, and the output is owned below.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                w!("D:(D;;0x001F0001;;;WD)"),
                SDDL_REVISION_1,
                &mut denied,
                None,
            )?;
        }
        let denied = Descriptor(denied);
        // SAFETY: The already granted handle retains WRITE_DAC, and the descriptor stays alive through the call.
        unsafe {
            SetSecurityInfo(
                raw,
                SE_KERNEL_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                Some(denied.acl()?),
                None,
            )
            .ok()?;
        }
        Ok(Self { handle, original })
    }
}

impl Drop for MultiInstanceGuard {
    fn drop(&mut self) {
        use std::os::windows::io::AsRawHandle;
        let result = (|| -> Result<()> {
            // SAFETY: Our retained handle has WRITE_DAC; original owns the saved descriptor.
            unsafe {
                SetSecurityInfo(
                    HANDLE(self.handle.as_raw_handle()),
                    SE_KERNEL_OBJECT,
                    DACL_SECURITY_INFORMATION,
                    None,
                    None,
                    Some(self.original.acl()?),
                    None,
                )
                .ok()?;
            }
            Ok(())
        })();
        if let Err(error) = result {
            tracing::error!(%error, "恢复微信互斥体权限失败");
        }
    }
}

pub(crate) fn discover() -> Result<PathBuf> {
    for (key, subkey) in [
        (HKEY_CURRENT_USER, w!("Software\\Tencent\\Weixin")),
        (HKEY_LOCAL_MACHINE, w!("Software\\Tencent\\Weixin")),
    ] {
        let mut buffer = [0u16; 32768];
        let mut size = std::mem::size_of_val(&buffer) as u32;
        // SAFETY: Buffer size is supplied in bytes and remains live for the registry call.
        let result = unsafe {
            RegGetValueW(
                key,
                subkey,
                w!("InstallPath"),
                RRF_RT_REG_SZ,
                None,
                Some(buffer.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        if result == ERROR_FILE_NOT_FOUND || result == ERROR_PATH_NOT_FOUND {
            continue;
        }
        result.ok()?;
        let length = buffer
            .iter()
            .position(|value| *value == 0)
            .unwrap_or(buffer.len());
        let candidate =
            PathBuf::from(String::from_utf16_lossy(&buffer[..length])).join("Weixin.exe");
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err(Error::Invalid(
        "未找到微信，请在设置中指定 Weixin.exe 或 WeChat.exe 路径".into(),
    ))
}

pub(crate) fn validate_path(path: &Path) -> Result<()> {
    if !path.is_file()
        || !path.file_name().is_some_and(|name| {
            let name = name.to_string_lossy();
            name.eq_ignore_ascii_case("Weixin.exe") || name.eq_ignore_ascii_case("WeChat.exe")
        })
    {
        return Err(Error::Invalid(
            "请选择存在的 Weixin.exe 或 WeChat.exe 文件".into(),
        ));
    }
    Ok(())
}

pub(crate) fn launch(path: PathBuf, count: u8) -> Result<u8> {
    validate_path(&path)?;
    if !(1..=9).contains(&count) {
        return Err(Error::Invalid("启动数量必须为 1～9".into()));
    }
    for index in 0..count {
        Command::new(&path).spawn().map_err(|error| {
            Error::Invalid(format!(
                "已提交 {index} 个启动请求，第 {} 个失败：{error}",
                index + 1
            ))
        })?;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::{
        Win32::System::Threading::{MUTEX_ALL_ACCESS, OpenMutexW},
        core::HSTRING,
    };

    #[test]
    fn mutex_permissions_are_restored_without_touching_wechat() {
        let name = HSTRING::from(format!(
            "Local\\WxManager.Test.{}.{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        // SAFETY: This uniquely named test mutex is independent of the real WeChat object.
        let original =
            unsafe { OwnedHandle::from_raw_handle(CreateMutexW(None, false, &name).unwrap().0) };
        {
            let _guard =
                MultiInstanceGuard::for_name(windows::core::PCWSTR(name.as_ptr())).unwrap();
            // SAFETY: Opening our own test object observes whether its temporary ACL is active.
            assert!(unsafe { OpenMutexW(MUTEX_ALL_ACCESS, false, &name) }.is_err());
        }
        // SAFETY: The original owner keeps the object alive, so success proves its ACL was restored.
        let reopened = unsafe {
            OwnedHandle::from_raw_handle(OpenMutexW(MUTEX_ALL_ACCESS, false, &name).unwrap().0)
        };
        drop(reopened);
        drop(original);
    }

    #[test]
    fn executable_validation_rejects_missing_or_wrong_files() {
        let directory = tempfile::tempdir().unwrap();
        assert!(validate_path(&directory.path().join("Weixin.exe")).is_err());
        let wrong = directory.path().join("other.exe");
        std::fs::write(&wrong, []).unwrap();
        assert!(validate_path(&wrong).is_err());
    }
}
