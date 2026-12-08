use crate::error::{Error, Result};
use std::{
    mem::size_of,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::{COLOR_WINDOW, GetSysColor},
        System::Registry::*,
        UI::{
            HiDpi::{GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi},
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, w},
};

pub(super) const WM_TRAY: u32 = WM_APP + 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TrayAction {
    Restore,
    Exit,
}

pub(super) struct TrayIcon {
    data: NOTIFYICONDATAW,
    path: PathBuf,
    style: (bool, i32),
    pub taskbar_created: u32,
}

fn icon_style() -> (bool, i32) {
    let mut light = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: The DWORD buffer matches its declared size; remaining calls only query system state.
    unsafe {
        // The taskbar follows Windows mode, which can differ from the app's own theme.
        let result = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut light as *mut u32).cast()),
            Some(&mut size),
        );
        let light = if super::window::appearance().high_contrast {
            let background = GetSysColor(COLOR_WINDOW);
            (background & 255) + ((background >> 8) & 255) + ((background >> 16) & 255) > 3 * 127
        } else {
            result == ERROR_SUCCESS && size == size_of::<u32>() as u32 && light != 0
        };
        let dpi = FindWindowW(w!("Shell_TrayWnd"), None)
            .map(|taskbar| GetDpiForWindow(taskbar))
            .unwrap_or_else(|_| GetDpiForSystem());
        (
            light,
            GetSystemMetricsForDpi(SM_CXSMICON, dpi.max(96)).max(24),
        )
    }
}

pub(crate) fn application_icon(path: &Path) -> PathBuf {
    if icon_style().0 {
        path.with_file_name("tray-message.ico")
    } else {
        path.with_file_name("tray-message.white.ico")
    }
}

fn load_icon(path: &Path, (light, size): (bool, i32)) -> Result<HICON> {
    let path = if light {
        path.to_owned()
    } else {
        path.with_extension("white.ico")
    };
    // SAFETY: LoadImage creates an owned, non-shared HICON from the requested small-icon frame.
    unsafe {
        Ok(HICON(
            LoadImageW(
                None,
                &HSTRING::from(path.as_os_str()),
                IMAGE_ICON,
                size,
                size,
                LR_LOADFROMFILE,
            )?
            .0,
        ))
    }
}

impl TrayIcon {
    pub fn new(root: HWND, path: &Path) -> Result<Self> {
        let style = icon_style();
        let icon = load_icon(path, style)?;
        let mut tray = Self {
            path: path.into(),
            style,
            data: NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: root,
                uID: 1,
                uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
                uCallbackMessage: WM_TRAY,
                hIcon: icon,
                ..Default::default()
            },
            // SAFETY: A fixed, terminated string is passed to the system message registry.
            taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
        };
        if tray.taskbar_created == 0 {
            return Err(windows::core::Error::from_thread().into());
        }
        for (slot, value) in tray.data.szTip.iter_mut().zip("微信管理器".encode_utf16()) {
            *slot = value;
        }
        tray.recover()?;
        Ok(tray)
    }

    pub fn refresh(&mut self) -> Result<()> {
        self.set_style(icon_style())
    }

    fn set_style(&mut self, style: (bool, i32)) -> Result<()> {
        if self.style == style {
            return Ok(());
        }
        let icon = load_icon(&self.path, style)?;
        let mut data = self.data;
        data.hIcon = icon;
        data.uFlags = NIF_ICON;
        // SAFETY: Both handles are owned; keep the old icon until Shell accepts the replacement.
        unsafe {
            if !Shell_NotifyIconW(NIM_MODIFY, &data).as_bool() {
                let _ = DestroyIcon(icon);
                return Err(Error::Invalid("无法更新托盘图标，窗口将恢复显示".into()));
            }
            let _ = DestroyIcon(self.data.hIcon);
        }
        self.data.hIcon = icon;
        self.style = style;
        Ok(())
    }

    pub fn recover(&mut self) -> Result<()> {
        // SAFETY: The sized structure and owned icon remain valid through both Shell calls.
        unsafe {
            if !Shell_NotifyIconW(NIM_ADD, &self.data).as_bool() {
                return Err(Error::Invalid("无法创建托盘图标，窗口将保持可见".into()));
            }
            self.data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            if !Shell_NotifyIconW(NIM_SETVERSION, &self.data).as_bool() {
                return Err(Error::Invalid("无法初始化托盘交互，窗口将保持可见".into()));
            }
        }
        Ok(())
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        // SAFETY: This value owns its Shell entry and its non-shared HICON.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data);
            let _ = DestroyIcon(self.data.hIcon);
        }
    }
}

