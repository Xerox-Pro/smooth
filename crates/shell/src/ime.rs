// Query only the focused window's input mode. Never read composition text.
#[link(name = "user32")]
extern "system" {
    fn GetForegroundWindow() -> isize;
    fn GetWindowThreadProcessId(w: isize, p: *mut u32) -> u32;
    fn GetKeyboardLayout(t: u32) -> isize;
    fn GetGUIThreadInfo(t: u32, info: *mut Gui) -> i32;
    fn SendMessageTimeoutW(w: isize, msg: u32, cmd: usize, param: isize, flags: u32, ms: u32, out: *mut usize) -> isize;
}
#[repr(C)]
struct Gui {
    size: u32,
    flags: u32,
    active: isize,
    focus: isize,
    other: [isize; 4],
    caret: [i32; 4],
}
#[link(name = "imm32")]
extern "system" {
    fn ImmGetDefaultIMEWnd(w: isize) -> isize;
}
fn mode(open: usize, bits: usize) -> &'static str {
    if open == 0 || bits & 1 == 0 {
        "A"
    } else if bits & 2 != 0 {
        if bits & 8 != 0 {
            "ア"
        } else {
            "ｱ"
        }
    } else {
        "あ"
    }
}
fn target() -> Result<isize, &'static str> {
    unsafe {
        let w = GetForegroundWindow();
        let t = GetWindowThreadProcessId(w, std::ptr::null_mut());
        if t == 0 {
            return Err("–");
        }
        match GetKeyboardLayout(t) & 0x3ff {
            9 => return Err("A"),
            17 => {}
            _ => return Err("–"),
        }
        let mut g: Gui = std::mem::zeroed();
        g.size = std::mem::size_of::<Gui>() as u32;
        let focus = if GetGUIThreadInfo(t, &mut g) != 0 && g.focus != 0 { g.focus } else { w };
        let ime = ImmGetDefaultIMEWnd(focus);
        if ime == 0 {
            return Err("–");
        }

        Ok(ime)
    }
}
fn control(ime: isize, cmd: usize, value: isize) -> Option<usize> {
    let mut result = 0;
    unsafe { (SendMessageTimeoutW(ime, 0x283, cmd, value, 3, 20, &mut result) != 0).then_some(result) }
}
pub fn current() -> &'static str {
    let ime = match target() {
        Ok(h) => h,
        Err(mode) => return mode,
    };
    match control(ime, 5, 0) {
        Some(0) => "A",
        Some(open) => control(ime, 1, 0).map_or("–", |bits| mode(open, bits)),
        None => "–",
    }
}
pub fn set_mode(kana: bool) -> bool {
    let Ok(ime) = target() else { return false };
    if control(ime, 6, isize::from(kana)).is_none() {
        return false;
    }
    if kana {
        let old = control(ime, 1, 0).unwrap_or(0);
        if control(ime, 2, ((old & !0x0b) | 9) as isize).is_none() {
            return false;
        }
    }
    current() == if kana { "あ" } else { "A" }
}
#[test]
fn modes() {
    assert_eq!(mode(0, 9), "A");
    assert_eq!(mode(1, 9), "あ");
    assert_eq!(mode(1, 11), "ア");
    assert_eq!(mode(1, 8), "A");
}
use windows::core::{Interface, GUID};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::TextServices::*;

pub struct Profile {
    pub name: String,
    clsid: GUID,
    id: GUID,
}

fn manager() -> Option<ITfInputProcessorProfileMgr> {
    thread_local! {
    static MANAGER:Option<ITfInputProcessorProfileMgr>=unsafe{CoCreateInstance(&CLSID_TF_InputProcessorProfiles,None,CLSCTX_INPROC_SERVER).ok()};
    }
    MANAGER.with(Clone::clone)
}

pub fn profiles() -> Vec<Profile> {
    let mut list = Vec::new();
    unsafe {
        let Some(m) = manager() else { return list };
        let Ok(names) = m.cast::<ITfInputProcessorProfiles>() else { return list };
        let Ok(items) = m.EnumProfiles(0x411) else { return list };
        let mut entry = [TF_INPUTPROCESSORPROFILE::default()];
        let mut count = 0;
        while items.Next(&mut entry, &mut count).is_ok() && count == 1 {
            let p = entry[0];
            if p.dwProfileType != TF_PROFILETYPE_INPUTPROCESSOR || p.catid != GUID_TFCAT_TIP_KEYBOARD || p.dwFlags & TF_IPP_FLAG_ENABLED == 0 {
                continue;
            }
            let Ok(name) = names.GetLanguageProfileDescription(&p.clsid, p.langid, &p.guidProfile) else { continue };
            list.push(Profile { name: name.to_string(), clsid: p.clsid, id: p.guidProfile });
        }
    }
    list
}

pub fn activate(p: &Profile) -> bool {
    manager()
        .is_some_and(|m| unsafe { m.ActivateProfile(TF_PROFILETYPE_INPUTPROCESSOR, 0x411, &p.clsid, &p.id, Default::default(), TF_IPPMF_FORSESSION | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE).is_ok() })
}

pub fn active(profiles: &[Profile]) -> Option<String> {
    let mut p = TF_INPUTPROCESSORPROFILE::default();
    unsafe {
        manager()?.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut p).ok()?;
    }
    if p.langid & 0x3ff == 9 {
        return Some("EN".into());
    }
    Some(profiles.iter().find(|x| x.id == p.guidProfile && x.clsid == p.clsid).map_or("IME", |x| x.name.as_str()).into())
}

pub fn short(name: &str) -> &str {
    if name.contains("Copilot") {
        "Copilot"
    } else if name.contains("Microsoft") {
        "MS IME"
    } else {
        name
    }
}

pub fn dictionary() -> bool {
    let Some(dir) = std::env::var_os("SystemRoot") else { return false };
    std::process::Command::new(std::path::PathBuf::from(dir).join(r"System32\IME\IMEJP\IMJPDCT.EXE")).spawn().is_ok()
}
