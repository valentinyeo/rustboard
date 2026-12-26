#![cfg_attr(windows, windows_subsystem = "windows")]

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use lightboard_rs::core::dib::{build_bmp_file, fit_no_upscale, parse_dib_size};
use lightboard_rs::core::history::{
    hash_bytes, truncate_utf8_safe, Entry, History, ImageFormat, ImageMeta, Item, DEFAULT_MAX_ITEMS,
};
use lightboard_rs::core::picker_model::{
    text_card_height, wrap_text_lines, ActiveTab, PickerState,
};
use lightboard_rs::core::privacy::should_record;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn run_self_test(data_dir: Option<PathBuf>) -> Result<String, String> {
    if !should_record(false, None) || should_record(true, Some(1)) || should_record(false, Some(0))
    {
        return Err("clipboard privacy policy failed".to_string());
    }
    let mut history = History::new(3);
    for i in 0..5 {
        history.push(Entry {
            ts_unix: i,
            item: Item::Text(format!("clip-{i}")),
            sticky: false,
        });
    }
    history.push(Entry {
        ts_unix: 99,
        item: Item::Text("pinned-secret-safe".to_string()),
        sticky: true,
    });
    if history.non_sticky_count() != 3 || history.sticky_count() != 1 {
        return Err("sticky capacity separation failed".to_string());
    }

    let mut picker = PickerState::default();
    picker.move_selection(&history, 1);
    picker.toggle_tab(&history);
    if picker.active_tab != ActiveTab::Pinned || picker.filtered_indices(&history).len() != 1 {
        return Err("picker tab switch failed".to_string());
    }

    let mut fake_dib = vec![0u8; 44];
    fake_dib[0..4].copy_from_slice(&40u32.to_le_bytes());
    fake_dib[4..8].copy_from_slice(&800i32.to_le_bytes());
    fake_dib[8..12].copy_from_slice(&600i32.to_le_bytes());
    let sz = parse_dib_size(&fake_dib).ok_or("parse_dib_size failed")?;
    let fitted = fit_no_upscale(sz.width, sz.height, 300, 104);
    if fitted.width > 300 || fitted.height > 104 {
        return Err("fit_no_upscale exceeded bounds".to_string());
    }
    let bmp = build_bmp_file(&fake_dib).ok_or("build_bmp_file failed")?;
    if &bmp[0..2] != b"BM" {
        return Err("bmp header invalid".to_string());
    }
    let wrapped = wrap_text_lines("hello world from lightboard rust rewrite", 16);
    if wrapped.is_empty() || text_card_height("hello", 336) < 40 {
        return Err("text wrapping/card height failed".to_string());
    }
    let _ = truncate_utf8_safe("ééé", 3);
    let _ = hash_bytes(&fake_dib);

    if let Some(dir) = data_dir {
        let hist_path = dir.join("history.bin");
        history.push(Entry {
            ts_unix: 100,
            item: Item::Image(ImageMeta {
                format: ImageFormat::DibV5,
                file_id: 1001,
                raw_size: fake_dib.len() as u32,
                content_hash: hash_bytes(&fake_dib),
            }),
            sticky: false,
        });
        history
            .save_atomic(&hist_path)
            .map_err(|e| format!("save_atomic failed: {e}"))?;
        let reloaded =
            History::load_file(&hist_path, 3).map_err(|e| format!("load_file failed: {e}"))?;
        if reloaded != history {
            return Err("history persistence roundtrip mismatch".to_string());
        }
        let leftover = fs::read_dir(&dir)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().contains(".tmp."));
        if leftover {
            return Err("leftover temp file after atomic save".to_string());
        }
    }

    Ok(format!(
        "self-test ok version={VERSION} max_items={DEFAULT_MAX_ITEMS} entries={}",
        history.len()
    ))
}

fn handle_cli_flags(args: &[String]) -> Option<ExitCode> {
    let first = args.first().map(String::as_str)?;
    match first {
        "--version" | "-V" => {
            println!("rustboard {VERSION}");
            Some(ExitCode::SUCCESS)
        }
        "--help" | "-h" => {
            println!(
                "rustboard {VERSION}\n\n\
                 Minimal low-overhead Windows clipboard history manager.\n\n\
                 Hotkeys: Win+V (primary), Ctrl+Alt+B, F8 (hook-free RegisterHotKey).\n\
                 Flags:\n  --version                 print version\n  \
                 --help                    show help\n  \
                 --doctor                  check runtime readiness\n  \
                 --self-test [--data-dir]  run headless core & persistence self-test"
            );
            Some(ExitCode::SUCCESS)
        }
        "--doctor" => {
            let platform = if cfg!(windows) {
                "windows"
            } else {
                "non-windows"
            };
            let data_dir = env::var("LOCALAPPDATA")
                .map(|p| PathBuf::from(p).join("lightboard"))
                .unwrap_or_else(|_| PathBuf::from(".lightboard"));
            println!(
                "ok version={VERSION} platform={platform} data_dir={} hook_free=true",
                data_dir.display()
            );
            Some(ExitCode::SUCCESS)
        }
        "--self-test" => {
            let data_dir = args
                .windows(2)
                .find(|w| w[0] == "--data-dir")
                .map(|w| PathBuf::from(&w[1]));
            match run_self_test(data_dir) {
                Ok(msg) => {
                    println!("{msg}");
                    Some(ExitCode::SUCCESS)
                }
                Err(err) => {
                    eprintln!("rustboard self-test failed: {err}");
                    Some(ExitCode::from(1))
                }
            }
        }
        _ => None,
    }
}

#[cfg(not(windows))]
fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Some(code) = handle_cli_flags(&args) {
        return code;
    }
    eprintln!("rustboard GUI runs on Windows. Pass --self-test or --doctor on Linux.");
    ExitCode::from(1)
}

#[cfg(windows)]
fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Some(code) = handle_cli_flags(&args) {
        return code;
    }
    win_app::run();
    ExitCode::SUCCESS
}

#[cfg(windows)]
mod win_app {
    use std::cell::RefCell;
    use std::env;
    use std::ffi::c_void;
    use std::fs;
    use std::path::PathBuf;
    use std::ptr::{null, null_mut};
    use std::time::{SystemTime, UNIX_EPOCH};

