use std::{
    cell::{Cell, RefCell},
    ffi::OsString,
    mem::size_of,
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::PathBuf,
    rc::{Rc, Weak},
    sync::atomic::{AtomicUsize, Ordering},
};

use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::{
            ClientToScreen, CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject,
            GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, RGN_DIFF,
            SetWindowRgn,
        },
        System::{LibraryLoader::*, Registry::*, Threading::*},
        UI::{
            Accessibility::{
                HCF_HIGHCONTRASTON, HIGHCONTRASTW, HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent,
            },
            Controls::Dialogs::{
                CommDlgExtendedError, GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST,
                OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
            },
            HiDpi::{
                AreDpiAwarenessContextsEqual, GetDpiForSystem, GetDpiForWindow,
                GetWindowDpiAwarenessContext,
            },
            Input::KeyboardAndMouse::{
                GetCapture, GetFocus, ReleaseCapture, SetCapture, SetFocus, VK_ESCAPE,
            },
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass, ShellExecuteW},
            WindowsAndMessaging::*,
        },
    },
    core::{BOOL, HSTRING, PCWSTR, PWSTR, s, w},
};

use super::geometry_protocol as geometry;
use super::tray::{self, TrayIcon};
pub(crate) use super::tray::{TrayAction, application_icon};
use crate::error::{Error, Result};

static NEXT_TOKEN: AtomicUsize = AtomicUsize::new(1);
const WM_FOCUS_SELECTED: u32 = WM_APP + 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Appearance {
    pub dark: bool,
    pub high_contrast: bool,
    pub animations: bool,
}

pub(crate) fn appearance() -> Appearance {
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let mut light = 1u32;
    let mut size = size_of::<u32>() as u32;
    let mut animations = BOOL(0);
    // SAFETY: Each output buffer is initialized with the type and size required by its query.
    let (contrast_result, theme_result, animation_result) = unsafe {
        (
            SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                contrast.cbSize,
                Some((&mut contrast as *mut HIGHCONTRASTW).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            ),
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                w!("AppsUseLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some((&mut light as *mut u32).cast()),
                Some(&mut size),
            ),
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some((&mut animations as *mut BOOL).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            ),
        )
    };
    Appearance {
        animations: animation_result.is_ok() && animations.as_bool(),
        dark: theme_result == ERROR_SUCCESS && size == size_of::<u32>() as u32 && light == 0,
        // Keep native brushes if either system appearance query is unavailable.
        high_contrast: contrast_result.is_err()
            || theme_result != ERROR_SUCCESS
            || size != size_of::<u32>() as u32
            || contrast.dwFlags.contains(HCF_HIGHCONTRASTON),
    }
}

fn titlebar_height(dpi: u32) -> i32 {
    // shortcut: 微信 4.2 实测标题栏高 32 DIP，支持其他标题栏布局时重新测量。
    (32.0 * f64::from(dpi) / 96.0).round() as i32
}

fn edge_crop(dpi: u32) -> i32 {
    // shortcut: 按用户反馈，微信 4.2.1.11 左右及底部各裁 10 DIP，其他版本需实机校准。
    (10.0 * f64::from(dpi) / 96.0).round() as i32
}

struct GeometryGuard {
    module: HMODULE,
    hook: Option<HHOOK>,
}

impl GeometryGuard {
    fn install(hwnd: HWND) -> Result<Self> {
        let executable = std::env::current_exe()?;
        let mut path = executable.with_file_name("wx_manager_geometry.dll");
        if !path.exists() && executable.parent().is_some_and(|p| p.ends_with("deps")) {
            path = executable
                .parent()
                .and_then(|p| p.parent())
                .unwrap()
                .join("wx_manager_geometry.dll");
        }
        // SAFETY: Load only the adjacent built DLL and call its declared HOOKPROC export.
        unsafe {
            let module = LoadLibraryExW(
                &HSTRING::from(path.as_os_str()),
                None,
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )?;
            let mut guard = Self { module, hook: None };
            let proc = GetProcAddress(module, s!("geometry_hook"))
                .ok_or_else(|| Error::Invalid("嵌入尺寸保护组件缺少入口".into()))?;
            let callback = std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT,
            >(proc);
            guard.hook = Some(SetWindowsHookExW(
                WH_CALLWNDPROC,
                Some(callback),
                Some(HINSTANCE(module.0)),
                GetWindowThreadProcessId(hwnd, None),
            )?);
            let message = RegisterWindowMessageW(PCWSTR(geometry::INSTALL.as_ptr()));
            if message == 0
                || SendMessageTimeoutW(
                    hwnd,
                    message,
                    WPARAM(0),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG | SMTO_BLOCK,
                    1000,
                    None,
                )
                .0 == 0
                || GetPropW(hwnd, PCWSTR(geometry::READY.as_ptr()))
                    != GetPropW(hwnd, PCWSTR(geometry::COOKIE.as_ptr()))
            {
                return Err(Error::Invalid(
                    "无法在目标线程启用尺寸保护，已取消嵌入".into(),
                ));
            }
            Ok(guard)
        }
    }
}

impl Drop for GeometryGuard {
    fn drop(&mut self) {
        // SAFETY: This object owns the local hook and library reference; target callbacks pin their module.
        unsafe {
            if let Some(hook) = self.hook
                && let Err(error) = UnhookWindowsHookEx(hook)
            {
                tracing::warn!(%error, "无法卸载尺寸保护钩子");
                return;
            }
            if let Err(error) = FreeLibrary(self.module) {
                tracing::warn!(%error, "无法释放尺寸保护组件");
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WindowInfo {
    // A scalar can cross the worker boundary; its identity is checked again before use.
    handle: usize,
    pub pid: u32,
    created: u64,
    pub title: String,
    pub executable: PathBuf,
}

impl WindowInfo {
    pub(super) fn hwnd(&self) -> HWND {
        HWND(self.handle as *mut _)
    }

    fn valid(&self) -> bool {
        inspect(self.hwnd())
            .is_ok_and(|current| current.pid == self.pid && current.created == self.created)
    }

    pub fn is_wechat(&self, configured: Option<&std::path::Path>) -> bool {
        let known_name = self.executable.file_name().is_some_and(|name| {
            name.to_string_lossy().eq_ignore_ascii_case("Weixin.exe")
                || name.to_string_lossy().eq_ignore_ascii_case("WeChat.exe")
        });
        known_name
            && configured.is_none_or(|path| {
                path.to_string_lossy()
                    .eq_ignore_ascii_case(&self.executable.to_string_lossy())
            })
    }
}

fn process_created(process: HANDLE) -> Result<u64> {
    let (mut created, mut exited, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: The caller retains the process handle, and all output buffers are initialized.
    unsafe {
        GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user)?;
    }
    Ok((u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
}

fn inspect(hwnd: HWND) -> Result<WindowInfo> {
    // SAFETY: All output buffers are live for their calls; OwnedHandle closes only our process handle.
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return Err(Error::Invalid("目标窗口已经失效".into()));
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let raw = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)?;
        let process = OwnedHandle::from_raw_handle(raw.0);
        let handle = HANDLE(process.as_raw_handle());
        let created = process_created(handle)?;
        let mut path = vec![0u16; 32768];
        let mut length = path.len() as u32;
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )?;
        let mut title = [0u16; 512];
        let title_length = GetWindowTextW(hwnd, &mut title) as usize;
        Ok(WindowInfo {
            handle: hwnd.0 as usize,
            pid,
            created,
            title: String::from_utf16_lossy(&title[..title_length]),
            executable: PathBuf::from(OsString::from_wide(&path[..length as usize])),
        })
    }
}

pub(crate) fn enumerate(configured: Option<&std::path::Path>) -> Result<Vec<WindowInfo>> {
    unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
        // SAFETY: EnumWindows invokes this synchronously with a unique pointer to our Vec.
        unsafe {
            if IsWindowVisible(hwnd).as_bool()
                && GetWindow(hwnd, GW_OWNER).is_err()
                && let Ok(info) = inspect(hwnd)
            {
                let items = &mut *(data.0 as *mut Vec<WindowInfo>);
                items.push(info);
            }
        }
        BOOL(1)
    }
    let mut windows = Vec::<WindowInfo>::new();
    // SAFETY: The Vec outlives every synchronous callback and is not otherwise borrowed there.
    unsafe {
        EnumWindows(Some(collect), LPARAM(&mut windows as *mut _ as isize))?;
    }
    windows.retain(|info| info.is_wechat(configured));
    windows.sort_by_key(|info| (info.pid, info.handle));
    Ok(windows)
}

fn at_point(point: POINT, configured: Option<&std::path::Path>) -> Result<WindowInfo> {
    // SAFETY: POINT is initialized, and inspect validates the borrowed target before returning it.
    let info = unsafe { inspect(GetAncestor(WindowFromPoint(point), GA_ROOT))? };
    if !info.is_wechat(configured) {
        return Err(Error::Invalid("准星位置不是允许管理的微信窗口".into()));
    }
    Ok(info)
}

fn set_long(hwnd: HWND, index: WINDOW_LONG_PTR_INDEX, value: isize) -> Result<()> {
    // SAFETY: Callers validate the window and index. Zero is a valid previous value.
    unsafe {
        SetLastError(ERROR_SUCCESS);
        if SetWindowLongPtrW(hwnd, index, value) == 0 {
            GetLastError().ok().map_err(|source| Error::WindowsCall {
                operation: match index {
                    GWL_STYLE => "SetWindowLongPtrW(style)",
                    GWL_EXSTYLE => "SetWindowLongPtrW(ex_style)",
                    _ => "SetWindowLongPtrW(owner)",
                },
                source,
            })?;
        }
    }
    Ok(())
}

fn set_parent(hwnd: HWND, parent: Option<HWND>) -> Result<()> {
    // SAFETY: Both handles are borrowed live windows. A null previous parent is successful when LastError is zero.
    unsafe {
        SetLastError(ERROR_SUCCESS);
        if let Err(error) = SetParent(hwnd, parent)
            && GetLastError() != ERROR_SUCCESS
        {
            return Err(Error::WindowsCall {
                operation: "SetParent",
                source: error,
            });
        }
    }
    Ok(())
}

struct Binding {
    info: WindowInfo,
    process: OwnedHandle,
    style: isize,
    ex_style: isize,
    owner: Option<HWND>,
    placement: WINDOWPLACEMENT,
    marker: HSTRING,
    token: usize,
    restoring: bool,
    geometry: Option<GeometryGuard>,
}

impl Binding {
    fn capture(info: WindowInfo, parent: HWND) -> Result<Self> {
        let hwnd = info.hwnd();
        // SAFETY: We own the returned process handle and verify identity before changing the window.
        let binding = unsafe {
            let raw = OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                false,
                info.pid,
            )?;
            let process = OwnedHandle::from_raw_handle(raw.0);
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid != info.pid || process_created(HANDLE(process.as_raw_handle()))? != info.created
            {
                return Err(Error::Invalid("窗口已退出，请刷新后重试".into()));
            }
            if !AreDpiAwarenessContextsEqual(
                GetWindowDpiAwarenessContext(hwnd),
                GetWindowDpiAwarenessContext(parent),
            )
            .as_bool()
            {
                return Err(Error::Invalid(
                    "目标窗口的 DPI 模式与管理器不同，已取消嵌入以保护目标进程的缩放设置".into(),
                ));
            }
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            if style as u32 & WS_CHILD.0 != 0 {
                return Err(Error::Invalid("目标已经是子窗口，不能重复嵌入".into()));
            }
            let mut placement = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            GetWindowPlacement(hwnd, &mut placement)?;
            Self {
                info,
                process,
                style,
                ex_style: GetWindowLongPtrW(hwnd, GWL_EXSTYLE),
                owner: GetWindow(hwnd, GW_OWNER).ok(),
                placement,
                marker: HSTRING::from(format!("WxManager.Binding.{}", std::process::id())),
                token: NEXT_TOKEN.fetch_add(1, Ordering::Relaxed),
                restoring: false,
                geometry: None,
            }
        };
        // SAFETY: The property identifies this window lifetime and stores only an opaque scalar.
        unsafe {
            SetPropW(hwnd, &binding.marker, Some(HANDLE(binding.token as *mut _)))?;
        }
        Ok(binding)
    }

    fn valid(&self) -> bool {
        // SAFETY: Window lookups accept stale HWNDs; the retained process handle cannot be reused.
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(self.info.hwnd(), Some(&mut pid));
            GetPropW(self.info.hwnd(), &self.marker).0 as usize == self.token
                && pid == self.info.pid
                // Only confirmed exit discards a binding; query failures must not lose restoration state.
                && WaitForSingleObject(HANDLE(self.process.as_raw_handle()), 0) != WAIT_OBJECT_0
        }
    }

