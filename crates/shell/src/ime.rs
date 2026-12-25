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
pub fn current() -> &'static str {
    unsafe {
        let w = GetForegroundWindow();
        let t = GetWindowThreadProcessId(w, std::ptr::null_mut());
        if t == 0 {
            return "–";
        }
        match GetKeyboardLayout(t) & 0x3ff {
            9 => return "A",
            17 => {}
            _ => return "–",
        }
        let mut g: Gui = std::mem::zeroed();
        g.size = std::mem::size_of::<Gui>() as u32;
        let focus = if GetGUIThreadInfo(t, &mut g) != 0 && g.focus != 0 { g.focus } else { w };
        let ime = ImmGetDefaultIMEWnd(focus);
        if ime == 0 {
            return "–";
        }
        let query = |cmd| {
            let mut result = 0;
            (SendMessageTimeoutW(ime, 0x283, cmd, 0, 3, 10, &mut result) != 0).then_some(result)
        };
        match query(5) {
            Some(0) => "A",
            Some(open) => query(1).map_or("–", |bits| mode(open, bits)),
            None => "–",
        }
    }
}
#[test]
fn modes() {
    assert_eq!(mode(0, 9), "A");
    assert_eq!(mode(1, 9), "あ");
    assert_eq!(mode(1, 11), "ア");
    assert_eq!(mode(1, 8), "A");
}
