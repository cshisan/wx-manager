#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod error;
mod platform;
mod ui;

use windows_reactor::App;

fn run_normal() -> error::Result<()> {
    let store = config::ConfigStore::beside_executable()?;
    let log_directory = store
        .path()
        .parent()
        .ok_or_else(|| error::Error::Invalid("配置目录无效".into()))?;
    std::fs::create_dir_all(log_directory)?;
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_directory.join("wx-manager.log"))?;
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "wx_manager=info".into()),
        )
        .with_writer(log)
        .init();
    let mut legacy = Vec::new();
    if let Some(previous) = std::env::var_os("LOCALAPPDATA") {
        legacy.push(std::path::PathBuf::from(previous).join("wx-manager/config.toml"));
    }
    legacy.push(log_directory.join("setting.ini"));
    legacy.push(std::env::current_dir()?.join("setting.ini"));
    let config = store.load(&legacy)?;
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "启动管理器");
    App::run_component::<app::Manager>(app::Startup {
        icon: std::env::current_exe()?.with_file_name("tray-message.ico"),
        config,
        store,
        probe: None,
        report: None,
    })?;
    Ok(())
}

fn run() -> error::Result<()> {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    match arguments.as_slice() {
        [] => run_normal(),
        [flag, marker] if flag == "--probe-window" => platform::probe::run_window(marker.as_ref()),
        [flag] if flag == "--self-test" => {
            let (process, info) = platform::probe::ProbeProcess::start()?;
            let report = process.report();
            let store = config::ConfigStore::new(report.with_file_name("config.toml"));
            App::run_component::<app::Manager>(app::Startup {
                icon: std::env::current_exe()?.with_file_name("tray-message.ico"),
                config: config::Config::default(),
                store,
                probe: Some(info),
                report: Some(report.clone()),
            })?;
            let text = std::fs::read_to_string(&report)?;
            if !text.starts_with("PASS:") {
                return Err(error::Error::Invalid(text));
            }
            println!("{text}");
            Ok(())
        }
        [flag] if flag == "--help" => {
            println!(
                "wx-manager [--self-test]\n--self-test: 使用受控测试窗口验证 Reactor 和跨进程窗口绑定，不操作微信。"
            );
            Ok(())
        }
        _ => Err(error::Error::Invalid(
            "未知参数，使用 --help 查看用法".into(),
        )),
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("启动失败：{error}");
        tracing::error!(%error, "启动失败");
        let text = windows::core::HSTRING::from(format!("启动失败：{error}"));
        if std::env::args_os().len() == 1 {
            // SAFETY: The message strings remain live for this synchronous startup error dialog.
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::MessageBoxW(
                    None,
                    &text,
                    windows::core::w!("微信管理器"),
                    windows::Win32::UI::WindowsAndMessaging::MB_OK
                        | windows::Win32::UI::WindowsAndMessaging::MB_ICONERROR,
                );
            }
        }
        std::process::exit(1);
    }
}
