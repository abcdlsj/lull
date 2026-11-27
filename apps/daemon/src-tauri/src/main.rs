#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    lull_daemon_lib::run();
}