    use lightboard_rs::core::dib::{build_bmp_file, fit_no_upscale, parse_dib_size};
    use lightboard_rs::core::history::{
        hash_bytes, truncate_utf8_safe, Entry, History, ImageFormat, ImageMeta, Item,
        DEFAULT_MAX_ITEMS, MAX_IMAGE_BYTES, MAX_TEXT_BYTES,
    };
    use lightboard_rs::core::picker_model::{
        card_width_from_client, list_viewport_height, text_card_height,
        text_wrap_chars_for_card_width, wrap_text_lines, ActiveTab, PickerState, CARD_GAP,
        CARD_LEFT, IMAGE_FALLBACK_CARD_H, IMAGE_MAX_THUMB_H, IMAGE_MIN_CARD_H, IMAGE_PAD_V,
        IMAGE_SIDE_PAD, LIST_TOP, PAGE_SCROLL_OVERLAP_PX, TAB_Y, TEXT_LINE_H, TEXT_PAD_LEFT,
        WHEEL_SCROLL_PX,
    };
    use lightboard_rs::core::privacy::should_record;

    use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
        DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, EndPaint, FillRect,
        IntersectClipRect, InvalidateRect, RestoreDC, SaveDC, SelectObject, SetBkMode,
        SetTextColor, StretchDIBits, TextOutW, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HDC,
        HFONT, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
    };
    use windows_sys::Win32::System::DataExchange::{
        AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
        IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
        RemoveClipboardFormatListener, SetClipboardData,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT,
    };
    use windows_sys::Win32::System::Threading::{
        AttachThreadInput, GetCurrentProcess, GetCurrentThreadId, ProcessPowerThrottling,
        SetProcessInformation, Sleep, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
    };
    use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, RegisterHotKey, SendInput, SetFocus, UnregisterHotKey, INPUT, INPUT_0,
        INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_WIN,
        VK_B, VK_CONTROL, VK_DELETE, VK_DOWN, VK_ESCAPE, VK_F8, VK_J, VK_K, VK_LWIN, VK_MENU,
        VK_NEXT, VK_P, VK_PRIOR, VK_RETURN, VK_RWIN, VK_S, VK_TAB, VK_UP, VK_V, VK_X,
    };
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW,
        GetClientRect, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, IsWindowVisible,
        KillTimer, LoadCursorW, LoadIconW, PostMessageW, PostQuitMessage, RegisterClassExW,
        SetCoalescableTimer, SetForegroundWindow, ShowWindow, TranslateMessage, CW_USEDEFAULT,
        EVENT_SYSTEM_FOREGROUND, IDC_ARROW, MSG, SW_HIDE, SW_SHOW, WA_INACTIVE,
        WINEVENT_OUTOFCONTEXT, WM_ACTIVATE, WM_CLIPBOARDUPDATE, WM_CLOSE, WM_DESTROY, WM_HOTKEY,
        WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_MOUSEWHEEL, WM_PAINT, WM_TIMER, WNDCLASSEXW,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW,
    };

    const CF_DIB: u32 = 8;
    const CF_UNICODETEXT: u32 = 13;
    const CF_DIBV5: u32 = 17;

    const HOTKEY_ID_ALTB: i32 = 1;
    const HOTKEY_ID_F8: i32 = 2;
    const HOTKEY_ID_WINV: i32 = 3;
    const HOTKEY_POLL_TIMER_ID: usize = 10;
    const HOTKEY_POLL_INTERVAL_MS: u32 = 150;
    const HOTKEY_POLL_TOLERANCE_MS: u32 = 100;

    const COMPRESSION_FORMAT_LZNT1: u16 = 0x0002;
    const COMPRESSION_ENGINE_STANDARD: u16 = 0x0000;

    #[link(name = "ntdll")]
    extern "system" {
        fn RtlGetCompressionWorkSpaceSize(
            compression_format_and_engine: u16,
            compress_buffer_workspace_size: *mut u32,
            compress_fragment_workspace_size: *mut u32,
        ) -> i32;
        fn RtlCompressBuffer(
            compression_format_and_engine: u16,
            uncompressed_buffer: *const u8,
            uncompressed_buffer_size: u32,
            compressed_buffer: *mut u8,
            compressed_buffer_size: u32,
            uncompressed_chunk_size: u32,
            final_compressed_size: *mut u32,
            workspace: *mut c_void,
        ) -> i32;
        fn RtlDecompressBuffer(
            compression_format: u16,
            uncompressed_buffer: *mut u8,
            uncompressed_buffer_size: u32,
            compressed_buffer: *const u8,
            compressed_buffer_size: u32,
            final_uncompressed_size: *mut u32,
        ) -> i32;
    }

    fn rgb(r: u8, g: u8, b: u8) -> u32 {
        (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
    }

    fn to_wide(s: &str) -> Vec<u16> {
        let mut out: Vec<u16> = s.encode_utf16().collect();
        out.push(0);
        out
    }

    fn now_unix() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }

    fn now_millis() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }

    fn high_bit_set(v: i16) -> bool {
        (v as u16 & 0x8000) != 0
    }

    struct ImageStore {
        dir: PathBuf,
        next_id: i64,
        workspace: Vec<u8>,
    }

    impl ImageStore {
        fn new(dir: PathBuf) -> Self {
            let _ = fs::create_dir_all(&dir);
            let mut ws_size = 0u32;
            let mut frag_size = 0u32;
            let fmt = COMPRESSION_FORMAT_LZNT1 | COMPRESSION_ENGINE_STANDARD;
            let status =
                unsafe { RtlGetCompressionWorkSpaceSize(fmt, &mut ws_size, &mut frag_size) };
            let workspace = if status >= 0 && ws_size > 0 {
                vec![0u8; ws_size as usize]
            } else {
                Vec::new()
            };
            Self {
                dir,
                next_id: 0,
                workspace,
            }
        }

        fn next_file_id(&mut self) -> i64 {
            let ts = now_millis();
            self.next_id = (self.next_id + 1).max(ts);
            self.next_id
        }

        fn save(&mut self, raw: &[u8], file_id: i64) -> Option<u32> {
            if self.workspace.is_empty() {
                return None;
            }
            let _ = fs::create_dir_all(&self.dir);
            let comp_cap = raw.len() + raw.len() / 16 + 256;
            let mut comp_buf = vec![0u8; comp_cap];
            let mut final_size = 0u32;
            let fmt = COMPRESSION_FORMAT_LZNT1 | COMPRESSION_ENGINE_STANDARD;
            let status = unsafe {
                RtlCompressBuffer(
                    fmt,
                    raw.as_ptr(),
                    raw.len() as u32,
                    comp_buf.as_mut_ptr(),
                    comp_cap as u32,
                    4096,
                    &mut final_size,
                    self.workspace.as_mut_ptr().cast(),
                )
            };
            if status < 0 {
                return None;
            }
            let path = self.dir.join(format!("{file_id}.lz"));
            fs::write(path, &comp_buf[..final_size as usize]).ok()?;
            Some(final_size)
        }

        fn load(&self, file_id: i64, raw_size: u32) -> Option<Vec<u8>> {
            let path = self.dir.join(format!("{file_id}.lz"));
            let comp = fs::read(path).ok()?;
            let mut out = vec![0u8; raw_size as usize];
            let mut final_size = 0u32;
            let status = unsafe {
                RtlDecompressBuffer(
                    COMPRESSION_FORMAT_LZNT1,
                    out.as_mut_ptr(),
                    raw_size,
                    comp.as_ptr(),
                    comp.len() as u32,
                    &mut final_size,
                )
            };
            if status < 0 {
                return None;
            }
            out.truncate(final_size as usize);
            Some(out)
        }

        fn delete(&self, file_id: i64) {
            let _ = fs::remove_file(self.dir.join(format!("{file_id}.lz")));
        }
    }

    struct AppState {
        history: History,
        picker: PickerState,
        images: ImageStore,
        history_path: PathBuf,
        data_dir: PathBuf,
        message_hwnd: HWND,
        picker_hwnd: HWND,
        last_target_hwnd: HWND,
        ui_font: HFONT,
        ignore_updates: usize,
        hotkey_debounce: i64,
        winv_poll: bool,
        altb_poll: bool,
        f8_poll: bool,
    }

    thread_local! {
        static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
    }

    fn with_app<F, R>(f: F) -> Option<R>
    where
        F: FnOnce(&mut AppState) -> R,
    {
        APP.with(|cell| {
            let mut b = cell.try_borrow_mut().ok()?;
            Some(f(b.as_mut()?))
        })
    }

    enum PickerEffect {
        None,
        Show(HWND),
        Hide(HWND),
        Focus(HWND),
        Paste { picker: HWND, target: HWND },
        OpenPreview { picker: HWND, path: PathBuf },
    }

    unsafe fn apply_effect(effect: PickerEffect) {
        match effect {
            PickerEffect::None => {}
            PickerEffect::Show(picker) => {
                if picker.is_null() {
                    return;
                }
                let fg = GetForegroundWindow();
                InvalidateRect(picker, null(), 1);
                ShowWindow(picker, SW_SHOW);
                let my_tid = GetCurrentThreadId();
                if !fg.is_null() && fg != picker {
                    let fg_tid = GetWindowThreadProcessId(fg, null_mut());
                    if fg_tid != 0 && fg_tid != my_tid {
                        AttachThreadInput(my_tid, fg_tid, 1);
                        BringWindowToTop(picker);
                        SetForegroundWindow(picker);
                        SetFocus(picker);
                        AttachThreadInput(my_tid, fg_tid, 0);
                        return;
                    }
                }
                BringWindowToTop(picker);
                SetForegroundWindow(picker);
                SetFocus(picker);
            }
            PickerEffect::Hide(picker) => {
                if !picker.is_null() && IsWindowVisible(picker) != 0 {
                    ShowWindow(picker, SW_HIDE);
                }
            }
            PickerEffect::Focus(picker) => {
                if !picker.is_null() {
                    SetFocus(picker);
                }
            }
            PickerEffect::Paste { picker, target } => {
                if !picker.is_null() && IsWindowVisible(picker) != 0 {
                    ShowWindow(picker, SW_HIDE);
                }
                if !target.is_null() && target != picker {
                    SetForegroundWindow(target);
                    Sleep(140);
                }
                send_ctrl_v();
            }
            PickerEffect::OpenPreview { picker, path } => {
                if !picker.is_null() && IsWindowVisible(picker) != 0 {
                    ShowWindow(picker, SW_HIDE);
                }
                let verb = to_wide("open");
                let target = to_wide(&path.to_string_lossy());
                ShellExecuteW(
                    null_mut(),
                    verb.as_ptr(),
                    target.as_ptr(),
                    null(),
                    null(),
                    SW_SHOW,
                );
            }
        }
    }

    unsafe extern "system" fn foreground_event_proc(
        _hook: HWINEVENTHOOK,
        _event: u32,
        hwnd: HWND,
        _id_object: i32,
        _id_child: i32,
        _id_event_thread: u32,
        _dwms_event_time: u32,
    ) {
        if hwnd.is_null() {
            return;
        }
        with_app(|app| {
            if hwnd != app.picker_hwnd && hwnd != app.message_hwnd {
                app.last_target_hwnd = hwnd;
            }
        });
    }

    fn enable_eco_qos() {
        unsafe {
            let mut state = PROCESS_POWER_THROTTLING_STATE {
                Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
                ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
                StateMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            };
            SetProcessInformation(
                GetCurrentProcess(),
                ProcessPowerThrottling,
                (&mut state as *mut PROCESS_POWER_THROTTLING_STATE).cast(),
                std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            );
        }
    }

    fn apply_window_theme(hwnd: HWND) {
        unsafe {
            let dark: i32 = 1;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                (&dark as *const i32).cast(),
                std::mem::size_of::<i32>() as u32,
            );
            let corner: u32 = DWMWCP_ROUND as u32;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&corner as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            let caption: u32 = rgb(32, 32, 32);
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_COLOR as u32,
                (&caption as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            let text: u32 = rgb(255, 255, 255);
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_TEXT_COLOR as u32,
                (&text as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
        }
    }

    fn capture_clipboard(images: &mut ImageStore) -> Option<Entry> {
        unsafe {
            if OpenClipboard(null_mut()) == 0 {
                return None;
            }
            let exclude_name = to_wide("ExcludeClipboardContentFromMonitorProcessing");
            let history_name = to_wide("CanIncludeInClipboardHistory");
            let exclude_fmt = RegisterClipboardFormatW(exclude_name.as_ptr());
            let history_fmt = RegisterClipboardFormatW(history_name.as_ptr());
            let exclude_present = exclude_fmt != 0 && IsClipboardFormatAvailable(exclude_fmt) != 0;
            let mut can_include: Option<u32> = None;
            if history_fmt != 0 && IsClipboardFormatAvailable(history_fmt) != 0 {
                let h = GetClipboardData(history_fmt);
                if !h.is_null() && GlobalSize(h) >= 4 {
                    let ptr = GlobalLock(h);
                    if !ptr.is_null() {
                        let bytes = std::slice::from_raw_parts(ptr as *const u8, 4);
                        can_include =
                            Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]));
                        GlobalUnlock(h);
                    }
                }
            }
            if !should_record(exclude_present, can_include) {
                CloseClipboard();
                return None;
            }

            if IsClipboardFormatAvailable(CF_UNICODETEXT) != 0 {
                let h = GetClipboardData(CF_UNICODETEXT);
                if !h.is_null() {
                    let byte_size = GlobalSize(h);
                    if byte_size >= 2 {
                        let ptr = GlobalLock(h);
                        if !ptr.is_null() {
                            let cap = byte_size / 2;
                            let wide = std::slice::from_raw_parts(ptr as *const u16, cap);
                            let len = wide.iter().position(|&c| c == 0).unwrap_or(cap);
                            let text = String::from_utf16_lossy(&wide[..len]);
                            GlobalUnlock(h);
                            if !text.is_empty() {
                                CloseClipboard();
                                return Some(Entry {
                                    ts_unix: now_unix(),
                                    item: Item::Text(truncate_utf8_safe(&text, MAX_TEXT_BYTES)),
                                    sticky: false,
                                });
                            }
                        }
                    }
                }
            }

            for (fmt_id, kind) in [(CF_DIBV5, ImageFormat::DibV5), (CF_DIB, ImageFormat::Dib)] {
                if IsClipboardFormatAvailable(fmt_id) == 0 {
                    continue;
                }
                let h = GetClipboardData(fmt_id);
                if h.is_null() {
                    continue;
                }
                let raw_size = GlobalSize(h);
                if raw_size == 0 || raw_size > MAX_IMAGE_BYTES {
                    continue;
                }
                let ptr = GlobalLock(h);
                if ptr.is_null() {
                    continue;
                }
                let data = std::slice::from_raw_parts(ptr as *const u8, raw_size).to_vec();
                GlobalUnlock(h);
                CloseClipboard();

                let file_id = images.next_file_id();
                if images.save(&data, file_id).is_some() {
                    return Some(Entry {
                        ts_unix: now_unix(),
                        item: Item::Image(ImageMeta {
                            format: kind,
                            file_id,
                            raw_size: data.len() as u32,
                            content_hash: hash_bytes(&data),
                        }),
                        sticky: false,
                    });
                }
                return None;
            }

            CloseClipboard();
            None
        }
    }

    fn restore_to_clipboard(images: &ImageStore, entry: &Entry) -> bool {
        unsafe {
            if OpenClipboard(null_mut()) == 0 {
                return false;
            }
            if EmptyClipboard() == 0 {
                CloseClipboard();
                return false;
            }
            let ok = match &entry.item {
                Item::Text(text) => {
                    let wide = to_wide(text);
                    let bytes = wide.len() * 2;
                    let mem = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes);
                    if mem.is_null() {
                        false
                    } else {
                        let ptr = GlobalLock(mem);
                        if ptr.is_null() {
                            false
                        } else {
                            std::ptr::copy_nonoverlapping(
                                wide.as_ptr(),
                                ptr as *mut u16,
                                wide.len(),
                            );
                            GlobalUnlock(mem);
                            !SetClipboardData(CF_UNICODETEXT, mem).is_null()
                        }
                    }
                }
                Item::Image(meta) => {
                    if let Some(data) = images.load(meta.file_id, meta.raw_size) {
                        let mem = GlobalAlloc(GMEM_MOVEABLE, data.len());
                        if mem.is_null() {
                            false
                        } else {
                            let ptr = GlobalLock(mem);
                            if ptr.is_null() {
                                false
                            } else {
                                std::ptr::copy_nonoverlapping(
                                    data.as_ptr(),
                                    ptr as *mut u8,
                                    data.len(),
                                );
                                GlobalUnlock(mem);
                                let fmt = match meta.format {
                                    ImageFormat::DibV5 => CF_DIBV5,
                                    ImageFormat::Dib | ImageFormat::Bitmap => CF_DIB,
                                };
                                !SetClipboardData(fmt, mem).is_null()
                            }
                        }
                    } else {
                        false
                    }
                }
            };
            CloseClipboard();
            ok
        }
    }

    fn send_ctrl_v() {
        unsafe {
            let make_key = |vk: u16, flags: u32| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: 0,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            let inputs = [
                make_key(VK_CONTROL, 0),
                make_key(VK_V, 0),
                make_key(VK_V, KEYEVENTF_KEYUP),
                make_key(VK_CONTROL, KEYEVENTF_KEYUP),
            ];
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            );
        }
    }

    impl AppState {
        fn persist(&self) {
            if !self.history_path.as_os_str().is_empty() {
                let _ = self.history.save_atomic(&self.history_path);
            }
        }

        fn entry_card_height(&self, entry: &Entry, card_w: i32) -> i32 {
            match &entry.item {
                Item::Text(t) => text_card_height(t, card_w),
                Item::Image(img) => {
                    let Some(raw) = self.images.load(img.file_id, img.raw_size) else {
                        return IMAGE_FALLBACK_CARD_H;
                    };
                    let Some(sz) = parse_dib_size(&raw) else {
                        return IMAGE_FALLBACK_CARD_H;
                    };
                    let box_w = (card_w - IMAGE_SIDE_PAD * 2).max(1);
                    let fit = fit_no_upscale(sz.width, sz.height, box_w, IMAGE_MAX_THUMB_H);
                    (fit.height + IMAGE_PAD_V).max(IMAGE_MIN_CARD_H)
                }
            }
        }

        fn client_size(&self) -> (i32, i32) {
            unsafe {
                let mut rc = RECT {
                    left: 0,
                    top: 0,
                    right: 368,
                    bottom: 480,
                };
                if !self.picker_hwnd.is_null() {
                    GetClientRect(self.picker_hwnd, &mut rc);
                }
                (rc.right - rc.left, rc.bottom - rc.top)
            }
        }

        fn total_content_height(&self, card_w: i32) -> i32 {
            let indices = self.picker.filtered_indices(&self.history);
            let mut total = 0;
            for (i, &real_idx) in indices.iter().enumerate() {
                if i > 0 {
                    total += CARD_GAP;
                }
                total += self.entry_card_height(&self.history.entries()[real_idx], card_w);
            }
            total
        }

        fn clamp_view(&mut self) {
            self.picker.clamp_selection(&self.history);
            let (cw, ch) = self.client_size();
            let card_w = card_width_from_client(cw);
            let viewport_h = list_viewport_height(ch);
            let total_h = self.total_content_height(card_w);
            let max_scroll = (total_h - viewport_h).max(0);
            let view = self.picker.active_view_mut();
            view.scroll_px = view.scroll_px.clamp(0, max_scroll);
        }

        fn ensure_selection_visible(&mut self) {
            self.clamp_view();
            let indices = self.picker.filtered_indices(&self.history);
            if indices.is_empty() {
                return;
            }
            let (cw, ch) = self.client_size();
            let card_w = card_width_from_client(cw);
            let viewport_h = list_viewport_height(ch);
            if viewport_h <= 0 {
                return;
            }
            let sel = self
                .picker
                .active_view()
                .selected_from_newest
                .min(indices.len() - 1);
            let mut item_top = 0;
            let mut item_h = 0;
            for (i, &real_idx) in indices.iter().enumerate() {
                let h = self.entry_card_height(&self.history.entries()[real_idx], card_w);
                if i == sel {
                    item_h = h;
                    break;
                }
                item_top += h + CARD_GAP;
            }
            let view = self.picker.active_view_mut();
            if item_top < view.scroll_px {
                view.scroll_px = item_top;
            } else if item_top + item_h > view.scroll_px + viewport_h {
                view.scroll_px = item_top + item_h - viewport_h;
            }
            self.clamp_view();
        }

        fn prepare_hide(&self) -> PickerEffect {
            PickerEffect::Hide(self.picker_hwnd)
        }

        fn prepare_show(&mut self) -> PickerEffect {
            unsafe {
                let fg = GetForegroundWindow();
                if !fg.is_null() && fg != self.picker_hwnd && fg != self.message_hwnd {
                    self.last_target_hwnd = fg;
                }
            }
            self.picker.reset_active_view();
            PickerEffect::Show(self.picker_hwnd)
        }

        fn prepare_toggle(&mut self) -> PickerEffect {
            unsafe {
                if IsWindowVisible(self.picker_hwnd) != 0 {
                    self.prepare_hide()
                } else {
                    self.prepare_show()
                }
            }
        }

        fn prepare_paste(&mut self) -> PickerEffect {
            let Some(real_idx) = self.picker.selected_real_index(&self.history) else {
                return PickerEffect::None;
            };
            let entry = self.history.entries()[real_idx].clone();
            if !restore_to_clipboard(&self.images, &entry) {
                return PickerEffect::None;
            }
            self.ignore_updates = 1;
            PickerEffect::Paste {
                picker: self.picker_hwnd,
                target: self.last_target_hwnd,
            }
        }

        fn prepare_open_image(&self) -> PickerEffect {
            let Some(real_idx) = self.picker.selected_real_index(&self.history) else {
                return PickerEffect::None;
            };
            let Item::Image(meta) = &self.history.entries()[real_idx].item else {
                return PickerEffect::None;
            };
            let Some(raw) = self.images.load(meta.file_id, meta.raw_size) else {
                return PickerEffect::None;
            };
            let Some(bmp) = build_bmp_file(&raw) else {
                return PickerEffect::None;
            };
            let preview_path = self.data_dir.join("preview.bmp");
            if fs::write(&preview_path, &bmp).is_err() {
                return PickerEffect::None;
            }
            PickerEffect::OpenPreview {
                picker: self.picker_hwnd,
                path: preview_path,
            }
        }

        fn delete_selected(&mut self) {
            let Some(real_idx) = self.picker.selected_real_index(&self.history) else {
                return;
            };
            if let Some(removed) = self.history.remove_at(real_idx) {
                if let Item::Image(meta) = removed.item {
                    self.images.delete(meta.file_id);
                }
            }
            self.clamp_view();
            unsafe {
                InvalidateRect(self.picker_hwnd, null(), 1);
            }
            self.persist();
        }

        fn delete_all_non_sticky(&mut self) {
            for img in self.history.clear_non_sticky() {
                self.images.delete(img.file_id);
            }
            self.picker.history_view = Default::default();
            unsafe {
                InvalidateRect(self.picker_hwnd, null(), 1);
            }
            self.persist();
        }

        fn toggle_sticky(&mut self) {
            let Some(real_idx) = self.picker.selected_real_index(&self.history) else {
                return;
            };
            self.history.toggle_sticky(real_idx);
            self.clamp_view();
            unsafe {
                InvalidateRect(self.picker_hwnd, null(), 1);
            }
            self.persist();
        }
    }

    unsafe fn draw_utf8_line(hdc: HDC, x: i32, y: i32, text: &str) {
        let wide = to_wide(text);
        if wide.len() > 1 {
            TextOutW(hdc, x, y, wide.as_ptr(), (wide.len() - 1) as i32);
        }
    }

    unsafe fn draw_image_thumb(hdc: HDC, rc: RECT, data: &[u8]) {
        if data.len() < std::mem::size_of::<BITMAPINFOHEADER>() {
            return;
        }
        let Some(sz) = parse_dib_size(data) else {
            return;
        };
        let header = &*(data.as_ptr() as *const BITMAPINFOHEADER);
        let mut color_table = 0usize;
        if header.biBitCount <= 8 {
            let colors = if header.biClrUsed != 0 {
                header.biClrUsed
            } else {
                1u32 << header.biBitCount
            };
            color_table = colors as usize * 4;
        }
        let pixel_offset = header.biSize as usize + color_table;
        if pixel_offset >= data.len() {
            return;
        }
        let box_w = rc.right - rc.left;
        let box_h = rc.bottom - rc.top;
        let dst = fit_no_upscale(sz.width, sz.height, box_w, box_h);
        let x_off = rc.left + (box_w - dst.width) / 2;
        let y_off = rc.top + (box_h - dst.height) / 2;
        StretchDIBits(
            hdc,
            x_off,
            y_off,
            dst.width,
            dst.height,
            0,
            0,
            sz.width,
            sz.height,
            data.as_ptr().add(pixel_offset).cast(),
            data.as_ptr() as *const BITMAPINFO,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }

    unsafe fn paint_picker(app: &mut AppState, hwnd: HWND) {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        if hdc.is_null() {
            return;
        }
        if !app.ui_font.is_null() {
            SelectObject(hdc, app.ui_font);
        }
        let c_bg = rgb(32, 32, 32);
        let c_card = rgb(44, 44, 44);
        let c_card_sel = rgb(48, 48, 48);
        let c_accent = rgb(96, 205, 255);
        let c_text = rgb(255, 255, 255);
        let c_sub = rgb(157, 157, 157);
        let c_dim = rgb(100, 100, 100);

        let mut rc = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        GetClientRect(hwnd, &mut rc);
        let br_bg = CreateSolidBrush(c_bg);
        FillRect(hdc, &rc, br_bg);
        DeleteObject(br_bg);
        SetBkMode(hdc, TRANSPARENT as i32);

        SetTextColor(
            hdc,
            if app.picker.active_tab == ActiveTab::History {
                c_accent
            } else {
                c_sub
            },
        );
        draw_utf8_line(hdc, 16, TAB_Y, "History");
        SetTextColor(
            hdc,
            if app.picker.active_tab == ActiveTab::Pinned {
                c_accent
            } else {
                c_sub
            },
        );
        draw_utf8_line(hdc, 90, TAB_Y, "Pinned");
        let (ux, uw) = if app.picker.active_tab == ActiveTab::History {
            (16, 54)
        } else {
            (90, 48)
        };
        let underline = RECT {
            left: ux,
            top: TAB_Y + 18,
            right: ux + uw,
            bottom: TAB_Y + 20,
        };
        let br_acc = CreateSolidBrush(c_accent);
        FillRect(hdc, &underline, br_acc);
        DeleteObject(br_acc);

        app.clamp_view();
        let indices = app.picker.filtered_indices(&app.history);
        if indices.is_empty() {
            SetTextColor(hdc, c_sub);
            let msg = if app.picker.active_tab == ActiveTab::History {
                "Clipboard history is empty"
            } else {
                "No pinned entries"
            };
            draw_utf8_line(hdc, 16, LIST_TOP + 12, msg);
            draw_utf8_line(
                hdc,
                rc.right - 122,
                rc.bottom - 22,
                concat!("rustboard v", env!("CARGO_PKG_VERSION")),
            );
            EndPaint(hwnd, &ps);
            return;
        }

        let card_w = card_width_from_client(rc.right - rc.left);
        let viewport_h = list_viewport_height(rc.bottom - rc.top);
        let scroll_px = app.picker.active_view().scroll_px;
        let selected = app
            .picker
            .active_view()
            .selected_from_newest
            .min(indices.len() - 1);

        let saved = SaveDC(hdc);
        IntersectClipRect(hdc, 0, LIST_TOP, rc.right, LIST_TOP + viewport_h);
        let mut item_top = 0;
        for (i, &real_idx) in indices.iter().enumerate() {
            let entry = &app.history.entries()[real_idx];
            let card_h = app.entry_card_height(entry, card_w);
            let item_bottom = item_top + card_h;
            if item_bottom >= scroll_px && item_top <= scroll_px + viewport_h {
                let y = LIST_TOP + item_top - scroll_px;
                let row_rc = RECT {
                    left: CARD_LEFT,
                    top: y,
                    right: CARD_LEFT + card_w,
                    bottom: y + card_h,
                };
                let br = CreateSolidBrush(if i == selected { c_card_sel } else { c_card });
                FillRect(hdc, &row_rc, br);
                DeleteObject(br);
                if i == selected {
                    let bar_h = 20.min(card_h - 8);
                    let bar_top = y + (card_h - bar_h) / 2;
                    let acc_rc = RECT {
                        left: CARD_LEFT,
                        top: bar_top,
                        right: CARD_LEFT + 3,
                        bottom: bar_top + bar_h,
                    };
                    let b = CreateSolidBrush(c_accent);
                    FillRect(hdc, &acc_rc, b);
                    DeleteObject(b);
                }
                SetTextColor(hdc, if entry.sticky { c_accent } else { c_dim });
                draw_utf8_line(
                    hdc,
                    row_rc.right - 42,
                    row_rc.top + 4,
                    if entry.sticky { "●" } else { "○" },
                );
                SetTextColor(hdc, c_sub);
                draw_utf8_line(hdc, row_rc.right - 20, row_rc.top + 4, "×");
                match &entry.item {
                    Item::Text(text) => {
                        SetTextColor(hdc, c_text);
                        let wrap = text_wrap_chars_for_card_width(card_w);
                        for (li, line) in wrap_text_lines(text, wrap).iter().enumerate() {
                            draw_utf8_line(
                                hdc,
                                row_rc.left + TEXT_PAD_LEFT,
                                row_rc.top + 10 + (li as i32) * TEXT_LINE_H,
                                line,
                            );
                        }
                    }
                    Item::Image(meta) => {
                        let thumb_rc = RECT {
                            left: row_rc.left + IMAGE_SIDE_PAD,
                            top: row_rc.top + 8,
                            right: row_rc.right - IMAGE_SIDE_PAD,
                            bottom: row_rc.bottom - 8,
                        };
                        if let Some(raw) = app.images.load(meta.file_id, meta.raw_size) {
                            draw_image_thumb(hdc, thumb_rc, &raw);
                        } else {
                            SetTextColor(hdc, c_sub);
                            draw_utf8_line(hdc, thumb_rc.left, thumb_rc.top, "[image load failed]");
                        }
                    }
                }
            }
            item_top += card_h + CARD_GAP;
            if item_top > scroll_px + viewport_h {
                break;
            }
        }
        RestoreDC(hdc, saved);

        SetTextColor(hdc, c_sub);
        draw_utf8_line(
            hdc,
            rc.right - 122,
            rc.bottom - 22,
            concat!("rustboard v", env!("CARGO_PKG_VERSION")),
        );
        EndPaint(hwnd, &ps);
    }

    unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_HOTKEY => {
                if wp == HOTKEY_ID_ALTB as usize
                    || wp == HOTKEY_ID_F8 as usize
                    || wp == HOTKEY_ID_WINV as usize
                {
                    let eff = with_app(|app| {
                        let now = now_millis();
                        if now - app.hotkey_debounce >= 300 {
                            app.hotkey_debounce = now;
                            app.prepare_toggle()
                        } else {
                            PickerEffect::None
                        }
                    })
                    .unwrap_or(PickerEffect::None);
                    apply_effect(eff);
                }
                0
            }
            WM_CLIPBOARDUPDATE => {
                with_app(|app| {
                    if app.ignore_updates > 0 {
                        app.ignore_updates -= 1;
                        return;
                    }
                    if let Some(entry) = capture_clipboard(&mut app.images) {
                        let (_, evicted) = app.history.push(entry);
                        for img in evicted {
                            app.images.delete(img.file_id);
                        }
                        if IsWindowVisible(app.picker_hwnd) != 0 {
                            InvalidateRect(app.picker_hwnd, null(), 1);
                        }
                        app.persist();
                    }
                });
                0
            }
            WM_TIMER if wp == HOTKEY_POLL_TIMER_ID => {
                let eff = with_app(|app| {
                    let now = now_millis();
                    if now - app.hotkey_debounce < 300 {
                        return PickerEffect::None;
                    }
                    let triggered = (app.winv_poll
                        && (high_bit_set(GetAsyncKeyState(VK_LWIN as i32))
                            || high_bit_set(GetAsyncKeyState(VK_RWIN as i32)))
                        && high_bit_set(GetAsyncKeyState(VK_V as i32)))
                        || (app.altb_poll
                            && high_bit_set(GetAsyncKeyState(VK_CONTROL as i32))
                            && high_bit_set(GetAsyncKeyState(VK_MENU as i32))
                            && high_bit_set(GetAsyncKeyState(VK_B as i32)))
                        || (app.f8_poll && high_bit_set(GetAsyncKeyState(VK_F8 as i32)));
                    if triggered {
                        app.hotkey_debounce = now;
                        app.prepare_toggle()
                    } else {
                        PickerEffect::None
                    }
                })
                .unwrap_or(PickerEffect::None);
                apply_effect(eff);
                0
            }
            WM_ACTIVATE => {
                let (handled, eff) = with_app(|app| {
                    if hwnd == app.picker_hwnd {
                        let eff = if (wp & 0xFFFF) == WA_INACTIVE as usize {
                            app.prepare_hide()
                        } else {
                            PickerEffect::Focus(app.picker_hwnd)
                        };
                        (true, eff)
                    } else {
                        (false, PickerEffect::None)
                    }
                })
                .unwrap_or((false, PickerEffect::None));
                apply_effect(eff);
                if handled {
                    0
                } else {
                    DefWindowProcW(hwnd, msg, wp, lp)
                }
            }
            WM_KILLFOCUS => {
                let (handled, eff) = with_app(|app| {
                    if hwnd == app.picker_hwnd {
                        (true, app.prepare_hide())
                    } else {
                        (false, PickerEffect::None)
                    }
                })
                .unwrap_or((false, PickerEffect::None));
                apply_effect(eff);
                if handled {
                    0
                } else {
                    DefWindowProcW(hwnd, msg, wp, lp)
                }
            }
            WM_KEYDOWN => {
                let (handled, eff) = with_app(|app| {
                    if hwnd != app.picker_hwnd {
                        return (false, PickerEffect::None);
                    }
                    let ctrl = high_bit_set(GetAsyncKeyState(VK_CONTROL as i32));
                    let eff = match wp as u16 {
                        x if x == VK_ESCAPE => app.prepare_hide(),
                        x if x == VK_UP || x == VK_K => {
                            app.picker.move_selection(&app.history, -1);
                            app.ensure_selection_visible();
                            InvalidateRect(app.picker_hwnd, null(), 1);
                            PickerEffect::None
                        }
                        x if x == VK_DOWN || x == VK_J => {
                            app.picker.move_selection(&app.history, 1);
                            app.ensure_selection_visible();
                            InvalidateRect(app.picker_hwnd, null(), 1);
                            PickerEffect::None
                        }
                        x if x == VK_RETURN => {
                            if ctrl {
                                app.prepare_open_image()
                            } else {
                                app.prepare_paste()
                            }
                        }
                        x if x == VK_PRIOR || x == VK_NEXT => {
                            let (_, ch) = app.client_size();
                            let amount = (list_viewport_height(ch) - PAGE_SCROLL_OVERLAP_PX)
                                .max(WHEEL_SCROLL_PX);
                            let delta = if x == VK_PRIOR { -amount } else { amount };
                            app.picker.active_view_mut().scroll_px += delta;
                            app.clamp_view();
                            InvalidateRect(app.picker_hwnd, null(), 1);
                            PickerEffect::None
                        }
                        x if x == VK_DELETE => {
                            if ctrl && app.picker.active_tab == ActiveTab::History {
                                app.delete_all_non_sticky();
                            } else {
                                app.delete_selected();
                            }
                            PickerEffect::None
                        }
                        x if x == VK_X => {
                            app.delete_selected();
                            PickerEffect::None
                        }
                        x if x == VK_S || x == VK_P => {
                            app.toggle_sticky();
                            PickerEffect::None
                        }
                        x if x == VK_TAB => {
                            app.picker.toggle_tab(&app.history);
                            app.clamp_view();
                            InvalidateRect(app.picker_hwnd, null(), 1);
                            PickerEffect::None
                        }
                        _ => PickerEffect::None,
                    };
                    (true, eff)
                })
                .unwrap_or((false, PickerEffect::None));
                apply_effect(eff);
                if handled {
                    0
                } else {
                    DefWindowProcW(hwnd, msg, wp, lp)
                }
            }
            WM_LBUTTONDOWN => {
                let click_x = (lp as usize & 0xFFFF) as u16 as i16 as i32;
                let click_y = ((lp as usize >> 16) & 0xFFFF) as u16 as i16 as i32;
                let (handled, eff) = with_app(|app| {
                    if hwnd != app.picker_hwnd {
                        return (false, PickerEffect::None);
                    }
                    if (TAB_Y..LIST_TOP).contains(&click_y) {
                        if (16..80).contains(&click_x) {
                            app.picker.switch_tab(ActiveTab::History, &app.history);
                            app.clamp_view();
                            InvalidateRect(app.picker_hwnd, null(), 1);
                        } else if (80..150).contains(&click_x) {
                            app.picker.switch_tab(ActiveTab::Pinned, &app.history);
                            app.clamp_view();
                            InvalidateRect(app.picker_hwnd, null(), 1);
                        }
                        return (true, PickerEffect::None);
                    }
                    let (cw, ch) = app.client_size();
                    let viewport_h = list_viewport_height(ch);
                    let card_w = card_width_from_client(cw);
                    let card_right = CARD_LEFT + card_w;
                    if click_y < LIST_TOP
                        || click_y >= LIST_TOP + viewport_h
                        || click_x < CARD_LEFT
                        || click_x > card_right
                    {
                        return (true, PickerEffect::None);
                    }
                    let list_y = click_y - LIST_TOP + app.picker.active_view().scroll_px;
                    let indices = app.picker.filtered_indices(&app.history);
                    let mut item_top = 0;
                    let mut eff = PickerEffect::None;
                    for (i, &real_idx) in indices.iter().enumerate() {
                        let card_h =
                            app.entry_card_height(&app.history.entries()[real_idx], card_w);
                        if list_y >= item_top && list_y < item_top + card_h {
                            let local_y = list_y - item_top;
                            app.picker.active_view_mut().selected_from_newest = i;
                            if click_x >= card_right - 28
                                && click_x <= card_right - 4
                                && local_y < 24
                            {
                                app.delete_selected();
                            } else if click_x >= card_right - 52
                                && click_x < card_right - 28
                                && local_y < 24
                            {
                                app.toggle_sticky();
                            } else {
                                app.ensure_selection_visible();
                                InvalidateRect(app.picker_hwnd, null(), 1);
                                eff = app.prepare_paste();
                            }
                            break;
                        }
                        item_top += card_h + CARD_GAP;
                    }
                    (true, eff)
                })
                .unwrap_or((false, PickerEffect::None));
                apply_effect(eff);
                if handled {
                    0
                } else {
                    DefWindowProcW(hwnd, msg, wp, lp)
                }
            }
            WM_MOUSEWHEEL => {
                let delta = ((wp >> 16) & 0xFFFF) as u16 as i16;
                with_app(|app| {
                    if IsWindowVisible(app.picker_hwnd) != 0 {
                        let steps = ((delta as i32).abs() / 120).max(1);
                        let shift = if delta > 0 {
                            -(steps * WHEEL_SCROLL_PX)
                        } else {
                            steps * WHEEL_SCROLL_PX
                        };
                        app.picker.active_view_mut().scroll_px += shift;
                        app.clamp_view();
                        InvalidateRect(app.picker_hwnd, null(), 1);
                    }
                });
                0
            }
            WM_PAINT => {
                let handled = with_app(|app| {
                    if hwnd == app.picker_hwnd {
                        paint_picker(app, hwnd);
                        true
                    } else {
                        false
                    }
                })
                .unwrap_or(false);
                if handled {
                    0
                } else {
                    DefWindowProcW(hwnd, msg, wp, lp)
                }
            }
            WM_CLOSE => {
                let (handled, eff) = with_app(|app| {
                    if hwnd == app.picker_hwnd {
                        (true, app.prepare_hide())
                    } else {
                        (false, PickerEffect::None)
                    }
                })
                .unwrap_or((false, PickerEffect::None));
                apply_effect(eff);
                if handled {
                    0
                } else {
                    DefWindowProcW(hwnd, msg, wp, lp)
                }
            }
            WM_DESTROY => {
                with_app(|app| {
                    if hwnd == app.message_hwnd {
                        app.persist();
                        PostQuitMessage(0);
                    }
                });
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    pub fn run() {
        let data_dir = env::var("LOCALAPPDATA")
            .map(|p| PathBuf::from(p).join("lightboard"))
            .unwrap_or_else(|_| PathBuf::from(".lightboard"));
        let _ = fs::create_dir_all(&data_dir);
        let history_path = data_dir.join("history.bin");
        let history = History::load_file(&history_path, DEFAULT_MAX_ITEMS)
            .unwrap_or_else(|_| History::new(DEFAULT_MAX_ITEMS));
        let images = ImageStore::new(data_dir.join("images"));

        unsafe {
            let hinst = GetModuleHandleW(null());
            let msg_cls = to_wide("lightboard_msg");
            let pick_cls = to_wide("lightboard_picker");
            let win_name = to_wide("rustboard");
            let pick_title = to_wide("RustBoard");

            let existing = FindWindowW(msg_cls.as_ptr(), null());
            if !existing.is_null() {
                PostMessageW(existing, WM_HOTKEY, HOTKEY_ID_WINV as usize, 0);
                return;
            }

            let wc_msg = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: null_mut(),
                hCursor: null_mut(),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: msg_cls.as_ptr(),
                hIconSm: null_mut(),
            };
            if RegisterClassExW(&wc_msg) == 0 {
                return;
            }
            let app_icon = LoadIconW(hinst, std::ptr::without_provenance::<u16>(1));
            let wc_pick = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: app_icon,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: pick_cls.as_ptr(),
                hIconSm: app_icon,
            };
            if RegisterClassExW(&wc_pick) == 0 {
                return;
            }

            let message_hwnd = CreateWindowExW(
                0,
                msg_cls.as_ptr(),
                win_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                hinst,
                null(),
            );
            let picker_hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                pick_cls.as_ptr(),
                pick_title.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                368,
                480,
                null_mut(),
                null_mut(),
                hinst,
                null(),
            );
            if message_hwnd.is_null() || picker_hwnd.is_null() {
                return;
            }
            ShowWindow(picker_hwnd, SW_HIDE);
            apply_window_theme(picker_hwnd);
            let face = to_wide("Segoe UI Variable");
            let ui_font = CreateFontW(-14, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, face.as_ptr());

            let winv_ok = RegisterHotKey(
                message_hwnd,
                HOTKEY_ID_WINV,
                MOD_WIN | MOD_NOREPEAT,
                VK_V as u32,
            ) != 0;
            let altb_ok = RegisterHotKey(
                message_hwnd,
                HOTKEY_ID_ALTB,
                MOD_CONTROL | MOD_ALT,
                VK_B as u32,
            ) != 0;
            let f8_ok = RegisterHotKey(message_hwnd, HOTKEY_ID_F8, 0, VK_F8 as u32) != 0;
            let _ = GetLastError();

            APP.with(|cell| {
                *cell.borrow_mut() = Some(AppState {
                    history,
                    picker: PickerState::default(),
                    images,
                    history_path,
                    data_dir,
                    message_hwnd,
                    picker_hwnd,
                    last_target_hwnd: null_mut(),
                    ui_font,
                    ignore_updates: 0,
                    hotkey_debounce: 0,
                    winv_poll: !winv_ok,
                    altb_poll: !altb_ok,
                    f8_poll: !f8_ok,
                });
            });

            if AddClipboardFormatListener(message_hwnd) == 0 {
                return;
            }
            enable_eco_qos();

            let hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                null_mut(),
                Some(foreground_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            let poll_started = !winv_ok || !altb_ok || !f8_ok;
            if poll_started {
                SetCoalescableTimer(
                    message_hwnd,
                    HOTKEY_POLL_TIMER_ID,
                    HOTKEY_POLL_INTERVAL_MS,
                    None,
                    HOTKEY_POLL_TOLERANCE_MS,
                );
            }

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if poll_started {
                KillTimer(message_hwnd, HOTKEY_POLL_TIMER_ID);
            }
            if !hook.is_null() {
                UnhookWinEvent(hook);
            }
            RemoveClipboardFormatListener(message_hwnd);
            if winv_ok {
                UnregisterHotKey(message_hwnd, HOTKEY_ID_WINV);
            }
            if altb_ok {
                UnregisterHotKey(message_hwnd, HOTKEY_ID_ALTB);
            }
            if f8_ok {
                UnregisterHotKey(message_hwnd, HOTKEY_ID_F8);
            }
            if !ui_font.is_null() {
                DeleteObject(ui_font);
            }
        }
    }
}
