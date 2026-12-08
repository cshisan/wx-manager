use std::{
    fs,
    os::windows::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::ScreenToClient,
        System::{LibraryLoader::GetModuleHandleW, Threading::CREATE_NO_WINDOW},
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
    core::{HSTRING, w},
};

use crate::error::{Error, Result};

pub(crate) struct ProbeProcess {
    child: Child,
    directory: tempfile::TempDir,
}

impl ProbeProcess {
    pub fn start() -> Result<(Self, super::window::WindowInfo)> {
        let directory = tempfile::tempdir()?;
        let marker = directory.path().join("window.txt");
        let child = Command::new(std::env::current_exe()?)
            .arg("--probe-window")
            .arg(&marker)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()?;
        let mut process = Self { child, directory };
        let started = Instant::now();
        loop {
            if let Ok(text) = fs::read_to_string(&marker) {
                let raw = text
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| Error::Invalid("测试窗口返回了无效句柄".into()))?;
                let info = super::window::probe_info(raw, process.child.id())?;
                return Ok((process, info));
            }
            if let Some(status) = process.child.try_wait()? {
                return Err(Error::Invalid(format!("测试窗口提前退出：{status}")));
            }
            if started.elapsed() > Duration::from_secs(8) {
                return Err(Error::Invalid("测试窗口启动超时".into()));
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn report(&self) -> std::path::PathBuf {
        self.directory.path().join("report.txt")
    }
}

impl Drop for ProbeProcess {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

pub(crate) fn verify_edit(info: &super::window::WindowInfo) -> Result<()> {
    let text = HSTRING::from("受控自检：中文 abc 123");
    let mut buffer = [0u16; 128];
    let mut result = 0;
    // SAFETY: This is our controlled child; Windows marshals WM_SETTEXT/WM_GETTEXT across processes.
    unsafe {
        let edit = FindWindowExW(Some(info.hwnd()), None, w!("EDIT"), None)?;
        for (message, wp, lp) in [
            (WM_SETTEXT, WPARAM(0), LPARAM(text.as_ptr() as isize)),
            (
                WM_GETTEXT,
                WPARAM(buffer.len()),
                LPARAM(buffer.as_mut_ptr() as isize),
            ),
        ] {
            if SendMessageTimeoutW(
                edit,
                message,
                wp,
                lp,
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                1000,
                Some(&mut result),
            )
            .0 == 0
            {
                return Err(Error::Invalid("跨进程编辑控件消息超时或失败".into()));
            }
        }
    }
    if result >= buffer.len()
        || String::from_utf16_lossy(&buffer[..result]) != text.to_string_lossy()
    {
        return Err(Error::Invalid("跨进程编辑控件的中文内容未正确返回".into()));
    }
    Ok(())
}

pub(crate) fn run_window(marker: &Path) -> Result<()> {
    unsafe extern "system" fn procedure(
        hwnd: HWND,
        message: u32,
        wp: WPARAM,
        lp: LPARAM,
    ) -> LRESULT {
        // SAFETY: This procedure runs only for windows created by this probe process.
        unsafe {
            match message {
                value if value == WM_APP + 2 => {
                    let mut before = RECT::default();
                    let mut after = RECT::default();
                    if GetWindowRect(hwnd, &mut before).is_err()
                        || SetWindowPos(hwnd, None, 17, 23, 340, 300, SWP_NOZORDER | SWP_NOACTIVATE)
                            .is_err()
                        || GetWindowRect(hwnd, &mut after).is_err()
                    {
                        return LRESULT(-1);
                    }
                    LRESULT(isize::from(before != after))
                }
                WM_MOUSEMOVE if wp.0 & 1 != 0 => {
                    let x = i32::from(lp.0 as i16);
                    let y = i32::from((lp.0 >> 16) as i16);
                    let scale = f64::from(GetDpiForWindow(hwnd)) / 96.0;
                    if x < (64.0 * scale) as i32 && y > (64.0 * scale) as i32 {
                        let attempts = GetPropW(hwnd, w!("WxManager.ClientMoves")).0 as usize + 1;
                        let _ = SetPropW(
                            hwnd,
                            w!("WxManager.ClientMoves"),
                            Some(HANDLE(attempts as *mut _)),
                        );
                        if procedure(hwnd, WM_APP + 2, WPARAM(0), LPARAM(0)).0 != 0 {
                            let _ = SetPropW(
                                hwnd,
                                w!("WxManager.GeometryEscaped"),
                                Some(HANDLE(std::ptr::without_provenance_mut(1))),
                            );
                        }
                    }
                    DefWindowProcW(hwnd, message, wp, lp)
                }
                WM_SIZE => {
                    let mut rect = RECT::default();
                    if GetClientRect(hwnd, &mut rect).is_ok() {
                        let scale = f64::from(GetDpiForWindow(hwnd)) / 96.0;
                        let width = (44.0 * scale).round() as i32;
                        let height = (32.0 * scale).round() as i32;
                        for id in 2..=5 {
                            if let Ok(button) = GetDlgItem(Some(hwnd), id) {
                                let _ = SetWindowPos(
                                    button,
                                    None,
                                    rect.right - (6 - id) * width,
                                    0,
                                    width,
                                    height,
                                    SWP_NOZORDER | SWP_NOACTIVATE,
                                );
                            }
                        }
                    }
                    DefWindowProcW(hwnd, message, wp, lp)
                }
                WM_NCHITTEST => {
                    let hit = DefWindowProcW(hwnd, message, wp, lp);
                    let mut point = POINT {
                        x: i32::from(lp.0 as i16),
                        y: i32::from((lp.0 >> 16) as i16),
                    };
                    if hit.0 != HTCLIENT as isize
                        || !ScreenToClient(hwnd, &mut point).as_bool()
                        || ChildWindowFromPointEx(hwnd, point, CWP_SKIPINVISIBLE | CWP_SKIPDISABLED)
                            != hwnd
                    {
                        return hit;
                    }
                    let mut rect = RECT::default();
                    if GetClientRect(hwnd, &mut rect).is_err() {
                        return hit;
                    }
                    let scale = f64::from(GetDpiForWindow(hwnd)) / 96.0;
                    let edge = (4.0 * scale).round() as i32;
                    // Mimic custom chrome that ignores removal of WS_THICKFRAME after embedding.
                    let custom = if point.x < edge {
                        HTLEFT
                    } else if point.x >= rect.right - edge {
                        HTRIGHT
                    } else if point.y >= rect.bottom - edge {
                        HTBOTTOM
                    } else if point.y < edge {
                        HTTOP
                    } else if point.x < (12.0 * scale) as i32 || point.y < (32.0 * scale) as i32 {
                        HTCAPTION
                    } else {
                        HTCLIENT
                    };
                    LRESULT(custom as isize)
                }
                WM_NCLBUTTONDOWN
                    if wp.0 == HTCAPTION as usize
                        || (HTLEFT as usize..=HTBOTTOMRIGHT as usize).contains(&wp.0) =>
                {
                    let property = if wp.0 == HTCAPTION as usize {
                        w!("WxManager.TitleMoves")
                    } else {
                        w!("WxManager.EdgeResizes")
                    };
                    let count = GetPropW(hwnd, property).0 as usize + 1;
                    let _ = SetPropW(
                        hwnd,
                        property,
                        Some(HANDLE(std::ptr::without_provenance_mut(count))),
                    );
                    DefWindowProcW(hwnd, message, wp, lp)
                }
                WM_COMMAND
                    if (2..=5).contains(&(wp.0 & 0xffff)) && wp.0 >> 16 == BN_CLICKED as usize =>
                {
                    let count = GetPropW(hwnd, w!("WxManager.TitleActions")).0 as usize + 1;
                    let _ = SetPropW(
                        hwnd,
                        w!("WxManager.TitleActions"),
                        Some(HANDLE(std::ptr::without_provenance_mut(count))),
                    );
                    LRESULT(0)
                }
                WM_COMMAND if wp.0 & 0xffff == 1 && wp.0 >> 16 == BN_CLICKED as usize => {
                    let count = GetWindowLongPtrW(hwnd, GWLP_USERDATA) + 1;
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, count);
                    if let Ok(button) = GetDlgItem(Some(hwnd), 1) {
                        let _ =
                            SetWindowTextW(button, &HSTRING::from(format!("受控点击：{count}")));
                    }
                    LRESULT(0)
                }
                value if value == WM_APP + 1 => {
                    let popup = (|| -> Result<HWND> {
                        let popup = CreateWindowExW(
                            WS_EX_DLGMODALFRAME,
                            w!("STATIC"),
                            w!("wx-manager controlled popup"),
                            WS_POPUP | WS_CAPTION | WS_SYSMENU,
                            140,
                            140,
                            360,
                            180,
                            Some(hwnd),
                            None,
                            None,
                            None,
                        )?;
                        let edit = CreateWindowExW(
                            WS_EX_CLIENTEDGE,
                            w!("EDIT"),
                            w!("受控弹窗：验证独立输入焦点"),
                            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                            16,
                            16,
                            300,
                            48,
                            Some(popup),
                            None,
                            None,
                            None,
                        )?;
                        let _ = ShowWindow(popup, SW_SHOW);
                        let _ = SetForegroundWindow(popup);
                        let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(edit));
                        Ok(popup)
                    })();
                    LRESULT(popup.map_or(0, |popup| popup.0 as isize))
                }
                WM_TIMER => {
                    let _ = DestroyWindow(hwnd);
                    LRESULT(0)
                }
                WM_DESTROY => {
                    PostQuitMessage(0);
                    LRESULT(0)
                }
                _ => DefWindowProcW(hwnd, message, wp, lp),
            }
        }
    }
    // SAFETY: Class metadata remains valid during window creation; all created windows belong to this test process.
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: w!("WxManager.ControlledProbe"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(windows::core::Error::from_thread().into());
        }
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            class.lpszClassName,
            w!("wx-manager controlled probe"),
            WS_OVERLAPPEDWINDOW,
            100,
            100,
            600,
            420,
            None,
            None,
            Some(instance),
            None,
        )?;
        let _ = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            w!("EDIT"),
            w!("受控测试窗口：仅用于验证嵌入、输入和恢复。"),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(ES_MULTILINE as u32),
            16,
            48,
            500,
            250,
            Some(hwnd),
            None,
            Some(instance),
            None,
        )?;
        let _ = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("BUTTON"),
            w!("受控点击：0"),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            16,
            320,
            220,
            36,
            Some(hwnd),
            Some(HMENU(std::ptr::without_provenance_mut(1))),
            Some(instance),
            None,
        )?;
        for (index, label) in ["固定", "最小化", "最大化", "关闭"].iter().enumerate() {
            let _ = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("BUTTON"),
                &HSTRING::from(*label),
                WS_CHILD | WS_VISIBLE,
                0,
                0,
                44,
                32,
                Some(hwnd),
                Some(HMENU(std::ptr::without_provenance_mut(index + 2))),
                Some(instance),
                None,
            )?;
        }
        let _ = SendMessageW(hwnd, WM_SIZE, None, None);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        if SetTimer(Some(hwnd), 1, 120_000, None) == 0 {
            return Err(windows::core::Error::from_thread().into());
        }
        fs::write(marker, (hwnd.0 as usize).to_string())?;
        let mut message = MSG::default();
        loop {
            let status = GetMessageW(&mut message, None, 0, 0).0;
            if status == -1 {
                return Err(windows::core::Error::from_thread().into());
            }
            if status == 0 {
                break;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}
