use crate::{
    config::{Accent, CloseBehavior, Config, ConfigStore, Theme},
    error::{Error, Result},
    platform::{
        wechat::{self, MultiInstanceGuard},
        window::{self, Insets, NativeHost, WindowInfo},
    },
    ui,
    ui::{COMPACT_SIDEBAR_WIDTH, SIDEBAR_WIDTH, TITLE_HEIGHT},
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use windows_reactor::{
    Component, ComponentContext, ComponentTimer, CompositionHostEvent, ElementObservation,
    ElementRef, Grid, View, ViewContext,
};

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Startup {
    pub icon: PathBuf,
    pub config: Config,
    pub store: ConfigStore,
    pub probe: Option<WindowInfo>,
    pub report: Option<PathBuf>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Content,
    Picker,
    Settings,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Connection {
    Empty,
    Attached,
    Disconnected,
}
impl Connection {
    pub fn label(self) -> &'static str {
        match self {
            Self::Empty => "未连接",
            Self::Attached => "已连接",
            Self::Disconnected => "已断开",
        }
    }
}
pub(crate) struct Container {
    pub id: u64,
    pub name: String,
    pub connection: Connection,
    bound: Option<WindowInfo>,
}
#[derive(Clone, PartialEq)]
pub(crate) struct SettingsDraft {
    pub count: Option<f64>,
    pub path: String,
    pub automatic: bool,
    pub theme: Theme,
    pub accent: Accent,
    pub close_behavior: CloseBehavior,
}
impl From<&Config> for SettingsDraft {
    fn from(config: &Config) -> Self {
        Self {
            count: Some(f64::from(config.launch_count)),
            path: config
                .wechat_path
                .as_ref()
                .map_or_else(String::new, |path| path.to_string_lossy().into_owned()),
            automatic: config.wechat_path.is_none(),
            theme: config.theme,
            accent: config.accent,
            close_behavior: config.close_behavior,
        }
    }
}
pub(crate) fn launch_count(value: Option<f64>) -> Result<u8> {
    match value {
        Some(value)
            if value.is_finite() && (1.0..=9.0).contains(&value) && value.fract() == 0.0 =>
        {
            Ok(value as u8)
        }
        _ => Err(Error::Invalid("启动数量必须为 1～9 的整数".into())),
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Popup {
    Launch,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dialog {
    Rename(u64),
    Remove(u64),
    Unsaved { closing: bool },
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoticeKind {
    Success,
    Information,
    Warning,
    Error,
}

struct Motion {
    from: f64,
    to: f64,
    start: Instant,
    duration: Duration,
}
impl Motion {
    fn smooth_value(&self, now: Instant) -> f64 {
        let progress = (now.duration_since(self.start).as_secs_f64() / self.duration.as_secs_f64())
            .clamp(0.0, 1.0);
        self.from + (self.to - self.from) * progress * progress * (3.0 - 2.0 * progress)
    }
    fn value(&self, now: Instant) -> f64 {
        let progress = (now.duration_since(self.start).as_secs_f64() / self.duration.as_secs_f64())
            .clamp(0.0, 1.0);
        self.from + (self.to - self.from) * (1.0 - (1.0 - progress).powi(3))
    }
    fn finished(&self, now: Instant) -> bool {
        now.duration_since(self.start) >= self.duration
    }
}
pub(crate) enum Message {
    Animate,
    HoverNavigation(Option<usize>),
    Ready(usize),
    Viewport(f64, f64),
    NoticeSize(f64, f64),
    PopupSize(f64),
    NavigationFooterSize(f64),
    Resize(f64),
    Add,
    Remove,
    ConfirmRemove,
    Select(Option<usize>),
    Detach,
    ToggleSidebar,
    TogglePin,
    ConnectDesktop(u64, WindowInfo),
    OpenRename,
    Rename(String),
    CommitRename,
    Popup(Popup),
    DismissPopup,
    CloseDialog(Option<Dialog>),
    ShowPicker,
    RefreshWindows,
    ChooseWindow(Option<usize>),
    Bind,
    PickStart,
    PickEnd(f64, f64),
    PickCancel,
    HoverCrosshair(bool),
    Escape,
    WindowsReady(u64, Result<Vec<WindowInfo>>),
    Settings,
    DraftCount(Option<f64>),
    DraftPath(String),
    DraftAutomatic(bool),
    DraftTheme(Option<usize>),
    DraftAccent(Option<usize>),
    DraftCloseBehavior(Option<usize>),
    Discover,
    Discovered(u64, Result<PathBuf>),
    Browse,
    SaveSettings,
    CancelSettings,
    Back,
    RequestClose,
    Tray(window::TrayAction),
    SaveAndLeave,
    DiscardAndLeave,
    Launch(Option<u8>),
    LaunchCount(Option<f64>),
    Launched(Result<u8>),
    DismissNotice(String),
    OpenConfig,
    OpenLog,
    OpenProject,
    Tick,
    Smoke,
}
pub(crate) struct Manager {
    pub icon: PathBuf,
    pub config: Config,
    pub containers: Vec<Container>,
    pub selected: Option<u64>,
    pub page: Page,
    pub collapsed: bool,
    pub narrow: bool,
    pub pinned: bool,
    pub windows: Vec<WindowInfo>,
    pub candidate: Option<usize>,
    pub picker_target: Option<u64>,
    pub scanning: bool,
    pub picking: bool,
    pub crosshair_hovered: bool,
    pub launching: bool,
    pub launch_amount: Option<f64>,
    pub launch_result: bool,
    pub status: String,
    pub notice_kind: NoticeKind,
    pub notice_opacity: f64,
    pub popup: Option<Popup>,
    pub dialog: Option<Dialog>,
    pub dialog_error: String,
    pub settings_error: String,
    pub rename: String,
    pub draft: SettingsDraft,
    pub detected: String,
    pub discovering: bool,
    pub viewport: ElementRef<Grid>,
    pub viewport_size: (f64, f64),
    pub notice_view: ElementRef<Grid>,
    pub notice_size: (f64, f64),
    pub popup_view: ElementRef<Grid>,
    pub navigation_footer: ElementRef<Grid>,
    pub navigation_footer_height: f64,
    pub popup_focus: ElementRef<windows_reactor::Button>,
    pub settings_count: ElementRef<windows_reactor::NumberBox>,
    pub settings_path: ElementRef<windows_reactor::TextBox>,
    pub popup_opacity: f64,
    popup_motion: Option<Motion>,
    pub popup_height: f64,
    pub initial_size: (f64, f64),
    pub config_path: PathBuf,
    pub log_exists: bool,
    pub appearance: window::Appearance,
    _viewport_observation: ElementObservation,
    _notice_observation: ElementObservation,
    _popup_observation: ElementObservation,
    _navigation_footer_observation: ElementObservation,
    preview_theme: bool,
    scan_generation: u64,
    discovery_generation: u64,
    notice_until: Option<Instant>,
    notice_motion: Option<Motion>,
    notice_closing: bool,
    notice_restore_focus: bool,
    sidebar_motion: Option<Motion>,
    sidebar_width: f64,
    navigation_motion: Option<Motion>,
    navigation_position: f64,
    pub navigation_hover: Option<usize>,
    animation_timer: Option<ComponentTimer>,
    scan_after: Instant,
    store: ConfigStore,
    next_id: u64,
    raw: usize,
    closing: bool,
    in_tray: bool,
    host: Option<NativeHost>,
    multi_instance: Option<MultiInstanceGuard>,
    tick: Option<ComponentTimer>,
    smoke: Option<ComponentTimer>,
    probe: Option<WindowInfo>,
}
impl Manager {
    pub fn navigation_position(&self) -> f64 {
        if self.navigation_motion.is_some() {
            self.navigation_position
        } else {
            self.navigation_index() as f64 * ui::NAV_ROW_HEIGHT
        }
    }
    fn navigation_index(&self) -> usize {
        self.containers
            .iter()
            .position(|item| Some(item.id) == self.selected)
            .unwrap_or(0)
    }
    fn move_navigation(&mut self, from: f64) {
        self.navigation_position = from;
        self.navigation_motion = self.appearance.animations.then(|| Motion {
            from,
            to: self.navigation_index() as f64 * ui::NAV_ROW_HEIGHT,
            start: Instant::now(),
            duration: ui::NAV_SELECTION_DURATION,
        });
    }
    pub fn sidebar_width(&self) -> f64 {
        if self.sidebar_motion.is_some() {
            self.sidebar_width
        } else {
            self.sidebar_target_width()
        }
    }
    pub fn sidebar_compact(&self) -> bool {
        self.sidebar_width() < (SIDEBAR_WIDTH + COMPACT_SIDEBAR_WIDTH) / 2.0
    }
    pub fn sidebar_content_opacity(&self) -> f64 {
        if self.sidebar_motion.is_none() {
            return 1.0;
        }
        ((self.sidebar_expansion() - 0.5).abs() * 4.0).min(1.0)
    }
    pub fn sidebar_expansion(&self) -> f64 {
        ((self.sidebar_width() - COMPACT_SIDEBAR_WIDTH) / (SIDEBAR_WIDTH - COMPACT_SIDEBAR_WIDTH))
            .clamp(0.0, 1.0)
    }
    fn sidebar_target_width(&self) -> f64 {
        if self.page == Page::Settings {
            0.0
        } else if self.collapsed || self.narrow {
            COMPACT_SIDEBAR_WIDTH
        } else {
            SIDEBAR_WIDTH
        }
    }
    fn insets(&self) -> Insets {
        Insets {
            left: self.sidebar_width(),
            top: TITLE_HEIGHT,
            right: 0.0,
            bottom: 0.0,
        }
    }
    pub fn current(&self) -> Option<&Container> {
        self.container(self.selected)
    }
    pub fn container(&self, id: Option<u64>) -> Option<&Container> {
        self.containers.iter().find(|item| Some(item.id) == id)
    }
    pub fn bound_name(&self, info: &WindowInfo) -> Option<&str> {
        self.containers
            .iter()
            .find(|item| item.bound.as_ref() == Some(info))
            .map(|item| item.name.as_str())
    }
    pub fn dirty(&self) -> bool {
        self.draft != SettingsDraft::from(&self.config)
    }
    pub fn theme(&self) -> Theme {
        if self.page == Page::Settings && self.preview_theme {
            self.draft.theme
        } else {
            self.config.theme
        }
    }
    pub fn accent(&self) -> Accent {
        if self.page == Page::Settings && self.preview_theme {
            self.draft.accent
        } else {
            self.config.accent
        }
    }
    pub fn notice_top(&self) -> f64 {
        ui::NOTICE_TOP - ui::NOTICE_TRAVEL * (1.0 - self.notice_opacity)
    }
    fn host(&self) -> Result<&NativeHost> {
        self.host
            .as_ref()
            .ok_or_else(|| Error::Invalid("窗口仍在初始化，请稍后重试".into()))
    }
    fn notice(&mut self, text: impl Into<String>) {
        self.show_notice(text.into(), NoticeKind::Success);
        self.notice_until = Some(Instant::now() + Duration::from_secs(2));
    }
    fn show_notice(&mut self, text: String, kind: NoticeKind) {
        let from = if self.status.is_empty() {
            0.0
        } else {
            self.notice_opacity
        };
        self.status = text;
        self.notice_kind = kind;
        self.launch_result = false;
        self.notice_closing = false;
        self.notice_restore_focus = false;
        self.notice_until = None;
        self.notice_opacity = if self.appearance.animations {
            from
        } else {
            1.0
        };
        self.notice_motion = self.appearance.animations.then(|| Motion {
            from,
            to: 1.0,
            start: Instant::now(),
            duration: ui::NOTICE_ENTER,
        });
    }
    fn dismiss_notice(&mut self, restore_focus: bool) -> Result<()> {
        if self.status.is_empty() || self.notice_closing {
            return Ok(());
        }
        self.notice_until = None;
        self.notice_closing = true;
        self.notice_restore_focus = restore_focus;
        if self.appearance.animations {
            self.notice_motion = Some(Motion {
                from: self.notice_opacity,
                to: 0.0,
                start: Instant::now(),
                duration: ui::NOTICE_EXIT,
            });
        } else {
            self.finish_notice()?;
        }
        Ok(())
    }
    fn finish_notice(&mut self) -> Result<()> {
        self.status.clear();
        self.notice_until = None;
        self.notice_motion = None;
        self.notice_opacity = 0.0;
        self.launch_result = false;
        self.notice_closing = false;
        if std::mem::take(&mut self.notice_restore_focus)
            && let Some(host) = &self.host
        {
            host.focus_selected()?;
        }
        Ok(())
    }
    fn failure(&mut self, error: &Error) {
        let text = error.to_string();
        if self.status != text {
            tracing::error!(%error, "操作失败");
        }
        self.show_notice(text.clone(), NoticeKind::Error);
        if self.dialog.is_some() {
            self.dialog_error = text;
        }
        if self.page == Page::Settings {
            self.settings_error = self.status.clone();
            self.preview_theme = false;
        }
    }
    fn save_names(&mut self, names: Vec<String>) -> Result<()> {
        let config = Config {
            containers: names,
            ..self.config.clone()
        };
        self.store.save(&config)?;
        self.config = config;
        Ok(())
    }
    fn cancel_picker(&mut self) {
        if let Some(host) = &self.host {
            host.cancel_pick();
            let _ = host.take_pick();
        }
        self.picking = false;
        self.crosshair_hovered = false;
        self.picker_target = None;
        self.scan_generation += 1;
        self.scanning = false;
        self.candidate = None;
    }
    fn content(&mut self) {
        if self.page == Page::Settings {
            self.navigation_motion = None;
            self.navigation_hover = None;
        }
        self.cancel_picker();
        self.popup = None;
        self.page = Page::Content;
    }
    fn bind(&mut self, id: u64, info: WindowInfo) -> Result<()> {
        if self.container(Some(id)).is_none() {
            return Err(Error::Invalid("目标窗口位已不存在，请重新选择".into()));
        }
        self.host()?.attach(id, info.clone())?;
        if let Some(item) = self.containers.iter_mut().find(|item| item.id == id) {
            item.connection = Connection::Attached;
            item.bound = Some(info);
        }
        self.selected = Some(id);
        self.content();
        self.notice("微信已连接，返回桌面或退出管理器时会恢复窗口");
        Ok(())
    }
    fn detach(&mut self, id: u64) -> Result<()> {
        self.host()?.detach(id)?;
        if let Some(item) = self.containers.iter_mut().find(|item| item.id == id) {
            item.connection = Connection::Empty;
            item.bound = None;
        }
        Ok(())
    }
    fn remove(&mut self, id: u64) -> Result<()> {
        self.navigation_motion = None;
        self.detach(id)?;
        self.save_names(
            self.containers
                .iter()
                .filter(|item| item.id != id)
                .map(|item| item.name.clone())
                .collect(),
        )?;
        let index = self
            .containers
            .iter()
            .position(|item| item.id == id)
            .unwrap_or(0);
        self.containers.retain(|item| item.id != id);
        self.selected = self
            .containers
            .get(index.min(self.containers.len().saturating_sub(1)))
            .map(|item| item.id);
        self.dialog = None;
        self.content();
        self.notice("窗口位已移除，微信保持运行");
        Ok(())
    }
    fn scan(&mut self, context: &ComponentContext<Self>) {
        self.scan_generation += 1;
        let generation = self.scan_generation;
        self.scanning = true;
        self.candidate = None;
        let path = self.config.wechat_path.clone();
        let _ = context.spawn_background(move |_| {
            Message::WindowsReady(generation, window::enumerate(path.as_deref()))
        });
    }
    fn discover(&mut self, context: &ComponentContext<Self>) {
        self.discovery_generation += 1;
        let generation = self.discovery_generation;
        self.discovering = true;
        let _ =
            context.spawn_background(move |_| Message::Discovered(generation, wechat::discover()));
    }
    fn save_settings(&mut self) -> Result<()> {
        let launch_count = launch_count(self.draft.count).inspect_err(|_| {
            let _ = self.settings_count.request_focus();
        })?;
        let wechat_path = if self.draft.automatic {
            None
        } else {
            let path = PathBuf::from(self.draft.path.trim());
            wechat::validate_path(&path).inspect_err(|_| {
                let _ = self.settings_path.request_focus();
            })?;
            Some(path)
        };
        let config = Config {
            launch_count,
            wechat_path,
            theme: self.draft.theme,
            accent: self.draft.accent,
            close_behavior: self.draft.close_behavior,
            hide_wechat_titlebar: true,
            ..self.config.clone()
        };
        self.store.save(&config)?;
        self.config = config;
        self.draft = SettingsDraft::from(&self.config);
        self.settings_error.clear();
        self.preview_theme = false;
        self.notice("设置已保存");
        Ok(())
    }
    fn leave_settings(&mut self, closing: bool, context: &ComponentContext<Self>) {
        self.draft = SettingsDraft::from(&self.config);
        self.preview_theme = false;
        self.dialog = None;
        self.content();
        if closing {
            self.closing = true;
            if let Some(host) = &self.host {
                host.block_close(false);
            }
            let _ = context.close_window();
        }
    }
    fn handle(&mut self, message: Message, context: &ComponentContext<Self>) -> Result<()> {
        match message {
            Message::Animate => {
                self.animation_timer = None;
                let now = Instant::now();
                if let Some(motion) = &self.popup_motion {
                    self.popup_opacity = motion.value(now);
                    if motion.finished(now) || !self.appearance.animations {
                        self.popup_opacity = 1.0;
                        self.popup_motion = None;
                    }
                }
                if let Some(motion) = &self.navigation_motion {
                    self.navigation_position = motion.value(now);
                    if motion.finished(now) || !self.appearance.animations {
                        self.navigation_motion = None;
                    }
                }
                if let Some(motion) = &self.sidebar_motion {
                    self.sidebar_width = motion.smooth_value(now);
                    if motion.finished(now) || !self.appearance.animations {
                        self.sidebar_motion = None;
                    }
                }
                if let Some(motion) = &self.notice_motion {
                    self.notice_opacity = motion.value(now);
                    if motion.finished(now) || !self.appearance.animations {
                        self.notice_opacity = motion.to;
                        self.notice_motion = None;
                        if self.notice_closing {
                            self.finish_notice()?;
                        }
                    }
                }
            }
            Message::NoticeSize(width, height) => self.notice_size = (width, height),
            Message::NavigationFooterSize(height) => self.navigation_footer_height = height,
            Message::PopupSize(height) => {
                self.popup_height = height;
                let _ = self.popup_focus.request_focus();
            }
            Message::HoverNavigation(index) => self.navigation_hover = index,
            Message::Ready(raw) => {
                self.raw = raw;
                let host = NativeHost::new(raw, self.insets())?;
                let close = context.callback(|()| Message::RequestClose);
                host.set_close_request(move || close.call(()));
                let tray = context.callback(Message::Tray);
                host.set_tray_request(move |action| tray.call(action));
                host.set_viewport(self.viewport_size.0, self.viewport_size.1)?;
                self.host = Some(host);
                if let Some(probe) = self.probe.clone() {
                    self.bind(
                        self.selected
                            .ok_or_else(|| Error::Invalid("自检缺少窗口位".into()))?,
                        probe,
                    )?;
                    self.smoke =
                        Some(context.set_timeout(Duration::from_millis(500), Message::Smoke));
                }
            }
            Message::Viewport(width, height) => {
                self.viewport_size = (width, height);
                if let Some(host) = &self.host {
                    host.set_viewport(width, height)?;
                }
            }
            Message::Resize(width) => {
                self.narrow = width < 1120.0;
            }
            Message::Add => {
                self.navigation_motion = None;
                self.cancel_picker();
                let id = self.next_id;
                let next = id
                    .checked_add(1)
                    .ok_or_else(|| Error::Invalid("窗口位编号已用尽".into()))?;
                let name = (1..)
                    .map(|n| format!("窗口 {n}"))
                    .find(|name| !self.config.containers.contains(name))
                    .ok_or_else(|| Error::Invalid("无法生成窗口位名称".into()))?;
                let mut names = self.config.containers.clone();
                names.push(name.clone());
                self.save_names(names)?;
                self.next_id = next;
                self.containers.push(Container {
                    id,
                    name,
                    connection: Connection::Empty,
                    bound: None,
                });
                self.selected = Some(id);
                self.content();
            }
            Message::Remove => {
                self.popup = None;
                if let Some(item) = self.current() {
                    let id = item.id;
                    if item.connection == Connection::Attached {
                        self.dialog = Some(Dialog::Remove(id));
                        self.dialog_error.clear();
                    } else {
                        self.remove(id)?;
                    }
                }
            }
            Message::ConfirmRemove => {
                if let Some(Dialog::Remove(id)) = self.dialog {
                    self.remove(id)?;
                }
            }
            Message::Select(index) => {
                if self.dialog.is_none()
                    && self.page != Page::Settings
                    && !self.picking
                    && let Some(id) = index
                        .and_then(|i| self.containers.get(i))
                        .map(|item| item.id)
                    && self.selected != Some(id)
                {
                    let from = self.navigation_position();
                    self.selected = Some(id);
                    self.content();
                    self.move_navigation(from);
                }
            }
            Message::Detach => {
                self.popup = None;
                if let Some(id) = self.selected {
                    self.detach(id)?;
                    self.notice("微信窗口已返回桌面");
                }
            }
            Message::ToggleSidebar => {
                let from = self.sidebar_width();
                self.popup = None;
                self.collapsed = !(self.collapsed || self.narrow);
                self.narrow = false;
                self.sidebar_width = from;
                self.sidebar_motion = self.appearance.animations.then(|| Motion {
                    from,
                    to: self.sidebar_target_width(),
                    start: Instant::now(),
                    duration: ui::SIDEBAR_DURATION,
                });
            }
            Message::TogglePin => {
                self.host()?.set_topmost(!self.pinned)?;
                self.pinned = !self.pinned;
            }
            Message::ConnectDesktop(id, info) => {
                if self.page == Page::Content
                    && self.selected == Some(id)
                    && self
                        .current()
                        .is_some_and(|item| item.connection != Connection::Attached)
                {
                    if !info.is_wechat(self.config.wechat_path.as_deref()) {
                        return Err(Error::Invalid("请选择当前设置允许管理的微信窗口".into()));
                    }
                    self.bind(id, info)?;
                }
            }
            Message::Popup(popup) => {
                self.popup = if self.popup == Some(popup) {
                    None
                } else {
                    Some(popup)
                };
                self.launch_amount = Some(f64::from(self.config.launch_count));
            }
            Message::DismissPopup => self.popup = None,
            Message::OpenRename => {
                if self.page == Page::Content
                    && self.dialog.is_none()
                    && let Some(item) = self.current()
                {
                    let id = item.id;
                    let name = item.name.clone();
                    self.dialog = Some(Dialog::Rename(id));
                    self.rename = name;
                    self.dialog_error.clear();
                    self.popup = None;
                }
            }
            Message::Rename(value) => self.rename = value,
            Message::CommitRename => {
                if let Some(Dialog::Rename(id)) = self.dialog
                    && let Some(index) = self.containers.iter().position(|item| item.id == id)
                {
                    let mut names = self.config.containers.clone();
                    names[index] = self.rename.trim().into();
                    self.save_names(names)?;
                    self.containers[index].name = self.rename.trim().into();
                    self.dialog = None;
                    self.notice("名称已保存");
                }
            }
            Message::CloseDialog(dialog) => {
                if self.dialog == dialog {
                    self.dialog = None;
                    self.dialog_error.clear();
                }
            }
            Message::ShowPicker => {
                let target = self
                    .selected
                    .ok_or_else(|| Error::Invalid("请先创建窗口位".into()))?;
                if self
                    .current()
                    .is_some_and(|item| item.connection == Connection::Attached)
                {
                    return Err(Error::Invalid(
                        "请先将当前微信返回桌面，再连接其他窗口".into(),
                    ));
                }
                self.cancel_picker();
                self.picker_target = Some(target);
                self.page = Page::Picker;
                self.popup = None;
                if self.launch_result {
                    self.finish_notice()?;
                }
                self.launch_result = false;
                self.scan(context);
            }
            Message::RefreshWindows => {
                if self.page != Page::Settings && !self.scanning && !self.picking {
                    self.scan(context);
                }
            }
            Message::WindowsReady(generation, result) => {
                if self.page != Page::Settings && generation == self.scan_generation {
                    self.scanning = false;
                    self.windows = result?;
                }
            }
            Message::ChooseWindow(index) => {
                self.candidate = index.filter(|i| *i < self.windows.len())
            }
            Message::Bind => {
                let id = self
                    .picker_target
                    .ok_or_else(|| Error::Invalid("连接流程已结束，请重新选择".into()))?;
                let info = self
                    .candidate
                    .and_then(|i| self.windows.get(i))
                    .cloned()
                    .ok_or_else(|| Error::Invalid("请先选择一个微信窗口".into()))?;
                self.bind(id, info)?;
            }
            Message::PickStart => {
                if self.page == Page::Content
                    && self
                        .current()
                        .is_some_and(|item| item.connection != Connection::Attached)
                {
                    self.picker_target = self.selected;
                }
                if self.page == Page::Settings || self.picker_target.is_none() {
                    return Ok(());
                }
                self.host()?.begin_pick()?;
                self.picking = true;
            }
            Message::PickEnd(x, y) => {
                if self.picking {
                    self.host()?.finish_pick(x, y)?;
                }
            }
            Message::PickCancel => {
                if let Some(host) = &self.host {
                    host.cancel_pick();
                    let _ = host.take_pick();
                }
                self.picking = false;
                self.notice("窗口选择已取消");
            }
            Message::HoverCrosshair(hovered) => self.crosshair_hovered = hovered,
            Message::Escape => {
                if self.picking {
                    return self.handle(Message::PickCancel, context);
                }
                if self.popup.take().is_some() {
                    return Ok(());
                }
                if self.dialog.take().is_some() {
                    return Ok(());
                }
                if self.page == Page::Picker {
                    self.content();
                }
            }
            Message::Settings => {
                self.navigation_motion = None;
                self.navigation_hover = None;
                self.cancel_picker();
                self.popup = None;
                self.draft = SettingsDraft::from(&self.config);
                self.settings_error.clear();
                self.preview_theme = true;
                self.page = Page::Settings;
                self.log_exists = self.config_path.with_file_name("wx-manager.log").is_file();
                self.discover(context);
            }
            Message::DraftCount(value) => self.draft.count = value,
            Message::DraftPath(value) => self.draft.path = value,
            Message::DraftAutomatic(value) => self.draft.automatic = value,
            Message::DraftTheme(index) => {
                if let Some(theme) = index
                    .and_then(|i| [Theme::System, Theme::Light, Theme::Dark].get(i))
                    .copied()
                {
                    self.draft.theme = theme;
                    self.preview_theme = true;
                }
            }
            Message::DraftAccent(index) => {
                if let Some(accent) = index.and_then(|i| Accent::ALL.get(i)).copied() {
                    self.draft.accent = accent;
                    self.preview_theme = true;
                }
            }
            Message::DraftCloseBehavior(index) => {
                if let Some(behavior) = index
                    .and_then(|i| [CloseBehavior::Exit, CloseBehavior::Tray].get(i))
                    .copied()
                {
                    self.draft.close_behavior = behavior;
                }
            }
            Message::Discover => {
                if !self.discovering {
                    self.discover(context);
                }
            }
            Message::Discovered(generation, result) => {
                if generation == self.discovery_generation {
                    self.discovering = false;
                    self.detected = match result {
                        Ok(path) => format!("已检测到：{}", path.display()),
                        Err(error) => format!("{error}。可切换为指定路径。"),
                    };
                }
            }
            Message::Browse => {
                if let Some(path) = window::browse_wechat(self.raw)? {
                    self.draft.automatic = false;
                    self.draft.path = path.to_string_lossy().into_owned();
                }
            }
            Message::SaveSettings => self.save_settings()?,
            Message::CancelSettings => {
                self.draft = SettingsDraft::from(&self.config);
                self.preview_theme = false;
                self.settings_error.clear();
                self.finish_notice()?;
            }
            Message::RequestClose if self.config.close_behavior == CloseBehavior::Tray => {
                self.cancel_picker();
                self.popup = None;
                self.host()?.hide_to_tray()?;
                self.in_tray = true;
            }
            Message::Tray(window::TrayAction::Restore) => {
                self.host()?.restore_from_tray()?;
                self.in_tray = false;
            }
            Message::Back | Message::RequestClose | Message::Tray(window::TrayAction::Exit) => {
                let closing = !matches!(message, Message::Back);
                if self.in_tray {
                    self.host()?.restore_from_tray()?;
                    self.in_tray = false;
                }
                if self.page == Page::Settings && self.dirty() {
                    if self.dialog.is_none() {
                        self.dialog = Some(Dialog::Unsaved { closing });
                        self.dialog_error.clear();
                    }
                } else if self.page == Page::Settings {
                    self.leave_settings(closing, context);
                } else if closing {
                    self.closing = true;
                    let _ = context.close_window();
                } else {
                    self.content();
                }
            }
            Message::SaveAndLeave | Message::DiscardAndLeave => {
                if let Some(Dialog::Unsaved { closing }) = self.dialog {
                    if matches!(message, Message::SaveAndLeave) {
                        self.save_settings()?;
                    }
                    self.leave_settings(closing, context);
                }
            }
            Message::LaunchCount(value) => self.launch_amount = value,
            Message::Launch(override_count) => {
                self.popup = None;
                if !self.launching {
                    let count = override_count.unwrap_or(self.config.launch_count);
                    let path = self
                        .config
                        .wechat_path
                        .clone()
                        .map_or_else(wechat::discover, Ok)?;
                    wechat::validate_path(&path)?;
                    if self.multi_instance.is_none() {
                        self.multi_instance = Some(MultiInstanceGuard::acquire()?);
                    }
                    self.launching = true;
                    let _ = context
                        .spawn_background(move |_| Message::Launched(wechat::launch(path, count)));
                }
            }
            Message::Launched(result) => {
                self.launching = false;
                let count = result?;
                self.notice(format!("已提交 {count} 个启动请求"));
                self.notice_kind = NoticeKind::Information;
                self.launch_result = true;
                self.notice_until = None;
            }
            Message::DismissNotice(status) => {
                if self.status == status {
                    self.dismiss_notice(true)?;
                }
            }
            Message::OpenConfig => {
                if let Some(folder) = self.config_path.parent() {
                    window::open_location(self.raw, folder)?;
                }
            }
            Message::OpenLog => {
                window::open_location(self.raw, &self.config_path.with_file_name("wx-manager.log"))?
            }
            Message::OpenProject => window::open_location(
                self.raw,
                std::path::Path::new("https://github.com/cshisan/wx-manager"),
            )?,
            Message::Tick => {
                self.appearance = window::appearance();
                self.icon = window::application_icon(&self.icon);
                if self.popup.is_some()
                    && self
                        .host
                        .as_ref()
                        .is_some_and(|host| host.popup_lost_focus())
                {
                    self.popup = None;
                }
                if self.page == Page::Content
                    && !self.scanning
                    && !self.picking
                    && self
                        .current()
                        .is_some_and(|item| item.connection != Connection::Attached)
                    && Instant::now() >= self.scan_after
                {
                    self.scan_after = Instant::now() + Duration::from_secs(5);
                    self.scan(context);
                }
                if self
                    .notice_until
                    .is_some_and(|deadline| Instant::now() >= deadline)
                {
                    self.dismiss_notice(false)?;
                }
                if let Some(host) = &self.host {
                    let disconnected = host.prune();
                    let failure = host.take_failure();
                    let picked = host.take_pick();
                    for id in disconnected {
                        if let Some(item) = self.containers.iter_mut().find(|item| item.id == id) {
                            item.connection = Connection::Disconnected;
                            item.bound = None;
                        }
                        self.notice("微信窗口已断开，可重新连接");
                        self.notice_kind = NoticeKind::Warning;
                    }
                    if let Some(error) = failure {
                        self.closing = false;
                        return Err(error);
                    }
                    if self.picking
                        && let Some(result) = picked
                    {
                        self.picking = false;
                        let info = result?;
                        if !info.is_wechat(self.config.wechat_path.as_deref()) {
                            return Err(Error::Invalid("目标不是允许管理的微信窗口".into()));
                        }
                        if let Some(id) = self.picker_target {
                            self.bind(id, info)?;
                        }
                    }
                }
            }
            Message::Smoke => {
                let info = self
                    .probe
                    .as_ref()
                    .ok_or_else(|| Error::Invalid("自检缺少受控窗口".into()))?;
                crate::platform::probe::verify_edit(info)?;
                window::verify_roundtrip(self.host()?, info)?;
                if let Some(path) = &context.input().report {
                    std::fs::write(
                        path,
                        "PASS: Reactor startup; cross-process attach and Unicode edit messages; duplicate rejection; resize; visibility; style/placement restore; repeated detach; rebind; external process preserved\n",
                    )?;
                }
                let _ = context.close_window();
            }
        }
        Ok(())
    }
}
impl Component for Manager {
    type Input = Startup;
    type Message = Message;
    fn create(input: &Startup, context: &ComponentContext<Self>) -> Self {
        let containers: Vec<_> = input
            .config
            .containers
            .iter()
            .enumerate()
            .map(|(i, name)| Container {
                id: i as u64 + 1,
                name: name.clone(),
                connection: Connection::Empty,
                bound: None,
            })
            .collect();
        let _ = context.run_window(|window| Message::Ready(window.as_raw() as usize));
        let viewport = ElementRef::<Grid>::new();
        let metrics = context.callback(|(w, h)| Message::Viewport(w, h));
        let observation = viewport.observe_composition_host(move |event| match event {
            CompositionHostEvent::Ready { width, height, .. }
            | CompositionHostEvent::Metrics { width, height, .. } => metrics.call((width, height)),
        });
        let notice_view = ElementRef::<Grid>::new();
        let notice_metrics = context.callback(|(w, h)| Message::NoticeSize(w, h));
        let notice_observation = notice_view.observe_composition_host(move |event| match event {
            CompositionHostEvent::Ready { width, height, .. }
            | CompositionHostEvent::Metrics { width, height, .. } => {
                notice_metrics.call((width, height))
            }
        });
        let popup_view = ElementRef::<Grid>::new();
        let popup_metrics = context.callback(Message::PopupSize);
        let popup_observation = popup_view.observe_composition_host(move |event| match event {
            CompositionHostEvent::Ready { height, .. }
            | CompositionHostEvent::Metrics { height, .. } => popup_metrics.call(height),
        });
        let navigation_footer = ElementRef::<Grid>::new();
        let footer_metrics = context.callback(Message::NavigationFooterSize);
        let footer_observation =
            navigation_footer.observe_composition_host(move |event| match event {
                CompositionHostEvent::Ready { height, .. }
                | CompositionHostEvent::Metrics { height, .. } => footer_metrics.call(height),
            });
        Self {
            icon: window::application_icon(&input.icon),
            config: input.config.clone(),
            draft: SettingsDraft::from(&input.config),
            next_id: containers.len() as u64 + 1,
            selected: containers.first().map(|item| item.id),
            containers,
            page: Page::Content,
            collapsed: false,
            narrow: false,
            pinned: false,
            windows: Vec::new(),
            candidate: None,
            picker_target: None,
            scanning: false,
            picking: false,
            crosshair_hovered: false,
            launching: false,
            launch_amount: Some(f64::from(input.config.launch_count)),
            launch_result: false,
            status: String::new(),
            notice_kind: NoticeKind::Success,
            notice_opacity: 0.0,
            appearance: window::appearance(),
            popup: None,
            dialog: None,
            dialog_error: String::new(),
            settings_error: String::new(),
            rename: String::new(),
            detected: String::new(),
            discovering: false,
            viewport,
            _viewport_observation: observation,
            viewport_size: (0.0, 0.0),
            notice_view,
            notice_size: (0.0, 0.0),
            _notice_observation: notice_observation,
            popup_view,
            navigation_footer,
            navigation_footer_height: 0.0,
            _navigation_footer_observation: footer_observation,
            popup_focus: ElementRef::new(),
            settings_count: ElementRef::new(),
            settings_path: ElementRef::new(),
            popup_height: 0.0,
            _popup_observation: popup_observation,
            initial_size: window::startup_size(),
            config_path: input.store.path().into(),
            log_exists: false,
            preview_theme: false,
            scan_generation: 0,
            discovery_generation: 0,
            notice_until: None,
            popup_opacity: 1.0,
            popup_motion: None,
            notice_motion: None,
            notice_closing: false,
            notice_restore_focus: false,
            sidebar_motion: None,
            sidebar_width: SIDEBAR_WIDTH,
            navigation_motion: None,
            navigation_position: 0.0,
            navigation_hover: None,
            animation_timer: None,
            scan_after: Instant::now(),
            store: input.store.clone(),
            raw: 0,
            closing: false,
            in_tray: false,
            host: None,
            multi_instance: None,
            tick: Some(context.set_timeout(Duration::from_millis(250), Message::Tick)),
            smoke: None,
            probe: input.probe.clone(),
        }
    }
    fn update(&mut self, message: Message, context: &ComponentContext<Self>) {
        let previous_popup = self.popup;
        if matches!(message, Message::Tick) {
            self.tick = Some(context.set_timeout(Duration::from_millis(250), Message::Tick));
        }
        if let Err(error) = self.handle(message, context) {
            self.failure(&error);
            if self.probe.is_some() {
                if let Some(path) = &context.input().report {
                    let _ = std::fs::write(path, format!("FAIL: {error}\n"));
                }
                let _ = context.close_window();
            }
        }
        if self.popup != previous_popup {
            self.popup_motion =
                (self.popup.is_some() && self.appearance.animations).then(|| Motion {
                    from: 0.0,
                    to: 1.0,
                    start: Instant::now(),
                    duration: ui::POPUP_ENTER,
                });
            self.popup_opacity = if self.popup_motion.is_some() {
                0.0
            } else {
                1.0
            };
        }
        if self.page == Page::Settings {
            self.sidebar_motion = None;
        }
        if ((self.notice_motion.is_some() && !self.status.is_empty())
            || self.popup_motion.is_some()
            || self.sidebar_motion.is_some()
            || self.navigation_motion.is_some())
            && self.animation_timer.is_none()
        {
            self.animation_timer =
                Some(context.set_timeout(Duration::from_millis(16), Message::Animate));
        }
        if let Some(host) = &self.host {
            // Route every close through queued application messages so pending edits arrive first.
            host.block_close(!self.closing);
            let visible = !self.in_tray && self.page == Page::Content && self.dialog.is_none();
            if let Err(error) = host
                .set_titlebar_hidden(true)
                .and_then(|()| {
                    host.set_notice(
                        (!self.status.is_empty() && self.dialog.is_none()).then_some((
                            self.notice_size.0,
                            self.notice_size.1,
                            self.notice_top(),
                        )),
                    )
                })
                .and_then(|()| {
                    host.set_popup(self.popup.map(|popup| {
                        let (left, top, width) = ui::main_view::popup_position(popup, self);
                        (left, top, width, self.popup_height)
                    }))
                })
                .and_then(|()| host.present(self.selected, visible, self.insets()))
            {
                self.failure(&error);
            }
        }
    }
    fn view(&self, _: &Startup, context: &mut ViewContext<Self>) -> View {
        ui::main_view::view(self, context)
    }
}
impl Drop for Manager {
    fn drop(&mut self) {
        if let Some(host) = &self.host
            && let Err(error) = host.restore_all()
        {
            tracing::error!(%error,"退出时恢复窗口失败");
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn motion_reaches_target_and_reverses_without_jumping() {
        let start = Instant::now();
        let motion = Motion {
            from: 240.0,
            to: 64.0,
            start,
            duration: ui::SIDEBAR_DURATION,
        };
        assert_eq!(motion.value(start), 240.0);
        let middle = start + ui::SIDEBAR_DURATION / 2;
        let current = motion.value(middle);
        assert!(current > 64.0 && current < 240.0);
        assert!(!motion.finished(middle));
        assert_eq!(motion.value(start + ui::SIDEBAR_DURATION), 64.0);
        assert!(motion.finished(start + ui::SIDEBAR_DURATION));
        let reversed = Motion {
            from: current,
            to: 240.0,
            start: middle,
            duration: ui::SIDEBAR_DURATION,
        };
        assert_eq!(reversed.value(middle), current);
        assert_eq!(reversed.value(middle + ui::SIDEBAR_DURATION * 2), 240.0);
    }
    #[test]
    fn sidebar_eases_at_both_ends_and_reverses_from_its_visible_position() {
        let start = Instant::now();
        let motion = Motion {
            from: SIDEBAR_WIDTH,
            to: COMPACT_SIDEBAR_WIDTH,
            start,
            duration: ui::SIDEBAR_DURATION,
        };
        let samples: Vec<_> = (0..=12)
            .map(|frame| motion.smooth_value(start + ui::SIDEBAR_DURATION * frame / 12))
            .collect();
        assert_eq!(samples[0], SIDEBAR_WIDTH);
        assert_eq!(samples[12], COMPACT_SIDEBAR_WIDTH);
        assert!(samples.windows(2).all(|pair| pair[0] > pair[1]));
        assert!(samples[0] - samples[1] < samples[5] - samples[6]);
        assert!(samples[11] - samples[12] < samples[5] - samples[6]);
        let middle = start + ui::SIDEBAR_DURATION / 2;
        let reversed = Motion {
            from: motion.smooth_value(middle),
            to: SIDEBAR_WIDTH,
            start: middle,
            duration: ui::SIDEBAR_DURATION,
        };
        assert_eq!(reversed.smooth_value(middle), samples[6]);
        assert_eq!(
            reversed.smooth_value(middle + ui::SIDEBAR_DURATION),
            SIDEBAR_WIDTH
        );
    }
    #[test]
    fn count_rejects_empty_fraction_and_nonfinite() {
        for value in [
            None,
            Some(0.0),
            Some(10.0),
            Some(1.5),
            Some(f64::NAN),
            Some(f64::INFINITY),
        ] {
            assert!(launch_count(value).is_err());
        }
        for value in 1..=9 {
            assert_eq!(launch_count(Some(f64::from(value))).unwrap(), value);
        }
    }
    #[test]
    fn draft_preserves_all_saved_preferences() {
        let config = Config {
            launch_count: 7,
            wechat_path: Some(PathBuf::from("C:/微信/Weixin.exe")),
            theme: Theme::Dark,
            accent: Accent::Green,
            close_behavior: CloseBehavior::Tray,
            hide_wechat_titlebar: false,
            ..Config::default()
        };
        let draft = SettingsDraft::from(&config);
        assert_eq!(draft.count, Some(7.0));
        assert!(!draft.automatic);
        assert_eq!(draft.path, "C:/微信/Weixin.exe");
        assert_eq!(draft.theme, Theme::Dark);
        assert_eq!(draft.accent, Accent::Green);
        assert_eq!(draft.close_behavior, CloseBehavior::Tray);
    }
}
