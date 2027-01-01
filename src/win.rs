mod media;
use std::{
    ffi::OsString,
    mem::{size_of, zeroed},
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{Dialogs::*, EM_SETLIMITTEXT, EM_SETSEL},
        HiDpi::*,
        Input::KeyboardAndMouse::EnableWindow,
        Shell::*,
        WindowsAndMessaging::*,
    },
};

static CANCEL: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
static SECS: AtomicUsize = AtomicUsize::new(0);
static RESULT: Mutex<Option<Result<String, String>>> = Mutex::new(None);
fn cancelled() -> bool {
    CANCEL.load(Relaxed)
}
fn progress(s: usize) {
    SECS.store(s, Relaxed)
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn path(buf: &[u16]) -> PathBuf {
    OsString::from_wide(&buf[..buf.iter().position(|v| *v == 0).unwrap_or(buf.len())]).into()
}
fn label(h: HWND, id: i32, s: &str) {
    unsafe {
        SetDlgItemTextW(h, id, wide(s).as_ptr());
    }
}
fn dialog(h: HWND, save: bool) -> Option<PathBuf> {
    unsafe {
        let mut buf = vec![0u16; 32768];
        let filter = wide(if save {
            "文本文件 (*.txt)\0*.txt\0"
        } else {
            "音频文件\0*.wav;*.mp3;*.m4a;*.aac;*.flac;*.wma;*.mp4\0所有文件\0*.*\0"
        });
        let ext = wide("txt");
        let mut d: OPENFILENAMEW = zeroed();
        d.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        d.hwndOwner = h;
        d.lpstrFile = buf.as_mut_ptr();
        d.nMaxFile = buf.len() as u32;
        d.lpstrFilter = filter.as_ptr();
        d.nFilterIndex = 1;
        d.Flags = OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            };
        let ok = if save {
            d.lpstrDefExt = ext.as_ptr();
            GetSaveFileNameW(&mut d)
        } else {
            GetOpenFileNameW(&mut d)
        };
        (ok != 0).then(|| path(&buf))
    }
}
fn start(h: HWND, p: PathBuf) {
    unsafe {
        if BUSY.load(Relaxed) || !p.is_file() {
            return;
        }
        let edit = GetDlgItem(h, 4);
        if GetWindowTextLengthW(edit) > 0
            && MessageBoxW(
                h,
                wide("转写成功后将替换当前文字。继续吗？").as_ptr(),
                wide("新转写").as_ptr(),
                MB_OKCANCEL | MB_ICONQUESTION,
            ) != IDOK
        {
            return;
        }
        let lang = if SendDlgItemMessageW(h, 2, CB_GETCURSEL, 0, 0) == 1 {
            "zh-Hant"
        } else {
            "zh-Hans"
        };
        BUSY.store(true, Relaxed);
        CANCEL.store(false, Relaxed);
        progress(0);
        label(h, 1, "取消转写");
        label(h, 3, &p.file_name().unwrap().to_string_lossy());
        label(h, 5, "正在加载中文模型…");
        EnableWindow(GetDlgItem(h, 2), 0);
        SendMessageW(edit, 0xcf, 1, 0);
        SetTimer(h, 1, 150, None);
        std::thread::spawn(move || {
            let res = std::panic::catch_unwind(|| media::run(&p, lang))
                .unwrap_or_else(|_| Err("转写异常，请检查模型与音频。".into()));
            *RESULT.lock().unwrap() = Some(res);
        });
    }
}
fn scale(v: i32) -> i32 {
    unsafe { v * GetDpiForSystem() as i32 / 96 }
}
unsafe extern "system" fn window(h: HWND, m: u32, w: usize, l: isize) -> isize {
    unsafe {
        let edit = GetDlgItem(h, 4);
        match m {
            WM_CREATE => {
                let font = CreateFontW(
                    -scale(17),
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    wide("Microsoft YaHei UI").as_ptr(),
                );
                for (id, class, title, style) in [
                    (
                        1,
                        "BUTTON",
                        "选择音频",
                        WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
                    ),
                    (2, "COMBOBOX", "", WS_TABSTOP | CBS_DROPDOWNLIST as u32),
                    (3, "STATIC", "也可拖入音频文件", 0x4000),
                    (
                        4,
                        "EDIT",
                        "",
                        WS_TABSTOP
                            | WS_VSCROLL
                            | WS_BORDER
                            | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32,
                    ),
                    (5, "STATIC", "离线转写  ·  音频仅在本机处理", 0x4000),
                    (6, "BUTTON", "复制全文", WS_TABSTOP),
                    (7, "BUTTON", "导出 TXT", WS_TABSTOP),
                ] {
                    let ctrl = CreateWindowExW(
                        0,
                        wide(class).as_ptr(),
                        wide(title).as_ptr(),
                        WS_CHILD | WS_VISIBLE | style,
                        0,
                        0,
                        0,
                        0,
                        h,
                        id as HMENU,
                        GetModuleHandleW(null()),
                        null(),
                    );
                    SendMessageW(ctrl, WM_SETFONT, font as usize, 1);
                }
                for s in ["中文 · 简体", "中文 · 繁體"] {
                    SendDlgItemMessageW(h, 2, CB_ADDSTRING, 0, wide(s).as_ptr() as isize);
                }
                SendDlgItemMessageW(h, 2, CB_SETCURSEL, 0, 0);
                SendDlgItemMessageW(h, 4, EM_SETLIMITTEXT, 0x7ffffffe, 0);
                DragAcceptFiles(h, 1);
            }
            WM_GETMINMAXINFO => {
                (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                    x: scale(550),
                    y: scale(335),
                };
            }
            WM_SIZE => {
                let a = (l & 65535) as i32;
                let b = (l >> 16) as i32;
                for (id, x, y, width, height) in [
                    (1, 18, 16, 122, 36),
                    (2, 152, 19, 144, 180),
                    (3, 312, 22, 0, 26),
                    (4, 18, 68, 0, 0),
                    (5, 18, -47, -250, 28),
                    (6, -242, -54, 106, 36),
                    (7, -124, -54, 106, 36),
                ] {
                    let x = scale(x) + if x < 0 { a } else { 0 };
                    let y = scale(y) + if y < 0 { b } else { 0 };
                    MoveWindow(
                        GetDlgItem(h, id),
                        x,
                        y,
                        if width <= 0 {
                            a - x - scale(18) + scale(width)
                        } else {
                            scale(width)
                        },
                        if height == 0 {
                            b - y - scale(70)
                        } else {
                            scale(height)
                        },
                        1,
                    );
                }
            }
            WM_DROPFILES => {
                let mut buf = vec![0; 32768];
                let drop = w as HDROP;
                DragQueryFileW(drop, 0, buf.as_mut_ptr(), 32768);
                DragFinish(drop);
                start(h, path(&buf));
            }
            WM_COMMAND => match w & 65535 {
                1 => {
                    if BUSY.load(Relaxed) {
                        CANCEL.store(true, Relaxed);
                        label(h, 5, "正在取消…")
                    } else if let Some(p) = dialog(h, false) {
                        start(h, p)
                    }
                }
                6 | 7 => {
                    let n = GetWindowTextLengthW(edit);
                    if n == 0 {
                        label(h, 5, "暂无可导出的文字");
                        return 0;
                    }
                    if w & 65535 == 6 {
                        SendMessageW(edit, EM_SETSEL, 0, -1);
                        SendMessageW(edit, WM_COPY, 0, 0);
                        SendMessageW(edit, EM_SETSEL, usize::MAX, 0);
                        label(h, 5, "已复制全文")
                    } else if let Some(p) = dialog(h, true) {
                        let mut buf = vec![0; n as usize + 1];
                        GetWindowTextW(edit, buf.as_mut_ptr(), n + 1);
                        match std::fs::write(p, String::from_utf16_lossy(&buf[..n as usize])) {
                            Ok(()) => label(h, 5, "已保存 TXT"),
                            Err(e) => label(h, 5, &e.to_string()),
                        }
                    }
                }
                _ => {}
            },
            WM_TIMER => {
                let result = RESULT.lock().unwrap().take();
                if let Some(res) = result {
                    KillTimer(h, 1);
                    BUSY.store(false, Relaxed);
                    EnableWindow(GetDlgItem(h, 2), 1);
                    SendMessageW(edit, 0xcf, 0, 0);
                    label(h, 1, "选择音频");
                    if cancelled() {
                        label(h, 5, "已取消")
                    } else {
                        match res {
                            Ok(s) if s.is_empty() => label(h, 5, "未检测到语音"),
                            Ok(s) => {
                                label(h, 4, &s);
                                label(h, 5, &format!("转写完成  ·  {} 字", s.chars().count()))
                            }
                            Err(e) => {
                                label(h, 5, "转写失败");
                                MessageBoxW(
                                    h,
                                    wide(&e).as_ptr(),
                                    wide("TinyASR").as_ptr(),
                                    MB_ICONERROR,
                                );
                            }
                        }
                    }
                } else {
                    let s = SECS.load(Relaxed);
                    if s > 0 && !cancelled() {
                        label(h, 5, &format!("已处理  {:02}:{:02}", s / 60, s % 60))
                    }
                }
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(h, m, w, l),
        }
        0
    }
}
fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        let class = wide("TinyASRWindow");
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window),
            lpszClassName: class.as_ptr(),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as HBRUSH,
            ..zeroed()
        };
        RegisterClassW(&wc);
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("TinyASR  ·  离线转写").as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            scale(740),
            scale(500),
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            return;
        }
        if let Some(p) = std::env::args_os().nth(1) {
            start(h, p.into())
        }
        let mut msg = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(h, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}
