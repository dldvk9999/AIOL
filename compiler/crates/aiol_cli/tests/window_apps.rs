//! `view Main` apps as desktop windows: Linux (GTK + WebKitGTK) runs here under a virtual
//! screen when the libraries are installed; Windows (WebView2) is cross-built when zig is.

use std::path::{Path, PathBuf};
use std::process::Command;

const APP: &str = r#"use std.ui.{Button, Column, Text, TextField}
use std.storage

pub view Main() uses storage {
  state note = ""
  state saved = storage.load<Str>("note") ?? "nothing yet"
  Column {
    Text("saved: ${saved}")
    TextField(bind note, placeholder: "note")
    Button("Save", on_click: || save())
  }

  fn save() {
    storage.save("note", note)
    saved = note
  }
}
"#;

fn package(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("aiol-window-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let toml = format!("[package]\nname = \"{name}\"\n\n[app]\nid = \"dev.aiol.test.{name}\"\ndisplay_name = \"Window test\"\n\n[capabilities]\nallow = [\"ui\", \"storage\"]\n");
    std::fs::write(dir.join("aiol.toml"), toml).unwrap();
    std::fs::write(dir.join("src/main.aiol"), APP).unwrap();
    dir
}

fn has(cmd: &str, args: &[&str]) -> bool {
    Command::new(cmd).args(args).output().map(|o| o.status.success()).unwrap_or(false)
}

fn build(dir: &Path, target: &str) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_aiol")).args(["build", "--target", target]).current_dir(dir).output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{text}");
    text
}

#[test]
fn a_view_app_is_a_linux_window_that_keeps_storage() {
    if !cfg!(target_os = "linux") || !has("pkg-config", &["--exists", "gtk+-3.0", "webkit2gtk-4.1"]) {
        eprintln!("skipped: no WebKitGTK development files");
        return;
    }
    let dir = package("winlinux");
    build(&dir, "linux");
    let exe = dir.join("dist/linux/winlinux");
    assert!(exe.is_file());
    if !has("xvfb-run", &["--help"]) {
        eprintln!("built, not run: no xvfb-run");
        return;
    }
    // Type a note and save it in the window; the shell writes it under the app's data folder.
    let data = dir.join("xdg-data");
    let eval = "setTimeout(() => { const f = document.querySelector('.aiol-field'); f.value = 'hello window'; \
                f.dispatchEvent(new Event('input')); document.querySelector('.aiol-button').click(); }, 200)";
    let run = |png: &str, js: Option<&str>| {
        let mut cmd = Command::new("xvfb-run");
        cmd.args(["-a", "-s", "-screen 0 1024x768x24"]).arg(&exe);
        cmd.env("XDG_DATA_HOME", &data).env("XDG_CACHE_HOME", dir.join("xdg-cache")).env("AIOL_SHELL_SNAPSHOT", dir.join(png));
        if let Some(js) = js {
            cmd.env("AIOL_SHELL_EVAL", js);
        }
        let out = cmd.output().unwrap();
        assert!(dir.join(png).is_file(), "no snapshot: {}", String::from_utf8_lossy(&out.stderr));
    };
    run("first.png", Some(eval));
    let saved = std::fs::read_to_string(data.join("dev.aiol.test.winlinux/storage/note.json")).unwrap();
    assert_eq!(saved, "\"hello window\"");
    // Opening the window again shows the saved note (read back through the shell): the page
    // reports what it shows through the same host bridge.
    let probe = "setTimeout(() => window.__aiolHost.call('storage.save', { key: 'probe', \
                 text: JSON.stringify(document.body.innerText.includes('saved: hello window')) }), 400)";
    run("second.png", Some(probe));
    let shown = std::fs::read_to_string(data.join("dev.aiol.test.winlinux/storage/probe.json")).unwrap();
    assert_eq!(shown, "true", "the reopened window does not show the saved note");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_view_app_cross_builds_as_a_windows_window() {
    let zig = has("zig", &["version"]) || has("python3", &["-c", "import ziglang"]) || has("python", &["-c", "import ziglang"]);
    if !zig && !cfg!(windows) {
        eprintln!("skipped: no zig");
        return;
    }
    let dir = package("winwin");
    build(&dir, "windows");
    let exe = std::fs::read(dir.join("dist/windows/winwin.exe")).unwrap();
    let pe = u32::from_le_bytes(exe[0x3c..0x40].try_into().unwrap()) as usize;
    assert_eq!(&exe[pe..pe + 4], b"PE\0\0");
    let subsystem = u16::from_le_bytes(exe[pe + 24 + 68..pe + 24 + 70].try_into().unwrap());
    assert_eq!(subsystem, 2, "a window app, not a console program");
    // The page is inside the exe, and the shell's placeholders are all filled.
    let src = std::fs::read_to_string(dir.join(".aiol/build/windows/winwin-window.c")).unwrap();
    assert!(!src.contains("/*AIOL_"), "unfilled placeholder");
    assert!(src.contains("\"dev.aiol.test.winwin\""));
    let _ = std::fs::remove_dir_all(&dir);
}