    fn embed(&mut self, parent: HWND) -> Result<()> {
        let hwnd = self.info.hwnd();
        (|| {
            // SAFETY: We only change the verified target's presentation; saved state is restored on failure.
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            set_long(
                hwnd,
                GWL_STYLE,
                (self.style as u32
                    & !(WS_POPUP.0
                        | WS_CAPTION.0
                        | WS_THICKFRAME.0
                        | WS_MINIMIZE.0
                        | WS_MAXIMIZE.0)
                    | WS_CHILD.0) as isize,
            )?;
            set_parent(hwnd, Some(parent))?;
            // SAFETY: A retained process identity and per-carrier cookie restrict the target-thread guard.
            unsafe {
                SetPropW(
                    hwnd,
                    PCWSTR(geometry::CARRIER.as_ptr()),
                    Some(HANDLE(parent.0)),
                )?;
                SetPropW(
                    hwnd,
                    PCWSTR(geometry::COOKIE.as_ptr()),
                    Some(GetPropW(parent, PCWSTR(geometry::COOKIE.as_ptr()))),
                )?;
                SetPropW(
                    hwnd,
                    PCWSTR(geometry::OWNER.as_ptr()),
                    Some(HANDLE(std::process::id() as usize as *mut _)),
                )?;
            }
            self.geometry = Some(GeometryGuard::install(hwnd)?);
            set_long(
                hwnd,
                GWL_EXSTYLE,
                (self.ex_style as u32 & !WS_EX_APPWINDOW.0) as isize,
            )?;
            // SAFETY: The target is now a child of our carrier; frame changes do not activate it.
            unsafe {
                SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                )?;
            }
            Ok(())
        })()
    }

    fn restore(&mut self) -> Result<()> {
        if !self.valid() {
            return Ok(());
        }
        // A partial restore must not let later layout or focus updates touch a standalone window.
        self.restoring = true;
        let hwnd = self.info.hwnd();
        // SAFETY: Disarm before restoring geometry; a delayed callback sees no carrier and removes itself.
        unsafe {
            for name in [
                geometry::CARRIER,
                geometry::COOKIE,
                geometry::OWNER,
                geometry::TOP,
                geometry::EDGE,
            ] {
                let _ = RemovePropW(hwnd, PCWSTR(name.as_ptr()));
            }
            let message = RegisterWindowMessageW(PCWSTR(geometry::RELEASE.as_ptr()));
            if message != 0 {
                let _ = SendMessageTimeoutW(
                    hwnd,
                    message,
                    WPARAM(0),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG | SMTO_BLOCK,
                    1000,
                    None,
                );
            }
        }
        self.geometry.take();
        set_parent(hwnd, None)?;
        // SetWindowPlacement must perform the state transition, not inherit a forged min/max flag.
        set_long(
            hwnd,
            GWL_STYLE,
            (self.style as u32 & !(WS_MINIMIZE.0 | WS_MAXIMIZE.0)) as isize,
        )?;
        set_long(hwnd, GWL_EXSTYLE, self.ex_style)?;
        // SAFETY: An owner is restored only while it is still live; placement is our saved value.
        unsafe {
            let owner = self.owner.filter(|owner| IsWindow(Some(*owner)).as_bool());
            if GetWindow(hwnd, GW_OWNER).ok() != owner {
                set_long(
                    hwnd,
                    GWLP_HWNDPARENT,
                    owner.map_or(0, |value| value.0 as isize),
                )?;
            }
            SetWindowPlacement(hwnd, &self.placement).map_err(|source| Error::WindowsCall {
                operation: "SetWindowPlacement",
                source,
            })?;
            SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            )?;
            RemovePropW(hwnd, &self.marker).map_err(|source| Error::WindowsCall {
                operation: "RemovePropW",
                source,
            })?;
            if self.style as u32 & WS_VISIBLE.0 == 0 {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Insets {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Insets {
    fn content_rect(self, client: RECT, dpi: u32) -> RECT {
        let scale = f64::from(dpi) / 96.0;
        let left = (self.left * scale).round() as i32;
        let top = (self.top * scale).round() as i32;
        RECT {
            left,
            top,
            right: (client.right - (self.right * scale).round() as i32).max(left),
            bottom: (client.bottom - (self.bottom * scale).round() as i32).max(top),
        }
    }
    fn measured_rect(self, client: RECT, width: f64, height: f64, dpi: u32) -> RECT {
        let scale = f64::from(dpi) / 96.0;
        let bounds = self.content_rect(client, dpi);
        RECT {
            left: (bounds.right - (width * scale).round() as i32).max(bounds.left),
            top: (bounds.bottom - (height * scale).round() as i32).max(bounds.top),
            right: bounds.right,
            bottom: bounds.bottom,
        }
    }
}

pub fn startup_size() -> (f64, f64) {
    // SAFETY: The monitor query owns its initialized output buffer and does not mutate any window.
    unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return (1100.0, 760.0);
        }
        let scale = f64::from(GetDpiForSystem().max(96)) / 96.0;
        let width = (f64::from(info.rcWork.right - info.rcWork.left) / scale - 32.0).max(320.0);
        let height = (f64::from(info.rcWork.bottom - info.rcWork.top) / scale - 64.0).max(240.0);
        (width.min(1280.0), height.min(820.0))
    }
}

pub fn browse_wechat(owner: usize) -> Result<Option<PathBuf>> {
    let mut filename = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: HWND(owner as *mut _),
        lpstrFilter: w!("微信程序 (*.exe)\0*.exe\0"),
        lpstrFile: PWSTR(filename.as_mut_ptr()),
        nMaxFile: filename.len() as u32,
        lpstrTitle: w!("选择微信程序"),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    // SAFETY: The owner is this application's live HWND; the file buffer outlives the modal dialog.
    unsafe {
        if GetOpenFileNameW(&mut dialog).as_bool() {
            let length = filename
                .iter()
                .position(|value| *value == 0)
                .unwrap_or(filename.len());
            return Ok(Some(PathBuf::from(OsString::from_wide(
                &filename[..length],
            ))));
        }
        let error = CommDlgExtendedError();
        if error.0 != 0 {
            return Err(Error::Invalid(format!("无法打开文件选择器：{}", error.0)));
        }
    }
    Ok(None)
}

pub fn open_location(owner: usize, location: &std::path::Path) -> Result<()> {
    let location = HSTRING::from(location.as_os_str());
    // SAFETY: The shell receives a separate path argument and live UTF-16 strings, without a command shell.
    let result = unsafe {
        ShellExecuteW(
            Some(HWND(owner as *mut _)),
            w!("open"),
            &location,
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        return Err(Error::Invalid("无法打开指定位置".into()));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct OverlayClip {
    cards: [Option<RECT>; 2],
    width: i32,
    height: i32,
}

struct HostState {
    root: HWND,
    carrier: HWND,
    insets: Insets,
    viewport: Option<(f64, f64)>,
    hide_titlebar: bool,
    close_blocked: bool,
    close_request: Option<Rc<dyn Fn()>>,
    tray: Option<TrayIcon>,
    tray_request: Option<Rc<dyn Fn(TrayAction)>>,
    bindings: Vec<(u64, Binding)>,
    selected: Option<u64>,
    visible: bool,
    hook_alive: bool,
    carrier_hook_alive: bool,
    picking: bool,
    picked: Option<Result<WindowInfo>>,
    failure: Option<Error>,
    notice_size: Option<(f64, f64, f64)>,
    popup_rect: Option<(f64, f64, f64, f64)>,
    overlay_clip: Cell<Option<OverlayClip>>,
}

impl HostState {
    // Reveal only XAML cards through our carrier; never change the external target's region.
    fn clip_overlays(&self, client: RECT, content: RECT, dpi: u32) -> Result<()> {
        let scale = f64::from(dpi) / 96.0;
        let width = content.right - content.left;
        let height = content.bottom - content.top;
        // XAML can start below the native client edge (the restored window's top resize border).
        let xaml_top = content.top - (self.insets.top * scale).round() as i32;
        let notice = self
            .notice_size
            .filter(|&(w, h, _)| w > 0.0 && h > 0.0)
            .map(|(w, h, top)| {
                let w = (w * scale).round() as i32;
                let top = (top * scale).round() as i32 + xaml_top - content.top;
                let left = (client.right - w) / 2 - content.left;
                RECT {
                    left,
                    top,
                    right: left + w,
                    bottom: top + (h * scale).round() as i32,
                }
            });
        let popup = self
            .popup_rect
            .filter(|&(_, _, w, h)| w > 0.0 && h > 0.0)
            .map(|(left, top, w, h)| RECT {
                left: (left * scale).round() as i32 - content.left,
                top: (top * scale).round() as i32 + xaml_top - content.top,
                right: ((left + w) * scale).round() as i32 - content.left,
                bottom: ((top + h) * scale).round() as i32 + xaml_top - content.top,
            });
        let clip = (notice.is_some() || popup.is_some()).then_some(OverlayClip {
            cards: [notice, popup],
            width,
            height,
        });
        if clip == self.overlay_clip.get() {
            return Ok(());
        }
        // SAFETY: Only our carrier is clipped; Windows owns the region after successful assignment.
        unsafe {
            let region = if let Some(clip) = clip {
                let region = CreateRectRgn(0, 0, clip.width, clip.height);
                if region.is_invalid() {
                    return Err(Error::Invalid("无法准备浮层显示区域".into()));
                }
                for (index, rect) in clip.cards.into_iter().enumerate() {
                    let Some(rect) = rect else { continue };
                    let diameter = if index == 0 {
                        (rect.right - rect.left).min(rect.bottom - rect.top)
                    } else {
                        (32.0 * scale).round() as i32
                    };
                    // Binary GDI regions must also reveal XAML's one-pixel antialiasing fringe.
                    let hole = CreateRoundRectRgn(
                        rect.left - 1,
                        rect.top - 1,
                        rect.right + 2,
                        rect.bottom + 2,
                        diameter + 2,
                        diameter + 2,
                    );
                    let ok = !hole.is_invalid()
                        && CombineRgn(Some(region), Some(region), Some(hole), RGN_DIFF).0 != 0;
                    let _ = DeleteObject(hole.into());
                    if !ok {
                        let _ = DeleteObject(region.into());
                        return Err(Error::Invalid("无法准备浮层显示区域".into()));
                    }
                }
                Some(region)
            } else {
                None
            };
            if SetWindowRgn(self.carrier, region, true) == 0 {
                if let Some(region) = region {
                    let _ = DeleteObject(region.into());
                }
                return Err(Error::Invalid("无法更新通知显示区域".into()));
            }
        }
        self.overlay_clip.set(clip);
        Ok(())
    }

    fn focus_selected(&self) {
        // SAFETY: Only a verified, visible target of our foreground host can receive focus here.
        unsafe {
            let foreground = GetForegroundWindow();
            if !self.visible
                || self.popup_rect.is_some()
                || !IsWindowVisible(self.carrier).as_bool()
                || IsIconic(self.root).as_bool()
                || (foreground != self.root && foreground != self.carrier)
            {
                return;
            }
            if let Some((_, binding)) = self.bindings.iter().find(|(id, binding)| {
                Some(*id) == self.selected && !binding.restoring && binding.valid()
            }) {
                let hwnd = binding.info.hwnd();
                let current = GetFocus();
                if current == hwnd || IsChild(hwnd, current).as_bool() {
                    return;
                }
                let target = GetNextDlgTabItem(hwnd, None, false).unwrap_or(hwnd);
                let _ = SetFocus(Some(target));
                if GetFocus() != target {
                    tracing::warn!(pid = binding.info.pid, "未能将键盘焦点交给选中的窗口");
                }
            }
        }
    }

    fn layout(&self) -> Result<()> {
        // SAFETY: All mutations are on the UI thread; handles belong to the active host.
        unsafe {
            let mut rect = RECT::default();
            GetClientRect(self.root, &mut rect)?;
            // Anchor the measured viewport at the client edges, below the toolbar and beside navigation.
            let dpi = GetDpiForWindow(self.root);
            let content = self.viewport.map_or_else(
                || self.insets.content_rect(rect, dpi),
                |(width, height)| self.insets.measured_rect(rect, width, height, dpi),
            );
            let width = content.right - content.left;
            let height = content.bottom - content.top;
            let cropped = if self.hide_titlebar {
                titlebar_height(dpi)
            } else {
                0
            };
            let edge = edge_crop(dpi);
            let mut origin = POINT {
                x: content.left,
                y: content.top,
            };
            ClientToScreen(self.root, &mut origin).ok()?;
            SetWindowPos(
                self.carrier,
                None,
                origin.x,
                origin.y,
                width,
                height,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER,
            )?;
            self.clip_overlays(rect, content, dpi)?;
            let shown = self.visible
                && width > 0
                && height > 0
                && IsWindowVisible(self.root).as_bool()
                && !IsIconic(self.root).as_bool()
                && self.bindings.iter().any(|(id, binding)| {
                    Some(*id) == self.selected && !binding.restoring && binding.valid()
                });
            let was_shown = IsWindowVisible(self.carrier).as_bool();
            if shown != was_shown {
                let _ = ShowWindow(self.carrier, if shown { SW_SHOWNA } else { SW_HIDE });
            }
            for (id, binding) in &self.bindings {
                if binding.restoring
                    || !binding.valid()
                    || GetParent(binding.info.hwnd()).ok() != Some(self.carrier)
                {
                    continue;
                }
                SetPropW(
                    binding.info.hwnd(),
                    PCWSTR(geometry::TOP.as_ptr()),
                    Some(HANDLE(cropped as usize as *mut _)),
                )?;
                SetPropW(
                    binding.info.hwnd(),
                    PCWSTR(geometry::EDGE.as_ptr()),
                    Some(HANDLE(edge as usize as *mut _)),
                )?;
                let active = shown && Some(*id) == self.selected;
                SetWindowPos(
                    binding.info.hwnd(),
                    None,
                    -edge,
                    -cropped,
                    width + 2 * edge,
                    height + cropped + edge,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )?;
                let was_visible =
                    GetWindowLongPtrW(binding.info.hwnd(), GWL_STYLE) as u32 & WS_VISIBLE.0 != 0;
                if active != was_visible {
                    let _ = ShowWindow(
                        binding.info.hwnd(),
                        if active { SW_SHOWNA } else { SW_HIDE },
                    );
                }
            }
            if shown && !was_shown {
                // WinUI finishes restoring its own focus before the native target receives it.
                PostMessageW(Some(self.carrier), WM_FOCUS_SELECTED, WPARAM(0), LPARAM(0))?;
            }
        }
        Ok(())
    }

    fn geometry_changed(&self, hwnd: HWND) -> Result<bool> {
        // SAFETY: Identity and parent checks exclude detached, restored, and recycled windows.
        unsafe {
            if !self.bindings.iter().any(|(_, binding)| {
                binding.info.hwnd() == hwnd
                    && !binding.restoring
                    && binding.valid()
                    && GetParent(hwnd).ok() == Some(self.carrier)
            }) {
                return Ok(false);
            }
            let mut expected = RECT::default();
            let mut actual = RECT::default();
            GetWindowRect(self.carrier, &mut expected)?;
            if self.hide_titlebar {
                expected.top -= titlebar_height(GetDpiForWindow(self.root));
            }
            let edge = edge_crop(GetDpiForWindow(self.root));
            expected.left -= edge;
            expected.right += edge;
            expected.bottom += edge;
            GetWindowRect(hwnd, &mut actual)?;
            Ok(actual != expected)
        }
    }

    fn restore_all(&mut self) -> Result<()> {
        let mut failure = None;
        for (_, binding) in &mut self.bindings {
            if let Err(error) = binding.restore() {
                failure = Some(error);
            }
        }
        // After a blocked close, pruning reports successfully released targets to the application.
        if failure.is_none() {
            self.bindings.clear();
        }
        failure.map_or(Ok(()), Err)
    }
}

pub(crate) struct NativeHost {
    state: Rc<RefCell<HostState>>,
    hook_pointer: *const RefCell<HostState>,
    window_guard: Option<WindowGuard>,
}

thread_local! {
    static GUARDED_HOSTS: RefCell<Vec<Weak<RefCell<HostState>>>> = const { RefCell::new(Vec::new()) };
    static BLOCKED_PRESS: Cell<bool> = const { Cell::new(false) };
}

struct WindowGuard {
    mouse: HHOOK,
    geometry: HWINEVENTHOOK,
    state: Weak<RefCell<HostState>>,
}

impl WindowGuard {
    fn new(state: &Rc<RefCell<HostState>>) -> Result<Self> {
        // SAFETY: The low-level callback runs on this UI thread and never enters the target process.
        let hook = unsafe {
            SetWindowsHookExW(
                WH_MOUSE_LL,
                Some(guard_mouse),
                Some(HINSTANCE(GetModuleHandleW(None)?.0)),
                0,
            )?
        };
        // SAFETY: Out-of-context events return to this UI thread; callbacks only act on verified bindings.
        let geometry = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_LOCATIONCHANGE,
                None,
                Some(guard_geometry),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if geometry.is_invalid() {
            // SAFETY: Installation failed before registration ownership was handed to the guard.
            if let Err(error) = unsafe { UnhookWindowsHookEx(hook) } {
                tracing::warn!(%error, "无法回滚嵌入窗口鼠标保护");
            }
            return Err(Error::Invalid("无法注册嵌入窗口尺寸保护".into()));
        }
        let state = Rc::downgrade(state);
        GUARDED_HOSTS.with_borrow_mut(|hosts| hosts.push(state.clone()));
        Ok(Self {
            mouse: hook,
            geometry,
            state,
        })
    }
}

impl Drop for WindowGuard {
    fn drop(&mut self) {
        GUARDED_HOSTS.with_borrow_mut(|hosts| hosts.retain(|host| !host.ptr_eq(&self.state)));
        // SAFETY: This registration belongs to the current UI thread and is removed exactly once.
        if let Err(error) = unsafe { UnhookWindowsHookEx(self.mouse) } {
            tracing::warn!(%error, "无法注销嵌入窗口鼠标保护");
        }
        // SAFETY: The guard owns the event registration on this thread.
        if !unsafe { UnhookWinEvent(self.geometry) }.as_bool() {
            tracing::warn!("无法注销嵌入窗口尺寸保护");
        }
    }
}

unsafe extern "system" fn guard_geometry(
    _: HWINEVENTHOOK,
    _: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    let _ = std::panic::catch_unwind(|| {
        if object != OBJID_WINDOW.0 || child != CHILDID_SELF as i32 {
            return;
        }
        GUARDED_HOSTS.with_borrow(|hosts| {
            for host in hosts {
                if let Some(state) = host.upgrade()
                    && let Ok(mut state) = state.try_borrow_mut()
                    && let Err(error) = state
                        .geometry_changed(hwnd)
                        .and_then(|changed| if changed { state.layout() } else { Ok(()) })
                {
                    state.failure = Some(error);
                }
            }
        });
    });
}

fn blocks_window_gesture(state: &HostState, hwnd: HWND, point: POINT) -> bool {
    // SAFETY: Only a live, selected child of this host may be queried; timeout bounds foreign processing.
    unsafe {
        if !state.visible || state.picking || !IsWindowVisible(state.carrier).as_bool() {
            return false;
        }
        let selected = state.bindings.iter().any(|(id, binding)| {
            Some(*id) == state.selected
                && !binding.restoring
                && (hwnd == binding.info.hwnd() || IsChild(binding.info.hwnd(), hwnd).as_bool())
                && GetParent(binding.info.hwnd()).ok() == Some(state.carrier)
                && binding.valid()
        });
        if !selected {
            return false;
        }
        let mut hit = 0;
        // Client-only moves are corrected separately by the geometry event guard.
        let position = LPARAM(((point.y as u16 as u32) << 16 | point.x as u16 as u32) as isize);
        if SendMessageTimeoutW(
            hwnd,
            WM_NCHITTEST,
            WPARAM(0),
            position,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            25,
            Some(&mut hit),
        )
        .0 == 0
        {
            return false;
        }
        hit == HTCAPTION as usize
            || hit == HTGROWBOX as usize
            || (HTLEFT as usize..=HTBOTTOMRIGHT as usize).contains(&hit)
    }
}

unsafe extern "system" fn guard_mouse(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: Windows supplies MSLLHOOKSTRUCT only for actionable events; no pointer escapes this call.
    unsafe {
        let blocked = std::panic::catch_unwind(|| {
            if code < 0 {
                return false;
            }
            if wp.0 == WM_LBUTTONUP as usize {
                return BLOCKED_PRESS.replace(false);
            }
            if wp.0 != WM_LBUTTONDOWN as usize {
                return false;
            }
            let point = (*(lp.0 as *const MSLLHOOKSTRUCT)).pt;
            let hwnd = WindowFromPoint(point);
            let blocked = GUARDED_HOSTS.with_borrow(|hosts| {
                hosts.iter().any(|host| {
                    host.upgrade().is_some_and(|state| {
                        state
                            .try_borrow()
                            .is_ok_and(|state| blocks_window_gesture(&state, hwnd, point))
                    })
                })
            });
            BLOCKED_PRESS.set(blocked);
            blocked
        })
        .unwrap_or(false);
        if blocked {
            LRESULT(1)
        } else {
            CallNextHookEx(None, code, wp, lp)
        }
    }
}

unsafe extern "system" fn carrier_proc(
    hwnd: HWND,
    message: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    if message == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    // SAFETY: Other messages use normal processing for our registered native carrier class.
    unsafe { DefWindowProcW(hwnd, message, wp, lp) }
}

unsafe extern "system" fn host_proc(
    hwnd: HWND,
    message: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: data owns one Rc registration until WM_NCDESTROY or explicit removal, on this UI thread.
    unsafe {
        let pointer = data as *const RefCell<HostState>;
        Rc::increment_strong_count(pointer);
        let lifetime = Rc::from_raw(pointer);
        let state = lifetime.as_ref();
        if message == tray::WM_TRAY && state.try_borrow().is_ok_and(|state| hwnd == state.root) {
            // Release state before entering the native menu loop, which can reenter this callback.
            let request = state.borrow().tray_request.clone();
            if let Some(request) = request {
                match tray::action(hwnd, lp, wp) {
                    Ok(Some(action)) => request(action),
                    Ok(None) => {}
                    Err(error) => state.borrow_mut().failure = Some(error),
                }
            }
            return LRESULT(0);
        }
        let recovery = state.try_borrow_mut().ok().and_then(|mut state| {
            if hwnd != state.root {
                return None;
            }
            state.tray.as_mut().and_then(|tray| {
                if message == tray.taskbar_created {
                    Some(tray.recover().and_then(|()| tray.refresh()))
                } else if matches!(
                    message,
                    WM_SETTINGCHANGE
                        | WM_THEMECHANGED
                        | WM_SYSCOLORCHANGE
                        | WM_DISPLAYCHANGE
                        | WM_DPICHANGED
                ) {
                    Some(tray.refresh())
                } else {
                    None
                }
            })
        });
        if let Some(Err(error)) = recovery {
            state.borrow_mut().failure = Some(error);
            let request = state.borrow().tray_request.clone();
            if let Some(request) = request {
                request(TrayAction::Restore);
            }
        }
        if message == WM_FOCUS_SELECTED {
            if let Ok(state) = state.try_borrow()
                && hwnd == state.carrier
                && !state.picking
            {
                state.focus_selected();
            }
            return LRESULT(0);
        }
        if (message == WM_MOUSEMOVE || message == WM_SETCURSOR)
            && state.try_borrow().is_ok_and(|state| state.picking)
        {
            if let Ok(cursor) = LoadCursorW(None, IDC_CROSS) {
                let _ = SetCursor(Some(cursor));
            }
            if message == WM_SETCURSOR {
                return LRESULT(1);
            }
        }
        if message == WM_LBUTTONUP && state.try_borrow().is_ok_and(|state| state.picking) {
            if let Ok(mut state) = state.try_borrow_mut() {
                state.picking = false;
            }
            let _ = ReleaseCapture();
            if let Ok(mut state) = state.try_borrow_mut() {
                let mut point = POINT {
                    x: i32::from(lp.0 as i16),
                    y: i32::from((lp.0 >> 16) as i16),
                };
                state.picked = Some(
                    ClientToScreen(hwnd, &mut point)
                        .ok()
                        .map_err(Error::from)
                        .and_then(|()| at_point(point, None)),
                );
            }
            return LRESULT(0);
        }
        if message == WM_KEYDOWN
            && wp.0 == usize::from(VK_ESCAPE.0)
            && state.try_borrow().is_ok_and(|state| state.picking)
        {
            if let Ok(mut state) = state.try_borrow_mut() {
                state.picking = false;
                state.picked = Some(Err(Error::Invalid("窗口选择已取消".into())));
            }
            let _ = ReleaseCapture();
            return LRESULT(0);
        }
        if message == WM_CAPTURECHANGED
            && let Ok(mut state) = state.try_borrow_mut()
            && state.picking
        {
            state.picking = false;
            state.picked = Some(Err(Error::Invalid("窗口选择已取消".into())));
        }
        if message == WM_CLOSE {
            let request = state.try_borrow().ok().and_then(|state| {
                state
                    .close_blocked
                    .then(|| state.close_request.clone())
                    .flatten()
            });
            if let Some(request) = request {
                request();
                return LRESULT(0);
            }
        }
        if message == WM_CLOSE || message == WM_DESTROY {
            if let Ok(mut state) = state.try_borrow_mut() {
                if let Err(error) = state.restore_all() {
                    tracing::error!(%error, "关闭前恢复窗口失败");
                    if message == WM_CLOSE {
                        state.failure = Some(Error::Invalid(format!(
                            "窗口恢复未完成，已取消关闭：{error}。请先解除绑定或再次关闭以重试"
                        )));
                        return LRESULT(0);
                    }
                }
            } else if message == WM_CLOSE {
                // A reentrant close must wait until the current binding operation releases its borrow.
                return LRESULT(0);
            }
        }
        if message == WM_NCDESTROY {
            if let Ok(mut state) = state.try_borrow_mut() {
                if hwnd == state.root {
                    state.hook_alive = false;
                } else {
                    state.carrier_hook_alive = false;
                }
            }
            let _ = RemoveWindowSubclass(hwnd, Some(host_proc), 1);
            drop(Rc::from_raw(data as *const RefCell<HostState>));
            return DefSubclassProc(hwnd, message, wp, lp);
        }
        let result = DefSubclassProc(hwnd, message, wp, lp);
        if (message == WM_SETFOCUS
            || (message == WM_ACTIVATE && wp.0 & 0xffff == WA_ACTIVE as usize))
            && let Ok(state) = state.try_borrow()
            && !state.picking
            && let Err(error) =
                PostMessageW(Some(state.carrier), WM_FOCUS_SELECTED, WPARAM(0), LPARAM(0))
        {
            tracing::warn!(%error, "无法安排原生窗口焦点交接");
        }
        if matches!(
            message,
            WM_SIZE | WM_MOVE | WM_DPICHANGED | WM_SHOWWINDOW | WM_WINDOWPOSCHANGED
        ) && let Ok(state) = state.try_borrow()
            && hwnd == state.root
            && let Err(error) = state.layout()
        {
            tracing::warn!(%error, "更新原生窗口布局失败");
        }
        result
    }
}

impl NativeHost {
    pub fn new(raw: usize, insets: Insets) -> Result<Self> {
        let root = HWND(raw as *mut _);
        // SAFETY: raw is supplied by Reactor's UI-thread window callback. Carrier is owned by this host.
        let carrier = unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None)?.0);
            let class = WNDCLASSW {
                lpfnWndProc: Some(carrier_proc),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: w!("WxManager.NativeCarrier"),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(windows::core::Error::from_thread().into());
            }
            // A separate owned HWND keeps WinUI's composition input site out of native mouse delivery.
            CreateWindowExW(
                WS_EX_CONTROLPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class.lpszClassName,
                PCWSTR::null(),
                WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                0,
                0,
                1,
                1,
                Some(root),
                None,
                Some(instance),
                None,
            )?
        };
        let state = Rc::new(RefCell::new(HostState {
            root,
            carrier,
            insets,
            viewport: None,
            hide_titlebar: true,
            close_blocked: false,
            close_request: None,
            tray: None,
            tray_request: None,
            bindings: Vec::new(),
            selected: None,
            visible: true,
            hook_alive: true,
            carrier_hook_alive: false,
            picking: false,
            picked: None,
            failure: None,
            notice_size: None,
            popup_rect: None,
            overlay_clip: Cell::new(None),
        }));
        // SAFETY: This carrier is ours; the unique lifetime cookie is checked inside target callbacks.
        if let Err(error) = unsafe {
            SetPropW(
                carrier,
                PCWSTR(geometry::COOKIE.as_ptr()),
                Some(HANDLE(NEXT_TOKEN.fetch_add(1, Ordering::Relaxed) as *mut _)),
            )
        } {
            // SAFETY: No callback owns this newly created carrier yet.
            unsafe {
                let _ = DestroyWindow(carrier);
            }
            return Err(error.into());
        }
        let pointer = Rc::into_raw(Rc::clone(&state));
        // SAFETY: The registered Rc remains alive until callback teardown or explicit unregistration.
        if !unsafe { SetWindowSubclass(root, Some(host_proc), 1, pointer as usize) }.as_bool() {
            // SAFETY: Installation failed, so no callback can own or access the extra Rc or carrier.
            unsafe {
                drop(Rc::from_raw(pointer));
                let _ = DestroyWindow(carrier);
            }
            return Err(Error::Invalid("无法注册原生窗口生命周期处理".into()));
        }
        let host = Self {
            state,
            hook_pointer: pointer,
            window_guard: None,
        };
        let carrier_pointer = Rc::into_raw(Rc::clone(&host.state));
        // SAFETY: The carrier owns this registration Rc until its WM_NCDESTROY or explicit removal.
        if !unsafe { SetWindowSubclass(carrier, Some(host_proc), 1, carrier_pointer as usize) }
            .as_bool()
        {
            // SAFETY: Failed installation leaves ownership of the extra Rc with this call.
            unsafe { drop(Rc::from_raw(carrier_pointer)) };
            return Err(Error::Invalid("无法注册承载窗口生命周期处理".into()));
        }
        host.state.borrow_mut().carrier_hook_alive = true;
        let mut host = host;
        host.window_guard = Some(WindowGuard::new(&host.state)?);
        host.state.borrow().layout()?;
        Ok(host)
    }

    pub fn attach(&self, id: u64, info: WindowInfo) -> Result<()> {
        let mut state = self.state.borrow_mut();
        if state
            .bindings
            .iter()
            .any(|(existing, binding)| *existing == id || binding.info.handle == info.handle)
        {
            return Err(Error::Invalid(
                "容器或目标窗口已经绑定，请先解除绑定".into(),
            ));
        }
        let binding = Binding::capture(info, state.carrier)?;
        let previous = state.selected;
        state.bindings.push((id, binding));
        let index = state.bindings.len() - 1;
        state.selected = Some(id);
        let carrier = state.carrier;
        if let Err(error) = state.bindings[index]
            .1
            .embed(carrier)
            .and_then(|()| state.layout())
        {
            state.selected = previous;
            match state.bindings[index].1.restore() {
                Ok(()) => {
                    state.bindings.remove(index);
                }
                Err(rollback) => {
                    tracing::error!(%rollback, "绑定回滚失败，保留记录供重试恢复");
                    return Err(Error::Invalid(format!(
                        "{error}；恢复未完成：{rollback}。请移除该容器或正常关闭管理器以重试恢复"
                    )));
                }
            }
            return Err(error);
        }
        state.focus_selected();
        Ok(())
    }

    pub fn detach(&self, id: u64) -> Result<()> {
        let mut state = self.state.borrow_mut();
        if let Some(index) = state.bindings.iter().position(|(key, _)| *key == id) {
            state.bindings[index].1.restore()?;
            state.bindings.remove(index);
        }
        if let Err(error) = state.layout() {
            tracing::warn!(%error, "窗口已解除绑定，承载区域布局将在下一次更新时重试");
        }
        Ok(())
    }

    pub fn present(&self, selected: Option<u64>, visible: bool, insets: Insets) -> Result<()> {
        let mut state = self.state.borrow_mut();
        let focus_changed = state.selected != selected || (!state.visible && visible);
        state.selected = selected;
        state.visible = visible;
        state.insets = insets;
        state.layout()?;
        if focus_changed {
            state.focus_selected();
        }
        Ok(())
    }

    pub fn set_viewport(&self, width: f64, height: f64) -> Result<()> {
        if !width.is_finite() || !height.is_finite() || width < 0.0 || height < 0.0 {
            return Err(Error::Invalid("内容区域尺寸无效".into()));
        }
        let mut state = self.state.borrow_mut();
        state.viewport = Some((width, height));
        state.layout()
    }

    pub fn set_notice(&self, size: Option<(f64, f64, f64)>) -> Result<()> {
        if size.is_some_and(|(w, h, top)| {
            !w.is_finite() || !h.is_finite() || !top.is_finite() || w < 0.0 || h < 0.0 || top < 0.0
        }) {
            return Err(Error::Invalid("通知尺寸无效".into()));
        }
        let mut state = self.state.borrow_mut();
        if state.notice_size == size {
            return Ok(());
        }
        state.notice_size = size;
        state.layout()
    }

    pub fn set_popup(&self, rect: Option<(f64, f64, f64, f64)>) -> Result<()> {
        if rect.is_some_and(|(x, y, w, h)| {
            ![x, y, w, h].into_iter().all(f64::is_finite) || w < 0.0 || h < 0.0
        }) {
            return Err(Error::Invalid("菜单区域无效".into()));
        }
        let mut state = self.state.borrow_mut();
        if state.popup_rect == rect {
            return Ok(());
        }
        let opened = state.popup_rect.is_none() && rect.is_some();
        let closed = state.popup_rect.is_some() && rect.is_none();
        state.popup_rect = rect;
        state.layout()?;
        // SAFETY: Focus stays in our root while its menu is open; closing queues the normal handoff.
        unsafe {
            if opened {
                let _ = SetFocus(Some(state.root));
            }
            if closed {
                PostMessageW(Some(state.carrier), WM_FOCUS_SELECTED, WPARAM(0), LPARAM(0))?;
            }
        }
        Ok(())
    }

    pub fn popup_lost_focus(&self) -> bool {
        let state = self.state.borrow();
        // SAFETY: Read focus only; verify the selected binding before inspecting descendants.
        unsafe {
            let foreground = GetForegroundWindow();
            if foreground != HWND::default()
                && foreground != state.root
                && foreground != state.carrier
            {
                return true;
            }
            let focus = GetFocus();
            state.bindings.iter().any(|(id, binding)| {
                Some(*id) == state.selected
                    && binding.valid()
                    && (focus == binding.info.hwnd()
                        || IsChild(binding.info.hwnd(), focus).as_bool())
            })
        }
    }

    pub fn focus_selected(&self) -> Result<()> {
        // SAFETY: This queues focus after WinUI finishes processing the notification click.
        unsafe {
            PostMessageW(
                Some(self.state.borrow().carrier),
                WM_FOCUS_SELECTED,
                WPARAM(0),
                LPARAM(0),
            )?;
        }
        Ok(())
    }

    pub fn set_topmost(&self, enabled: bool) -> Result<()> {
        // SAFETY: The root is owned by this host and called only on its UI thread.
        unsafe {
            SetWindowPos(
                self.state.borrow().root,
                Some(if enabled {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                }),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )?;
        }
        Ok(())
    }

    pub fn set_titlebar_hidden(&self, hidden: bool) -> Result<()> {
        let mut state = self.state.borrow_mut();
        if state.hide_titlebar == hidden {
            return Ok(());
        }
        state.hide_titlebar = hidden;
        state.layout()
    }

    pub fn set_close_request(&self, request: impl Fn() + 'static) {
        self.state.borrow_mut().close_request = Some(Rc::new(request));
    }

    pub fn set_tray_request(&self, request: impl Fn(TrayAction) + 'static) {
        self.state.borrow_mut().tray_request = Some(Rc::new(request));
    }

    pub fn hide_to_tray(&self) -> Result<()> {
        let root = self.state.borrow().root;
        if self.state.borrow().tray.is_none() {
            let icon = TrayIcon::new(
                root,
                &std::env::current_exe()?.with_file_name("tray-message.ico"),
            )?;
            self.state.borrow_mut().tray = Some(icon);
        }
        // SAFETY: Only our live root window is hidden, after Shell icon creation succeeded.
        unsafe {
            let _ = ShowWindow(root, SW_HIDE);
        }
        Ok(())
    }

    pub fn restore_from_tray(&self) -> Result<()> {
        let root = self.state.borrow().root;
        // SAFETY: No state borrow spans activation callbacks on our owned, live root.
        unsafe {
            let _ = ShowWindow(
                root,
                if IsIconic(root).as_bool() {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
            if !IsWindowVisible(root).as_bool() {
                return Err(Error::Invalid("无法恢复主窗口，托盘图标已保留".into()));
            }
            let _ = SetForegroundWindow(root);
        }
        self.state.borrow_mut().tray = None;
        Ok(())
    }

    pub fn block_close(&self, blocked: bool) {
        self.state.borrow_mut().close_blocked = blocked;
    }

    pub fn prune(&self) -> Vec<u64> {
        let mut state = self.state.borrow_mut();
        let mut disconnected = Vec::new();
        state.bindings.retain(|(id, binding)| {
            let valid = binding.valid();
            if !valid {
                disconnected.push(*id);
            }
            valid
        });
        disconnected
    }

    pub fn restore_all(&self) -> Result<()> {
        self.state.borrow_mut().restore_all()
    }

    pub fn begin_pick(&self) -> Result<()> {
        let root = self.state.borrow().root;
        self.state.borrow_mut().picking = true;
        // SAFETY: Capture is installed on our live UI-thread root; the subclass handles release/cancellation.
        unsafe {
            let _ = SetCapture(root);
            if GetCapture() != root {
                self.state.borrow_mut().picking = false;
                return Err(Error::Invalid(
                    "无法捕获鼠标，请改用窗口列表选择微信".into(),
                ));
            }
            if let Ok(cursor) = LoadCursorW(None, IDC_CROSS) {
                let _ = SetCursor(Some(cursor));
            }
        }
        Ok(())
    }

    pub fn take_pick(&self) -> Option<Result<WindowInfo>> {
        self.state.borrow_mut().picked.take()
    }

    pub fn finish_pick(&self, x: f64, y: f64) -> Result<()> {
        let mut state = self.state.borrow_mut();
        if !state.picking {
            return Ok(());
        }
        state.picking = false;
        // SAFETY: Reactor supplies the release point in root-relative DIP; only our capture is released.
        unsafe {
            let scale = f64::from(GetDpiForWindow(state.root)) / 96.0;
            let mut point = POINT {
                x: (x * scale).round() as i32,
                y: (y * scale).round() as i32,
            };
            let _ = ReleaseCapture();
            ClientToScreen(state.root, &mut point).ok()?;
            state.picked = Some(at_point(point, None));
        }
        Ok(())
    }

    pub fn cancel_pick(&self) {
        let mut state = self.state.borrow_mut();
        if state.picking {
            state.picking = false;
            state.picked = Some(Err(Error::Invalid("窗口选择已取消".into())));
            // SAFETY: Cancellation releases only the capture installed for our active picker.
            unsafe {
                let _ = ReleaseCapture();
            }
        }
    }

    pub fn take_failure(&self) -> Option<Error> {
        self.state.borrow_mut().failure.take()
    }
}

impl Drop for NativeHost {
    fn drop(&mut self) {
        let mut state = self.state.borrow_mut();
        if let Err(error) = state.restore_all() {
            tracing::error!(%error, "释放承载区域时恢复失败");
        }
        // SAFETY: On the UI thread, hook_alive indicates the callback still owns its registration Rc.
        unsafe {
            if state.hook_alive && RemoveWindowSubclass(state.root, Some(host_proc), 1).as_bool() {
                state.hook_alive = false;
                drop(Rc::from_raw(self.hook_pointer));
            }
            if state.carrier_hook_alive
                && RemoveWindowSubclass(state.carrier, Some(host_proc), 1).as_bool()
            {
                state.carrier_hook_alive = false;
                drop(Rc::from_raw(self.hook_pointer));
            }
            if state.bindings.is_empty() && IsWindow(Some(state.carrier)).as_bool() {
                let _ = DestroyWindow(state.carrier);
            }
        }
    }
}

pub(crate) fn probe_info(raw: usize, expected_pid: u32) -> Result<WindowInfo> {
    let info = inspect(HWND(raw as *mut _))?;
    let current = std::env::current_exe()?;
    if info.pid != expected_pid
        || !info
            .executable
            .as_os_str()
            .as_encoded_bytes()
            .eq_ignore_ascii_case(current.as_os_str().as_encoded_bytes())
    {
        return Err(Error::Invalid(
            "拒绝对非本项目的受控测试进程进行自检".into(),
        ));
    }
    Ok(info)
}

pub(crate) fn verify_roundtrip(host: &NativeHost, info: &WindowInfo) -> Result<()> {
    fn check(value: bool, message: &str) -> Result<()> {
        if value {
            Ok(())
        } else {
            Err(Error::Invalid(format!("自检失败：{message}")))
        }
    }
    let (style, ex_style, placement, root, carrier) = {
        let state = host.state.borrow();
        let original = state
            .bindings
            .first()
            .ok_or_else(|| Error::Invalid("自检窗口尚未绑定".into()))?;
        (
            original.1.style,
            original.1.ex_style,
            original.1.placement,
            state.root,
            state.carrier,
        )
    };
    // SAFETY: Self-test accepts only our explicitly spawned probe and this live host.
    unsafe {
        check(
            IsChild(carrier, info.hwnd()).as_bool()
                && GetWindow(carrier, GW_OWNER).ok() == Some(root),
            "测试窗口未进入承载区域",
        )?;
        check(host.attach(2, info.clone()).is_err(), "未拒绝重复绑定")?;
        SetWindowPos(
            root,
            None,
            0,
            0,
            980,
            680,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        )?;
        host.state.borrow().layout()?;
        let mut child_rect = RECT::default();
        let mut carrier_rect = RECT::default();
        GetClientRect(info.hwnd(), &mut child_rect)?;
        GetClientRect(carrier, &mut carrier_rect)?;
        let cropped = titlebar_height(GetDpiForWindow(root));
        let edge = edge_crop(GetDpiForWindow(root));
        check(
            child_rect.right > 0
                && child_rect.right == carrier_rect.right + 2 * edge
                && child_rect.bottom == carrier_rect.bottom + cropped + edge,
            "外部窗口尺寸未跟随承载区域",
        )?;
        let mut target_screen = RECT::default();
        let mut carrier_screen = RECT::default();
        GetWindowRect(info.hwnd(), &mut target_screen)?;
        GetWindowRect(carrier, &mut carrier_screen)?;
        check(
            target_screen.top + cropped == carrier_screen.top
                && target_screen.left + edge == carrier_screen.left
                && target_screen.right - edge == carrier_screen.right
                && target_screen.bottom - edge == carrier_screen.bottom,
            "外部窗口标题栏未裁剪或内容区存在空隙",
        )?;
        let insets = host.state.borrow().insets;
        host.present(Some(1), false, insets)?;
        check(
            !IsWindowVisible(info.hwnd()).as_bool(),
            "隐藏内容页后外部窗口仍可见",
        )?;
        host.present(Some(1), true, insets)?;
        host.detach(1)?;
        host.detach(1)?;
        check(
            !IsChild(carrier, info.hwnd()).as_bool(),
            "解除绑定后父窗口未恢复",
        )?;
        check(
            GetWindowLongPtrW(info.hwnd(), GWL_STYLE) == style
                && GetWindowLongPtrW(info.hwnd(), GWL_EXSTYLE) == ex_style,
            "解除绑定后窗口样式未恢复",
        )?;
        let mut restored = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        GetWindowPlacement(info.hwnd(), &mut restored)?;
        check(
            restored.rcNormalPosition == placement.rcNormalPosition,
            "解除绑定后位置未恢复",
        )?;
        host.attach(1, info.clone())?;
        host.detach(1)?;
        check(info.valid(), "测试窗口在解除绑定后被关闭")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_geometry_changes_are_prevented_before_commit_only_while_embedded() {
        let root = TestWindow::new();
        let target = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        host.attach(1, inspect(target.0).unwrap()).unwrap();
        // SAFETY: Only the test's windows are moved; the callback receives scalar event metadata.
        unsafe {
            let mut expected = RECT::default();
            GetWindowRect(target.0, &mut expected).unwrap();
            SetWindowPos(
                target.0,
                None,
                17,
                23,
                340,
                300,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
            .unwrap();
            let mut immediate = RECT::default();
            GetWindowRect(target.0, &mut immediate).unwrap();
            assert_eq!(immediate, expected);
            assert!(!host.state.borrow().geometry_changed(target.0).unwrap());
            guard_geometry(
                HWINEVENTHOOK::default(),
                EVENT_OBJECT_LOCATIONCHANGE,
                target.0,
                OBJID_WINDOW.0,
                CHILDID_SELF as i32,
                0,
                0,
            );
            let mut actual = RECT::default();
            GetWindowRect(target.0, &mut actual).unwrap();
            assert_eq!(actual, expected);
            assert!(!host.state.borrow().geometry_changed(target.0).unwrap());
            for flags in [SWP_NOSIZE, SWP_NOMOVE, SWP_NOMOVE | SWP_NOSIZE] {
                SetWindowPos(
                    target.0,
                    None,
                    4,
                    9,
                    200,
                    200,
                    flags | SWP_NOZORDER | SWP_NOACTIVATE,
                )
                .unwrap();
                GetWindowRect(target.0, &mut actual).unwrap();
                assert_eq!(actual, expected);
            }
            host.detach(1).unwrap();
            SetWindowPos(
                target.0,
                None,
                17,
                23,
                340,
                300,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
            .unwrap();
            GetWindowRect(target.0, &mut expected).unwrap();
            assert_ne!(actual, expected);
            assert!(GetPropW(target.0, PCWSTR(geometry::READY.as_ptr())).is_invalid());
            guard_geometry(
                HWINEVENTHOOK::default(),
                EVENT_OBJECT_LOCATIONCHANGE,
                target.0,
                OBJID_WINDOW.0,
                CHILDID_SELF as i32,
                0,
                0,
            );
            GetWindowRect(target.0, &mut actual).unwrap();
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn embedded_custom_drag_and_resize_are_blocked_but_client_and_detached_input_pass() {
        unsafe extern "system" fn custom_hit(
            hwnd: HWND,
            message: u32,
            wp: WPARAM,
            lp: LPARAM,
            _: usize,
            _: usize,
        ) -> LRESULT {
            // SAFETY: Only this test's window is subclassed and stores a scalar hit-test result.
            unsafe {
                if message == WM_NCHITTEST {
                    LRESULT(GetWindowLongPtrW(hwnd, GWLP_USERDATA))
                } else {
                    DefSubclassProc(hwnd, message, wp, lp)
                }
            }
        }
        let root = TestWindow::new();
        let target = TestWindow::new();
        let unrelated = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        // SAFETY: This test owns all windows and only exposes its root without activating it.
        unsafe {
            assert!(SetWindowSubclass(target.0, Some(custom_hit), 2, 0).as_bool());
            let _ = ShowWindow(root.0, SW_SHOWNOACTIVATE);
        }
        host.attach(1, inspect(target.0).unwrap()).unwrap();
        let point = POINT { x: -100, y: 120 };
        for hit in [
            HTCAPTION,
            HTGROWBOX,
            HTLEFT,
            HTRIGHT,
            HTTOP,
            HTTOPLEFT,
            HTTOPRIGHT,
            HTBOTTOM,
            HTBOTTOMLEFT,
            HTBOTTOMRIGHT,
            HTCLIENT,
            HTMINBUTTON,
            HTMAXBUTTON,
            HTCLOSE,
        ] {
            // SAFETY: The test owns this scalar storage; no pointer is installed in the target.
            unsafe {
                SetWindowLongPtrW(target.0, GWLP_USERDATA, hit as isize);
            }
            let expected =
                hit == HTCAPTION || hit == HTGROWBOX || (HTLEFT..=HTBOTTOMRIGHT).contains(&hit);
            // SAFETY: The target-thread guard must normalize chrome before a press is delivered.
            let actual = unsafe { SendMessageW(target.0, WM_NCHITTEST, None, Some(LPARAM(0))) };
            assert_eq!(
                actual.0,
                if expected {
                    HTCLIENT as isize
                } else {
                    hit as isize
                }
            );
            assert!(!blocks_window_gesture(
                &host.state.borrow(),
                unrelated.0,
                point
            ));
        }
        // SAFETY: Test-owned subclass state emulates a custom caption regardless of native style.
        unsafe {
            SetWindowLongPtrW(target.0, GWLP_USERDATA, HTCAPTION as isize);
        }
        host.state.borrow_mut().bindings[0].1.restoring = true;
        assert!(!blocks_window_gesture(
            &host.state.borrow(),
            target.0,
            point
        ));
        host.state.borrow_mut().bindings[0].1.restoring = false;
        host.detach(1).unwrap();
        assert!(!blocks_window_gesture(
            &host.state.borrow(),
            target.0,
            point
        ));
    }

    #[test]
    fn floating_overlay_clips_only_its_card_and_restores_the_carrier() {
        use windows::Win32::Graphics::Gdi::{GetWindowRgn, PtInRegion};
        let root = TestWindow::new();
        // SAFETY: This resizes only the test's own hidden window.
        unsafe {
            SetWindowPos(
                root.0,
                None,
                0,
                0,
                960,
                640,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
            .unwrap();
        }
        let area = Insets {
            left: 240.0,
            top: 56.0,
            right: 0.0,
            bottom: 0.0,
        };
        let host = NativeHost::new(root.0.0 as usize, area).unwrap();
        let carrier = host.state.borrow().carrier;
        host.set_notice(Some((480.0, 56.0, 32.0))).unwrap();
        // SAFETY: Region queries target only this test's carrier; the query region remains ours.
        unsafe {
            let mut before = RECT::default();
            GetWindowRect(carrier, &mut before).unwrap();
            let region = CreateRectRgn(0, 0, 0, 0);
            assert!(!region.is_invalid());
            assert_ne!(GetWindowRgn(carrier, region).0, 0);
            let scale = f64::from(GetDpiForWindow(root.0)) / 96.0;
            let mut client = RECT::default();
            GetClientRect(root.0, &mut client).unwrap();
            let x = client.right / 2 - (area.left * scale).round() as i32;
            let y = (8.0 * scale).round() as i32;
            assert!(!PtInRegion(region, x, y).as_bool());
            assert!(PtInRegion(region, x, y + (64.0 * scale).round() as i32).as_bool());
            host.set_notice(None).unwrap();
            assert_eq!(GetWindowRgn(carrier, region).0, 0);
            let mut after = RECT::default();
            GetWindowRect(carrier, &mut after).unwrap();
            assert_eq!(before, after);
            assert!(DeleteObject(region.into()).as_bool());
        }
    }

    #[test]
    fn invalid_notice_sizes_leave_existing_clip_unchanged() {
        let root = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        host.set_notice(Some((480.0, 56.0, 32.0))).unwrap();
        let clip = host.state.borrow().overlay_clip.get();
        for size in [
            (f64::NAN, 56.0, 32.0),
            (480.0, f64::INFINITY, 32.0),
            (480.0, -1.0, 32.0),
            (480.0, 56.0, -1.0),
        ] {
            assert!(host.set_notice(Some(size)).is_err());
            assert_eq!(host.state.borrow().overlay_clip.get(), clip);
        }
    }

    #[test]
    fn popup_clip_coexists_with_notice_and_rejects_invalid_geometry() {
        use windows::Win32::Graphics::Gdi::{GetWindowRgn, PtInRegion};
        let root = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        host.set_notice(Some((80.0, 40.0, 104.0))).unwrap();
        host.set_popup(Some((300.0, 160.0, 208.0, 160.0))).unwrap();
        let state = host.state.borrow();
        let clip = state.overlay_clip.get().unwrap();
        assert!(clip.cards.iter().all(Option::is_some));
        let carrier = state.carrier;
        drop(state);
        for rect in [(f64::NAN, 0.0, 1.0, 1.0), (0.0, 0.0, -1.0, 1.0)] {
            assert!(host.set_popup(Some(rect)).is_err());
            assert_eq!(host.state.borrow().overlay_clip.get(), Some(clip));
        }
        // SAFETY: Query and delete only this test's region; the host owns its own window region.
        unsafe {
            let region = CreateRectRgn(0, 0, 0, 0);
            assert_ne!(GetWindowRgn(carrier, region).0, 0);
            let notice = clip.cards[0].unwrap();
            let scale = f64::from(GetDpiForWindow(root.0)) / 96.0;
            let inset = (4.0 * scale).round() as i32;
            assert!(PtInRegion(region, notice.left + inset, notice.top + inset).as_bool());
            assert!(
                !PtInRegion(
                    region,
                    (notice.left + notice.right) / 2,
                    (notice.top + notice.bottom) / 2,
                )
                .as_bool()
            );
            // A one-pixel XAML top inset moves both the cards and carrier, keeping their local alignment.
            host.set_viewport(
                f64::from(clip.width) / scale,
                f64::from(clip.height - 1) / scale,
            )
            .unwrap();
            let shifted = host.state.borrow().overlay_clip.get().unwrap();
            assert_eq!(shifted.cards, clip.cards);
            assert_eq!(shifted.height, clip.height - 1);
            let popup = clip.cards[1].unwrap();
            let x = (popup.left + popup.right) / 2;
            let y = (popup.top + popup.bottom) / 2;
            assert!(!PtInRegion(region, x, y).as_bool());
            host.set_popup(None).unwrap();
            assert_ne!(GetWindowRgn(carrier, region).0, 0);
            assert!(PtInRegion(region, x, y).as_bool());
            host.set_notice(None).unwrap();
            assert_eq!(GetWindowRgn(carrier, region).0, 0);
            assert!(DeleteObject(region.into()).as_bool());
        }
    }

    #[test]
    fn unframed_carrier_fills_space_beside_navigation_and_below_toolbar() {
        let root = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        // SAFETY: Both window handles are owned by this test on the current thread.
        unsafe {
            let mut client = RECT::default();
            GetClientRect(root.0, &mut client).unwrap();
            let dpi = GetDpiForWindow(root.0);
            let scale = f64::from(dpi) / 96.0;
            let mut origin = POINT::default();
            ClientToScreen(root.0, &mut origin).unwrap();
            for sidebar in [240.0, 64.0] {
                host.present(
                    None,
                    false,
                    Insets {
                        left: sidebar,
                        top: 48.0,
                        right: 0.0,
                        bottom: 0.0,
                    },
                )
                .unwrap();
                host.set_viewport(
                    f64::from(client.right) / scale - sidebar,
                    f64::from(client.bottom) / scale - 48.0,
                )
                .unwrap();
                let mut area = RECT::default();
                GetWindowRect(host.state.borrow().carrier, &mut area).unwrap();
                assert_eq!(
                    area,
                    RECT {
                        left: origin.x + (sidebar * scale).round() as i32,
                        top: origin.y + (48.0 * scale).round() as i32,
                        right: origin.x + client.right,
                        bottom: origin.y + client.bottom,
                    }
                );
            }
        }
    }

    #[test]
    fn measured_viewport_scales_and_stays_inside_client() {
        let insets = Insets {
            left: 0.0,
            top: 0.0,
            right: 24.0,
            bottom: 24.0,
        };
        for dpi in [96, 144, 192] {
            let scale = dpi as i32 / 48;
            let client = RECT {
                right: 640 * scale,
                bottom: 410 * scale,
                ..Default::default()
            };
            let area = insets.measured_rect(client, 1048.0, 724.0, dpi);
            assert_eq!(area.left, 104 * scale);
            assert_eq!(area.top, 36 * scale);
            assert_eq!(area.right, client.right - 12 * scale);
            assert_eq!(area.bottom, client.bottom - 12 * scale);
            let empty = insets.measured_rect(client, 0.0, 0.0, dpi);
            assert_eq!(empty.left, empty.right);
            assert_eq!(empty.top, empty.bottom);
            assert_eq!(insets.measured_rect(client, 10000.0, 10000.0, dpi).left, 0);
        }
    }

    #[test]
    fn titlebar_toggle_keeps_binding_and_close_guard_defers_restore() {
        use std::cell::Cell;
        let root = TestWindow::new();
        let target = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        host.set_viewport(400.0, 300.0).unwrap();
        assert!(host.set_viewport(f64::NAN, 300.0).is_err());
        host.attach(1, inspect(target.0).unwrap()).unwrap();
        let carrier = host.state.borrow().carrier;
        let requested = Rc::new(Cell::new(false));
        let callback = requested.clone();
        host.set_close_request(move || callback.set(true));
        host.block_close(true);
        // SAFETY: Only these test-owned windows are queried or sent messages.
        unsafe {
            host.set_titlebar_hidden(false).unwrap();
            let mut target_rect = RECT::default();
            let mut carrier_rect = RECT::default();
            GetWindowRect(target.0, &mut target_rect).unwrap();
            GetWindowRect(carrier, &mut carrier_rect).unwrap();
            let edge = edge_crop(GetDpiForWindow(root.0));
            carrier_rect.left -= edge;
            carrier_rect.right += edge;
            carrier_rect.bottom += edge;
            assert_eq!(target_rect, carrier_rect);
            host.set_titlebar_hidden(true).unwrap();
            GetWindowRect(target.0, &mut target_rect).unwrap();
            assert_eq!(
                target_rect.top + titlebar_height(GetDpiForWindow(root.0)),
                carrier_rect.top
            );
            let _ = SendMessageW(root.0, WM_CLOSE, None, None);
            assert!(requested.get());
            assert!(IsWindow(Some(root.0)).as_bool());
            assert!(IsChild(carrier, target.0).as_bool());
            host.block_close(false);
            let _ = SendMessageW(root.0, WM_CLOSE, None, None);
            assert!(!IsWindow(Some(root.0)).as_bool());
            assert!(IsWindow(Some(target.0)).as_bool());
            assert!(GetParent(target.0).is_err());
        }
    }

    struct TestWindow(HWND);

    impl TestWindow {
        fn new() -> Self {
            // SAFETY: Each test creates and owns its hidden STATIC windows on its own test thread.
            Self(unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE::default(),
                    w!("STATIC"),
                    w!("wx-manager test"),
                    WS_OVERLAPPEDWINDOW,
                    10,
                    10,
                    800,
                    600,
                    None,
                    None,
                    None,
                    None,
                )
                .unwrap()
            })
        }
    }

    impl Drop for TestWindow {
        fn drop(&mut self) {
            // SAFETY: TestWindow only destroys a window it created, on the creating thread.
            unsafe {
                if IsWindow(Some(self.0)).as_bool() {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
    }

    fn insets() -> Insets {
        Insets {
            left: 100.0,
            top: 80.0,
            right: 0.0,
            bottom: 30.0,
        }
    }

    #[test]
    fn minimized_binding_restores_desktop_placement_and_can_be_unminimized() {
        let root = TestWindow::new();
        let target = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        // SAFETY: This test owns both windows and only changes their presentation.
        unsafe {
            let _ = ShowWindow(target.0, SW_SHOWNOACTIVATE);
            let mut normal = RECT::default();
            GetWindowRect(target.0, &mut normal).unwrap();
            let _ = ShowWindow(target.0, SW_MINIMIZE);
            assert!(IsIconic(target.0).as_bool());
            let mut minimized = RECT::default();
            GetWindowRect(target.0, &mut minimized).unwrap();
            host.attach(1, inspect(target.0).unwrap()).unwrap();
            assert!(!IsIconic(target.0).as_bool());
            host.detach(1).unwrap();
            assert!(IsIconic(target.0).as_bool());
            let mut actual = RECT::default();
            GetWindowRect(target.0, &mut actual).unwrap();
            assert_eq!(
                actual, minimized,
                "minimized target must not retain carrier geometry"
            );
            let _ = ShowWindow(target.0, SW_RESTORE);
            GetWindowRect(target.0, &mut actual).unwrap();
            assert_eq!(
                actual, normal,
                "restoring from the taskbar must recover desktop bounds"
            );
        }
    }

    #[test]
    fn maximized_binding_restores_desktop_bounds() {
        let root = TestWindow::new();
        let target = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        // SAFETY: This test owns the target and only changes its presentation.
        unsafe {
            let _ = ShowWindow(target.0, SW_SHOWMAXIMIZED);
            let mut expected = RECT::default();
            GetWindowRect(target.0, &mut expected).unwrap();
            let style = GetWindowLongPtrW(target.0, GWL_STYLE);
            host.attach(1, inspect(target.0).unwrap()).unwrap();
            host.detach(1).unwrap();
            assert!(IsZoomed(target.0).as_bool());
            assert_eq!(GetWindowLongPtrW(target.0, GWL_STYLE), style);
            let mut actual = RECT::default();
            GetWindowRect(target.0, &mut actual).unwrap();
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn binding_restores_styles_and_can_be_repeated() {
        let root = TestWindow::new();
        let target = TestWindow::new();
        let info = inspect(target.0).unwrap();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        host.attach(1, info.clone()).unwrap();
        verify_roundtrip(&host, &info).unwrap();
    }

    #[test]
    fn tray_hide_restore_keeps_bindings_and_dispatches_activation() {
        let root = TestWindow::new();
        let target = TestWindow::new();
        let info = inspect(target.0).unwrap();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        host.attach(1, info).unwrap();
        let received = Rc::new(Cell::new(None));
        let callback = received.clone();
        host.set_tray_request(move |action| callback.set(Some(action)));
        let icon = TrayIcon::new(
            root.0,
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/tray-message.ico"),
        )
        .unwrap();
        host.state.borrow_mut().tray = Some(icon);
        host.hide_to_tray().unwrap();
        host.present(Some(1), false, insets()).unwrap();
        // SAFETY: All handles belong to this test; the message is the documented Shell activation event.
        unsafe {
            assert!(!IsWindowVisible(root.0).as_bool());
            assert!(!IsWindowVisible(host.state.borrow().carrier).as_bool());
            assert!(IsChild(host.state.borrow().carrier, target.0).as_bool());
            let _ = SendMessageW(root.0, tray::WM_TRAY, None, Some(LPARAM((1 << 16) | 0x400)));
        }
        assert_eq!(received.get(), Some(TrayAction::Restore));
        host.restore_from_tray().unwrap();
        host.present(Some(1), true, insets()).unwrap();
        assert!(host.state.borrow().tray.is_none());
        // SAFETY: Read-only checks of this test's own root and bound target.
        unsafe {
            assert!(IsWindowVisible(root.0).as_bool());
            assert!(IsWindowVisible(target.0).as_bool());
        }
        host.restore_all().unwrap();
        // SAFETY: Restoration should leave the test target alive and top-level.
        unsafe {
            assert!(GetParent(target.0).is_err());
        }
        assert!(TrayIcon::new(root.0, &PathBuf::from("missing-tray-icon.ico")).is_err());
        // SAFETY: A failed icon installation must not hide our window.
        unsafe {
            assert!(IsWindowVisible(root.0).as_bool());
        }
    }

    #[test]
    fn destroyed_window_releases_container_for_rebinding() {
        let root = TestWindow::new();
        let target = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        host.attach(1, inspect(target.0).unwrap()).unwrap();
        // SAFETY: This is the test-owned target; production code never destroys a foreign HWND.
        unsafe {
            DestroyWindow(target.0).unwrap();
        }
        assert_eq!(host.prune(), vec![1]);
        let replacement = TestWindow::new();
        host.attach(1, inspect(replacement.0).unwrap()).unwrap();
        host.detach(1).unwrap();
    }

    #[test]
    fn live_binding_survives_pruning() {
        let root = TestWindow::new();
        let target = TestWindow::new();
        let info = inspect(target.0).unwrap();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        host.attach(1, info).unwrap();
        assert!(host.prune().is_empty());
        assert!(host.state.borrow().bindings[0].1.valid());
        host.detach(1).unwrap();
    }

    #[test]
    fn stale_process_identity_is_rejected_before_modifying_window() {
        let target = TestWindow::new();
        let mut info = inspect(target.0).unwrap();
        info.created ^= 1;
        assert!(Binding::capture(info, target.0).is_err());
        // SAFETY: The target is owned by this test, and failed capture must leave it unchanged.
        unsafe {
            assert!(GetParent(target.0).is_err());
            assert_eq!(
                GetWindowLongPtrW(target.0, GWL_STYLE) as u32 & WS_CHILD.0,
                0
            );
        }
    }

    #[test]
    fn reentrant_close_waits_for_binding_operation() {
        let root = TestWindow::new();
        let target = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        host.attach(1, inspect(target.0).unwrap()).unwrap();
        let carrier = host.state.borrow().carrier;
        // SAFETY: Both windows belong to this test thread; the subclass must defer the first close.
        unsafe {
            {
                let _binding_operation = host.state.borrow_mut();
                let _ = SendMessageW(root.0, WM_CLOSE, None, None);
                assert!(IsWindow(Some(root.0)).as_bool());
                assert!(IsChild(carrier, target.0).as_bool());
            }
            let _ = SendMessageW(root.0, WM_CLOSE, None, None);
            assert!(IsWindow(Some(target.0)).as_bool());
            assert!(GetParent(target.0).is_err());
        }
    }

    #[test]
    fn partial_restore_blocks_close_and_layout_until_retry() {
        let root = TestWindow::new();
        let target = TestWindow::new();
        let second = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        host.attach(1, inspect(target.0).unwrap()).unwrap();
        host.attach(2, inspect(second.0).unwrap()).unwrap();
        host.state.borrow_mut().bindings[0].1.placement.length = 0;
        // SAFETY: Only this test's windows receive messages; invalid saved placement injects a restore failure.
        unsafe {
            let _ = SendMessageW(root.0, WM_CLOSE, None, None);
            assert!(IsWindow(Some(root.0)).as_bool());
            assert!(GetParent(target.0).is_err());
            assert!(host.state.borrow().bindings[0].1.restoring);
            assert!(IsWindow(Some(second.0)).as_bool());
            assert!(GetParent(second.0).is_err());
            assert_eq!(host.prune(), vec![2]);
            assert!(host.prune().is_empty());
            assert_eq!(host.state.borrow().bindings.len(), 1);
            let error = host.take_failure().unwrap().to_string();
            assert!(error.contains("SetWindowPlacement"));
            assert!(error.contains("已取消关闭"));
            assert!(host.take_failure().is_none());
            let mut before = RECT::default();
            GetWindowRect(target.0, &mut before).unwrap();
            host.present(Some(1), true, insets()).unwrap();
            let mut after = RECT::default();
            GetWindowRect(target.0, &mut after).unwrap();
            assert_eq!(before, after);
            assert_eq!(
                GetWindowLongPtrW(host.state.borrow().carrier, GWL_STYLE) as u32 & WS_VISIBLE.0,
                0
            );
            host.state.borrow_mut().bindings[0].1.placement.length =
                size_of::<WINDOWPLACEMENT>() as u32;
            host.detach(1).unwrap();
            assert!(host.state.borrow().bindings.is_empty());
            assert!(IsWindow(Some(target.0)).as_bool());
            assert!(GetParent(target.0).is_err());
            let _ = SendMessageW(root.0, WM_CLOSE, None, None);
            assert!(!IsWindow(Some(root.0)).as_bool());
            assert!(IsWindow(Some(target.0)).as_bool());
            assert!(IsWindow(Some(second.0)).as_bool());
        }
    }

    #[test]
    fn dropping_host_restores_external_window() {
        let root = TestWindow::new();
        let target = TestWindow::new();
        {
            let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
            host.attach(1, inspect(target.0).unwrap()).unwrap();
        }
        // SAFETY: The test still owns both windows, whose lifetimes enclose these observations.
        unsafe {
            assert!(IsWindow(Some(target.0)).as_bool());
            assert!(GetParent(target.0).is_err());
        }
    }

    #[test]
    fn destroying_root_restores_target_before_carrier_teardown() {
        let root = TestWindow::new();
        let target = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        host.attach(1, inspect(target.0).unwrap()).unwrap();
        let carrier = host.state.borrow().carrier;
        // SAFETY: Only our test root is destroyed; its lifecycle hook must preserve the target.
        unsafe {
            DestroyWindow(root.0).unwrap();
            assert!(IsWindow(Some(target.0)).as_bool());
            assert!(GetParent(target.0).is_err());
            assert!(!IsWindow(Some(carrier)).as_bool());
        }
        drop(host);
    }

    #[test]
    fn destroying_carrier_restores_target_before_teardown() {
        let root = TestWindow::new();
        let target = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        host.attach(1, inspect(target.0).unwrap()).unwrap();
        let carrier = host.state.borrow().carrier;
        // SAFETY: Only our carrier is destroyed; its hook must detach the target first.
        unsafe {
            assert_eq!(GetWindow(carrier, GW_OWNER).unwrap(), root.0);
            assert_eq!(GetWindowLongPtrW(carrier, GWL_STYLE) as u32 & WS_CHILD.0, 0);
            assert_ne!(
                GetWindowLongPtrW(carrier, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0,
                0
            );
            DestroyWindow(carrier).unwrap();
            assert!(IsWindow(Some(root.0)).as_bool());
            assert!(IsWindow(Some(target.0)).as_bool());
            assert!(GetParent(target.0).is_err());
        }
        assert!(host.state.borrow().bindings.is_empty());
        assert!(!host.state.borrow().carrier_hook_alive);
    }

    #[test]
    fn content_bounds_scale_at_100_150_and_200_percent() {
        let insets = Insets {
            left: 240.0,
            top: 96.0,
            right: 24.0,
            bottom: 36.0,
        };
        for (dpi, width, height, left, top, bottom) in [
            (96, 1100, 760, 240, 96, 724),
            (144, 1650, 1140, 360, 144, 1086),
            (192, 2200, 1520, 480, 192, 1448),
        ] {
            assert_eq!(titlebar_height(dpi), (32 * dpi / 96) as i32);
            let rect = insets.content_rect(
                RECT {
                    right: width,
                    bottom: height,
                    ..Default::default()
                },
                dpi,
            );
            assert_eq!(
                rect,
                RECT {
                    left,
                    top,
                    right: width - (24 * dpi / 96) as i32,
                    bottom
                }
            );
        }
        let tiny = insets.content_rect(
            RECT {
                right: 100,
                bottom: 50,
                ..Default::default()
            },
            96,
        );
        assert_eq!(tiny.right - tiny.left, 0);
        assert_eq!(tiny.bottom - tiny.top, 0);
    }

    #[test]
    fn mismatched_dpi_is_rejected_before_target_changes() {
        use windows::Win32::UI::HiDpi::*;
        // SAFETY: Context changes affect only this test thread and are restored before any assertions.
        let (root, target) = unsafe {
            let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let root = TestWindow::new();
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_UNAWARE);
            let target = TestWindow::new();
            SetThreadDpiAwarenessContext(previous);
            (root, target)
        };
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        let error = host.attach(1, inspect(target.0).unwrap()).unwrap_err();
        assert!(error.to_string().contains("DPI"));
        assert!(host.state.borrow().bindings.is_empty());
        // SAFETY: These test-owned windows are still live; rejection must preserve the target's parent.
        unsafe {
            assert!(GetParent(target.0).is_err());
        }
    }

    #[test]
    fn failed_initial_layout_rolls_back_new_binding_and_selection() {
        let root = TestWindow::new();
        let first = TestWindow::new();
        let second = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        host.attach(1, inspect(first.0).unwrap()).unwrap();
        host.state.borrow_mut().root = HWND::default();
        let result = host.attach(2, inspect(second.0).unwrap());
        host.state.borrow_mut().root = root.0;
        assert!(result.is_err());
        assert_eq!(host.state.borrow().bindings.len(), 1);
        assert_eq!(host.state.borrow().selected, Some(1));
        // SAFETY: Only our second test target was rolled back; the first must remain attached.
        unsafe {
            assert!(GetParent(second.0).is_err());
            assert!(IsChild(host.state.borrow().carrier, first.0).as_bool());
            assert_eq!(
                GetWindowLongPtrW(second.0, GWL_STYLE) as u32 & WS_CHILD.0,
                0
            );
        }
    }

    #[test]
    fn detached_window_stays_detached_when_layout_fails() {
        let root = TestWindow::new();
        let target = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        host.attach(1, inspect(target.0).unwrap()).unwrap();
        host.state.borrow_mut().root = HWND::default();
        let result = host.detach(1);
        host.state.borrow_mut().root = root.0;
        assert!(result.is_ok());
        assert!(host.state.borrow().bindings.is_empty());
        // SAFETY: The test owns the detached window and verifies only its parent relationship.
        unsafe {
            assert!(GetParent(target.0).is_err());
        }
    }

    #[test]
    fn container_switch_and_settings_visibility_preserve_both_windows() {
        let root = TestWindow::new();
        // SAFETY: An owned carrier is shown only while this test's owner is visible.
        unsafe {
            let _ = ShowWindow(root.0, SW_SHOWNOACTIVATE);
        }
        let first = TestWindow::new();
        let second = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        host.attach(1, inspect(first.0).unwrap()).unwrap();
        host.attach(2, inspect(second.0).unwrap()).unwrap();
        host.present(Some(1), true, insets()).unwrap();
        // SAFETY: The tests read visibility bits only on their own live windows.
        unsafe {
            assert_ne!(
                GetWindowLongPtrW(first.0, GWL_STYLE) as u32 & WS_VISIBLE.0,
                0
            );
            assert_eq!(
                GetWindowLongPtrW(second.0, GWL_STYLE) as u32 & WS_VISIBLE.0,
                0
            );
        }
        host.present(Some(2), false, insets()).unwrap();
        // SAFETY: The hidden content page must hide our carrier without destroying either target.
        unsafe {
            assert_eq!(
                GetWindowLongPtrW(host.state.borrow().carrier, GWL_STYLE) as u32 & WS_VISIBLE.0,
                0
            );
        }
        host.present(Some(2), true, insets()).unwrap();
        host.restore_all().unwrap();
        // SAFETY: Both targets remain owned by this test after restoration.
        unsafe {
            assert!(IsWindow(Some(first.0)).as_bool());
            assert!(IsWindow(Some(second.0)).as_bool());
            assert!(GetParent(first.0).is_err());
            assert!(GetParent(second.0).is_err());
        }
    }

    #[test]
    fn escape_cancels_picker_and_releases_capture() {
        let root = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        host.begin_pick().unwrap();
        // SAFETY: The test sends Escape only to its own root and observes its thread's mouse capture.
        unsafe {
            let _ = SendMessageW(
                root.0,
                WM_KEYDOWN,
                Some(WPARAM(usize::from(VK_ESCAPE.0))),
                None,
            );
            assert_ne!(GetCapture(), root.0);
        }
        assert!(host.take_pick().unwrap().is_err());
        assert!(!host.state.borrow().picking);
    }

    #[test]
    fn cancel_picker_ignores_late_release_and_can_restart() {
        let root = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        host.begin_pick().unwrap();
        host.cancel_pick();
        assert!(host.take_pick().unwrap().is_err());
        host.finish_pick(100.0, 200.0).unwrap();
        host.cancel_pick();
        assert!(host.take_pick().is_none());
        host.begin_pick().unwrap();
        // SAFETY: Only this test thread's capture is observed, then explicitly canceled.
        unsafe {
            assert_eq!(GetCapture(), root.0);
        }
        host.cancel_pick();
        assert!(host.take_pick().unwrap().is_err());
        assert!(!host.state.borrow().picking);
    }

    #[test]
    fn capture_loss_does_not_release_the_new_owner_or_finish_a_stale_pick() {
        let root = TestWindow::new();
        let other = TestWindow::new();
        let host = NativeHost::new(root.0.0 as usize, insets()).unwrap();
        host.begin_pick().unwrap();
        // SAFETY: Both capture owners belong to this test thread; the new owner must keep capture.
        unsafe {
            let _ = SetCapture(other.0);
            assert_eq!(GetCapture(), other.0);
            assert!(host.take_pick().unwrap().is_err());
            host.cancel_pick();
            host.finish_pick(100.0, 200.0).unwrap();
            assert!(host.take_pick().is_none());
            assert_eq!(GetCapture(), other.0);
            ReleaseCapture().unwrap();
        }
    }
}
