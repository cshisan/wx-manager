#![cfg_attr(windows, windows_subsystem = "windows")]

use std::{env, fs, process};

fn main() {
    let marker = env::current_exe()
        .expect("test fixture executable path")
        .with_file_name(format!("launch-start-{}.txt", process::id()));
    fs::write(marker, b"started").expect("record isolated launch");
}
