// Suppresses the extra console under Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tldl_lib::run();
}
