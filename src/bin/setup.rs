#![windows_subsystem = "windows"]
use anyhow::{Context, Result, ensure};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        System::Com::*,
        UI::Shell::{IShellLinkW, ShellLink},
    },
    core::{HSTRING, Interface},
};
use winreg::{RegKey, enums::HKEY_CURRENT_USER};
const APP: &[u8] = include_bytes!(env!("SONUS_RELEASE_EXE"));
const LICENSE: &[u8] = include_bytes!("../../LICENSE");
const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\SonusNativePreview";
const FILES: [(&str, &[u8]); 3] = [
    ("Sonus.exe", APP),
    ("LICENSE.txt", LICENSE),
    ("THIRD-PARTY.txt", include_bytes!("../../THIRD-PARTY.txt")),
];
fn ask(question: &str) -> bool {
    MessageDialog::new()
        .set_title("Sonus Native • Preview")
        .set_description(question)
        .set_buttons(MessageButtons::YesNo)
        .show()
        == MessageDialogResult::Yes
}
fn write_file(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let mut f = tempfile::NamedTempFile::new_in(dir)?;
    f.write_all(bytes)?;
    f.as_file().sync_all()?;
    f.persist(dir.join(name))?;
    Ok(())
}
fn extract(dir: &Path) -> Result<()> {
    ensure!(APP.get(0..2) == Some(b"MZ"), "Invalid application payload");
    fs::create_dir_all(dir)?;
    for (name, b) in FILES {
        write_file(dir, name, b)?
    }
    Ok(())
}
fn shortcut(exe: &Path, link: &Path) -> Result<()> {
    // The shell link is created on this STA and released before COM teardown.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let result = (|| -> Result<()> {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            l.SetPath(&HSTRING::from(exe.as_os_str()))?;
            let file: IPersistFile = l.cast()?;
            file.Save(&HSTRING::from(link.as_os_str()), true)?;
            Ok(())
        })();
        CoUninitialize();
        result
    }
}
fn setup() -> Result<()> {
    let mode = env::args().nth(1).unwrap_or_default();
    if mode == "--verify" {
        let tmp = tempfile::tempdir()?;
        extract(tmp.path())?;
        for (name, data) in FILES {
            ensure!(fs::read(tmp.path().join(name))? == data, "Payload mismatch")
        }
        shortcut(
            &tmp.path().join("Sonus.exe"),
            &tmp.path().join("Test.lnk"),
        )?;
        ensure!(tmp.path().join("Test.lnk").is_file());
        return Ok(());
    }
    let dir = PathBuf::from(env::var_os("LOCALAPPDATA").context("Missing LocalAppData")?)
        .join("Programs")
        .join("SonusNativePreview");
    let programs = PathBuf::from(env::var_os("APPDATA").context("Missing AppData")?)
        .join(r"Microsoft\Windows\Start Menu\Programs");
    let link = programs.join("Sonus.lnk");
    let exe = dir.join("Sonus.exe");
    let uninstall = dir.join("Uninstall.exe");
    let user = RegKey::predef(HKEY_CURRENT_USER);
    if mode == "--uninstall" {
        if !ask("Remove Sonus? Your library and music will be kept.") {
            return Ok(());
        }
        ensure!(
            fs::canonicalize(&uninstall)? == fs::canonicalize(env::current_exe()?)?,
            "Run the installed uninstaller"
        );
        for path in [
            exe,
            dir.join("LICENSE.txt"),
            dir.join("THIRD-PARTY.txt"),
            link,
        ] {
            if path.is_file() {
                fs::remove_file(path)?;
            }
        }
        user.delete_subkey(KEY)?;
        let temp = tempfile::Builder::new()
            .prefix("Sonus-")
            .suffix(".tmp")
            .tempfile()?;
        let path = temp.path().to_owned();
        temp.close()?;
        fs::rename(uninstall, path)?;
        let _ = fs::remove_dir(dir);
        return Ok(());
    }
    if !ask(&format!(
        "Install the Sonus native Windows preview for this account?\n\n{}\n\nIncludes local playback. Online services are experimental and may deny playback. Close any running copy before updating.",
        dir.display()
    )) {
        return Ok(());
    }
    if dir.exists() && user.open_subkey(KEY).is_err() {
        ensure!(
            dir.read_dir()?.next().is_none(),
            "Installation folder is already in use."
        )
    }
    extract(&dir)?;
    let setup = fs::read(env::current_exe()?)?;
    write_file(&dir, "Uninstall.exe", &setup)?;
    let (key, _) = user.create_subkey(KEY)?;
    key.set_value("DisplayName", &"Sonus")?;
    key.set_value("DisplayVersion", &env!("CARGO_PKG_VERSION"))?;
    key.set_value("DisplayIcon", &exe.as_os_str())?;
    key.set_value(
        "UninstallString",
        &format!("\"{}\" --uninstall", uninstall.display()),
    )?;
    fs::create_dir_all(&programs)?;
    shortcut(&exe, &link)?;
    MessageDialog::new()
        .set_title("Sonus installed")
        .set_description("Open Sonus from the Start menu.")
        .show();
    Ok(())
}
fn main() {
    if let Err(e) = setup() {
        if !env::args().any(|a| a == "--verify") {
            MessageDialog::new()
                .set_title("Sonus setup error")
                .set_description(format!("{e:#}"))
                .show();
        }
        std::process::exit(1)
    }
}
