//! Windows: offer once to add Pad Tester to the Desktop and the Start menu.
//! Windows doesn't let apps pin themselves to the taskbar, so the taskbar is left to the user
//! (right-click the running app's taskbar icon > Pin to taskbar).
//! The answer is remembered in %APPDATA%\PadTester\shortcuts.txt as "yes|<exe path>" or "no". When the answer was yes
//! and the exe has since moved (or a newer version is launched), the shortcuts are quietly pointed at the new exe.

#[derive(Clone, Copy, PartialEq)]
pub enum State { Ask, Done }

#[cfg(windows)]
fn store() -> Option<std::path::PathBuf> {
    let d = std::path::PathBuf::from(std::env::var_os("APPDATA")?).join("PadTester");
    let _ = std::fs::create_dir_all(&d);
    Some(d.join("shortcuts.txt"))
}

/// What to do at startup: Ask shows the one-time question; Done means nothing to show.
pub fn startup() -> State {
    #[cfg(windows)]
    {
        let Some(f) = store() else { return State::Done };
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        match std::fs::read_to_string(&f) {
            Err(_) => return State::Ask,
            Ok(s) if s.starts_with("yes") => {
                // re-point the shortcuts when this is a different exe than last time
                if s.trim_start_matches("yes|").trim() != exe { std::thread::spawn(|| { let _ = create(); }); }
            }
            Ok(_) => {}
        }
    }
    State::Done
}

/// Remember the answer; on yes, create the shortcuts (in the background, it takes about a second).
pub fn answer(yes: bool) {
    #[cfg(windows)]
    {
        if yes { std::thread::spawn(|| { let _ = create(); }); }
        else if let Some(f) = store() { let _ = std::fs::write(f, "no"); }
    }
    #[cfg(not(windows))]
    let _ = yes;
}

#[cfg(windows)]
fn create() -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().map(|p| p.display().to_string()).unwrap_or_default();
    let q = |s: &str| s.replace('\'', "''");
    let (exe_s, dir_s) = (q(&exe.display().to_string()), q(&dir));
    // Shell link through the standard WScript.Shell object; GetFolderPath follows a Desktop moved to OneDrive
    let script = format!(
        "$s=New-Object -ComObject WScript.Shell;\
         foreach($p in @([Environment]::GetFolderPath('Desktop'),[Environment]::GetFolderPath('Programs'))){{\
           $l=$s.CreateShortcut((Join-Path $p 'Pad Tester.lnk'));\
           $l.TargetPath='{exe_s}';$l.WorkingDirectory='{dir_s}';$l.IconLocation='{exe_s},0';\
           $l.Description='Pad Tester - controller test station';$l.Save()}}");
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let st = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .status().map_err(|e| e.to_string())?;
    if !st.success() { return Err("PowerShell couldn't create the shortcuts".into()); }
    if let Some(f) = store() { let _ = std::fs::write(f, format!("yes|{}", exe.display())); }
    Ok(())
}