struct TrayMenu(HMENU);
impl Drop for TrayMenu {
    fn drop(&mut self) {
        // SAFETY: The popup menu is created and owned by this value on the UI thread.
        unsafe {
            let _ = DestroyMenu(self.0);
        }
    }
}

pub(super) fn action(root: HWND, event: LPARAM, position: WPARAM) -> Result<Option<TrayAction>> {
    match event.0 as u32 & 0xffff {
        NIN_SELECT | 0x401 => Ok(Some(TrayAction::Restore)), // NIN_KEYSELECT
        WM_CONTEXTMENU => {
            tracing::debug!("打开托盘菜单");
            // SAFETY: The menu and owner stay live during this synchronous UI-thread menu loop.
            unsafe {
                let menu = TrayMenu(CreatePopupMenu()?);
                AppendMenuW(menu.0, MF_STRING, 1, w!("显示主窗口"))?;
                AppendMenuW(menu.0, MF_SEPARATOR, 0, None)?;
                AppendMenuW(menu.0, MF_STRING, 2, w!("退出应用"))?;
                let _ = SetForegroundWindow(root);
                let command = TrackPopupMenu(
                    menu.0,
                    TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                    i32::from(position.0 as i16),
                    i32::from((position.0 >> 16) as i16),
                    None,
                    root,
                    None,
                )
                .0;
                tracing::debug!(command, "托盘菜单结束");
                PostMessageW(Some(root), WM_NULL, WPARAM(0), LPARAM(0))?;
                Ok(match command {
                    1 => Some(TrayAction::Restore),
                    2 => Some(TrayAction::Exit),
                    _ => None,
                })
            }
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW};

    #[test]
    fn monochrome_frames_switch_and_failed_updates_keep_the_previous_icon() {
        struct Owner(HWND);
        impl Drop for Owner {
            fn drop(&mut self) {
                // SAFETY: This hidden STATIC window belongs to the current test thread.
                unsafe {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
        // SAFETY: Create a hidden window owned by this test, without changing system settings.
        let owner = Owner(unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("tray test"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                100,
                100,
                None,
                None,
                None,
                None,
            )
            .unwrap()
        });
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/tray-message.ico");
        let mut tray = TrayIcon::new(owner.0, &path).unwrap();
        for light in [false, true] {
            for size in [16, 20, 24, 32, 40, 48, 64] {
                tray.set_style((light, size)).unwrap();
                let mut info = ICONINFO::default();
                let mut bitmap = BITMAP::default();
                // SAFETY: GetIconInfo copies bitmap handles; release both after querying their dimensions.
                let copied = unsafe {
                    GetIconInfo(tray.data.hIcon, &mut info).unwrap();
                    let copied = GetObjectW(
                        info.hbmColor.into(),
                        size_of::<BITMAP>() as i32,
                        Some((&mut bitmap as *mut BITMAP).cast()),
                    );
                    let _ = DeleteObject(info.hbmColor.into());
                    let _ = DeleteObject(info.hbmMask.into());
                    copied
                };
                assert_eq!(copied, size_of::<BITMAP>() as i32);
                assert_eq!((bitmap.bmWidth, bitmap.bmHeight), (size, size));
            }
        }
        let previous = tray.data.hIcon;
        let temporary = tempfile::tempdir().unwrap();
        tray.path = temporary.path().join("missing.ico");
        assert!(tray.set_style((false, 16)).is_err());
        assert_eq!(tray.data.hIcon, previous);
        tray.path = path;
        // SAFETY: Remove only this test's Shell entry to exercise failed modification and recovery.
        unsafe {
            assert!(Shell_NotifyIconW(NIM_DELETE, &tray.data).as_bool());
        }
        assert!(tray.set_style((false, 16)).is_err());
        assert_eq!(tray.data.hIcon, previous);
        tray.recover().unwrap();
        tray.refresh().unwrap();
        assert_eq!(tray.style, icon_style());
    }
}
