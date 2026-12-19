//! Always-on-top mini timer.
//!
//! On Windows the mini timer is a plain Win32 window painted with GDI and GDI+ instead of a
//! WebView. It is meant to float beside other apps all day, and a WebView2 window would keep a
//! whole Chromium process set (browser, GPU, renderer and utility processes) alive just for it,
//! while this window costs the tempo process a few hundred KiB.

#[cfg(windows)]
pub(crate) use native::{listen_for_changes, toggle};

/// Opens the mini timer when it is closed and closes it when it is open; returns whether it is
/// open afterwards.
#[cfg(not(windows))]
pub(crate) fn toggle(_app: &tauri::AppHandle) -> bool {
    false
}

#[cfg(not(windows))]
pub(crate) fn listen_for_changes(_app: &tauri::AppHandle) {}

#[cfg(windows)]
mod native {
    use std::cell::{Cell, OnceCell, RefCell};
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::sync::{Mutex, Once};

    use tauri::{AppHandle, Emitter, Listener, Manager};
    use tempo_core::{current_timestamp_ms, AppTheme, TimeEntry, UpdateTimeEntryInput};
    use windows::core::{w, HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{
        COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
    };
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontIndirectW,
        CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, FrameRect, GetDC,
        GetStockObject, GetTextMetricsW, InvalidateRect, MonitorFromPoint, RedrawWindow, ReleaseDC,
        ScreenToClient, SelectObject, SetBkColor, SetBkMode, SetTextColor, CLEARTYPE_QUALITY,
        DEFAULT_CHARSET, DRAW_TEXT_FORMAT, DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT,
        DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FONT_WEIGHT, FW_MEDIUM, FW_NORMAL, FW_SEMIBOLD,
        HBRUSH, HDC, HFONT, LOGFONTW, MONITOR_DEFAULTTONULL, NULL_BRUSH, PAINTSTRUCT,
        RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE, SRCCOPY, TEXTMETRICW, TRANSPARENT,
    };
    use windows::Win32::Graphics::GdiPlus::{
        FillModeAlternate, GdipAddPathArc, GdipClosePathFigure, GdipCreateFromHDC,
        GdipCreateLineBrush, GdipCreatePath, GdipCreatePen1, GdipCreateSolidFill, GdipDeleteBrush,
        GdipDeleteGraphics, GdipDeletePath, GdipDeletePen, GdipDrawEllipse, GdipDrawPath,
        GdipFillEllipse, GdipFillPath, GdipFillPolygon, GdipFillRectangle, GdipSetPixelOffsetMode,
        GdipSetSmoothingMode, GdiplusShutdown, GdiplusStartup, GdiplusStartupInput, GpBrush,
        GpGraphics, GpPath, GpPen, Ok as GDIPLUS_OK, PixelOffsetModeHalf, PointF,
        SmoothingModeAntiAlias, UnitPixel, WrapModeTileFlipX,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::SystemServices::{SS_CENTERIMAGE, SS_NOPREFIX, SS_RIGHT};
    use windows::Win32::UI::Accessibility::{CAccPropServices, IAccPropServices, PROPID_ACC_NAME};
    use windows::Win32::UI::Controls::{
        DRAWITEMSTRUCT, EM_GETRECT, EM_SETMARGINS, EM_SETSEL, ODS_FOCUS, ODS_NOFOCUSRECT,
        ODS_SELECTED, TOOLTIPS_CLASSW, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW,
        TTM_UPDATETIPTEXTW, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW, WM_MOUSELEAVE,
    };
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetFocus, GetKeyState, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_RETURN,
        VK_SHIFT, VK_TAB,
    };
    use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};
    use windows::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect,
        GetDlgCtrlID, GetParent, GetWindowLongPtrW, GetWindowLongW, GetWindowRect,
        GetWindowTextLengthW, GetWindowTextW, HideCaret, KillTimer, LoadCursorW, MoveWindow,
        PostMessageW, RegisterClassExW, SendMessageW, SetForegroundWindow, SetTimer,
        SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowCaret, ShowWindow,
        SystemParametersInfoW, BM_CLICK, BN_CLICKED, BS_OWNERDRAW, CHILDID_SELF, CREATESTRUCTW,
        CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, EN_CHANGE, EN_KILLFOCUS, ES_AUTOHSCROLL,
        GWLP_USERDATA, GWLP_WNDPROC, GWL_EXSTYLE, HMENU, HTCAPTION, HTCLIENT, HWND_NOTOPMOST,
        HWND_TOPMOST, IDC_ARROW, OBJID_CLIENT, SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_NOZORDER, SW_SHOW, SW_SHOWNORMAL, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
        UISF_HIDEFOCUS, UIS_CLEAR, UIS_SET, WINDOW_EX_STYLE, WINDOW_STYLE, WM_ACTIVATE, WM_APP,
        WM_CHANGEUISTATE, WM_CHAR, WM_CLOSE, WM_COMMAND, WM_CTLCOLORBTN, WM_CTLCOLOREDIT,
        WM_CTLCOLORSTATIC, WM_DESTROY, WM_DPICHANGED, WM_DRAWITEM, WM_ERASEBKGND, WM_KEYDOWN,
        WM_MOUSEMOVE, WM_NCCREATE, WM_NCDESTROY, WM_NCHITTEST, WM_PAINT, WM_SETFONT, WM_TIMER,
        WNDCLASSEXW, WNDPROC, WS_CHILD, WS_CLIPCHILDREN, WS_EX_TOPMOST, WS_POPUP, WS_TABSTOP,
        WS_VISIBLE,
    };

    use crate::tray::focus_main_window;
    use crate::{
        notify_timer_started, stop_timer_and_notify, update_time_entry_and_notify, AppState,
        EVENT_ENTRIES_CHANGED, EVENT_SETTINGS_CHANGED, EVENT_TIMER_CHANGED,
    };

    const CLASS_NAME: PCWSTR = w!("tempo.MiniTimer");
    const WM_APP_REFRESH: u32 = WM_APP + 1;
    const WM_APP_SUBMIT: u32 = WM_APP + 2;
    const TICK_TIMER_ID: usize = 1;

    const ID_PIN: i32 = 101;
    const ID_MAIN: i32 = 102;
    const ID_CLOSE: i32 = 103;
    const ID_EDIT: i32 = 104;
    const ID_TOGGLE: i32 = 105;
    const ID_TIME: i32 = 106;

    const PLACEHOLDER: &str = "작업 입력...";
    const EDIT_LABEL: PCWSTR = w!("작업 입력");
    const PIN_ON_LABEL: &str = "항상 위 해제";
    const PIN_OFF_LABEL: &str = "항상 위 고정";
    const MAIN_LABEL: &str = "메인 창";
    const CLOSE_LABEL: &str = "닫기";
    const START_LABEL: &str = "Start timer";
    const STOP_LABEL: &str = "Stop timer";

    // Segoe MDL2 Assets glyphs (bundled with Windows 10 and 11).
    const GLYPH_GRIP: &str = "\u{E76F}";
    const GLYPH_PIN: &str = "\u{E718}";
    const GLYPH_UNPIN: &str = "\u{E77A}";
    const GLYPH_OPEN_MAIN: &str = "\u{E740}";
    const GLYPH_CLOSE: &str = "\u{E8BB}";

    /// Logical (96 DPI) window size, matching the former WebView mini timer.
    const WIDTH: i32 = 360;
    const HEIGHT: i32 = 96;

    /// The live window, so commands and event listeners on other threads can reach it.
    static WINDOW: AtomicIsize = AtomicIsize::new(0);
    /// Coalesces bursts of change events (a stop emits two or three) into one reload.
    static REFRESH_PENDING: AtomicBool = AtomicBool::new(false);
    /// Where the user last left the window during this session.
    static LAST_POSITION: Mutex<Option<(i32, i32)>> = Mutex::new(None);
    static REGISTER_CLASS: Once = Once::new();

    // -------------------------------------------------------------------------------------
    // Public entry points (any thread)
    // -------------------------------------------------------------------------------------

    pub(crate) fn toggle(app: &AppHandle) -> bool {
        let open = current_window().is_none();
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || unsafe {
            match current_window() {
                Some(hwnd) if open => {
                    let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
                    let _ = SetForegroundWindow(hwnd);
                }
                Some(hwnd) => {
                    let _ = DestroyWindow(hwnd);
                }
                None if open => {
                    let _ = create_window(&handle);
                }
                None => {}
            }
        });
        open
    }

    /// Mirrors the backend events the mini timer has to follow: the running timer, edits to
    /// entries (description, project) and settings (theme, always on top).
    pub(crate) fn listen_for_changes(app: &AppHandle) {
        for event in [
            EVENT_TIMER_CHANGED,
            EVENT_ENTRIES_CHANGED,
            EVENT_SETTINGS_CHANGED,
        ] {
            app.listen_any(event, |_| request_refresh());
        }
    }

    fn request_refresh() {
        let Some(hwnd) = current_window() else {
            return;
        };
        if !REFRESH_PENDING.swap(true, Ordering::AcqRel) {
            let posted = unsafe { PostMessageW(Some(hwnd), WM_APP_REFRESH, WPARAM(0), LPARAM(0)) };
            if posted.is_err() {
                REFRESH_PENDING.store(false, Ordering::Release);
            }
        }
    }

    fn current_window() -> Option<HWND> {
        let raw = WINDOW.load(Ordering::Acquire);
        (raw != 0).then_some(HWND(raw as *mut c_void))
    }

    // -------------------------------------------------------------------------------------
    // Theme and layout
    // -------------------------------------------------------------------------------------

    /// `0xRRGGBB` colors taken from the theme tokens in `src/index.css`, with translucent
    /// tokens pre-blended over the surface they sit on.
    struct Palette {
        bg: u32,
        header: u32,
        header_line: u32,
        text: u32,
        secondary: u32,
        muted: u32,
        faint: u32,
        chip: u32,
        hover: u32,
        border: u32,
        border_running: u32,
        accent: u32,
        accent_hover: u32,
        danger: u32,
        danger_hover: u32,
        danger_text: u32,
        danger_soft: u32,
        pin_active: u32,
        focus: u32,
    }

    const DARK: Palette = Palette {
        bg: 0x2b2f3d,
        header: 0x242733,
        header_line: 0x363843,
        text: 0xf2f4f8,
        secondary: 0xcbd0dc,
        muted: 0x969db0,
        faint: 0x6f768a,
        chip: 0x333641,
        hover: 0x3e414b,
        border: 0x464a56,
        border_running: 0x713549,
        accent: 0x6366f1,
        accent_hover: 0x818cf8,
        danger: 0xf43f5e,
        danger_hover: 0xfb7185,
        danger_text: 0xfda4af,
        danger_soft: 0x4e2c3c,
        pin_active: 0x818cf8,
        focus: 0x818cf8,
    };

    const LIGHT: Palette = Palette {
        bg: 0xffffff,
        header: 0xf4f5f9,
        header_line: 0xe2e3e8,
        text: 0x18181b,
        secondary: 0x3f3f46,
        muted: 0x64748b,
        faint: 0x94a3b8,
        chip: 0xe7e9ee,
        hover: 0xdddfe4,
        border: 0xe0e1e3,
        border_running: 0xfbbcc7,
        accent: 0x6366f1,
        accent_hover: 0x818cf8,
        danger: 0xf43f5e,
        danger_hover: 0xfb7185,
        danger_text: 0xe11d48,
        danger_soft: 0xf4dae2,
        pin_active: 0x4f46e5,
        focus: 0x4f46e5,
    };

    fn colorref(rgb: u32) -> COLORREF {
        COLORREF(((rgb & 0xff) << 16) | (rgb & 0xff00) | ((rgb >> 16) & 0xff))
    }

    fn argb(rgb: u32) -> u32 {
        0xff00_0000 | rgb
    }

    fn parse_hex_color(raw: &str) -> Option<u32> {
        let hex = raw.trim().strip_prefix('#')?;
        (hex.len() == 6).then(|| u32::from_str_radix(hex, 16).ok())?
    }

    fn scale(value: i32, dpi: u32) -> i32 {
        (value * dpi as i32 + 48) / 96
    }

    fn format_hms(ms: i64) -> String {
        let total = ms.max(0) / 1_000;
        format!(
            "{:02}:{:02}:{:02}",
            total / 3_600,
            (total % 3_600) / 60,
            total % 60
        )
    }

    struct Layout {
        header_height: i32,
        pin: RECT,
        main: RECT,
        close: RECT,
        edit: RECT,
        time: RECT,
        toggle: RECT,
    }

    /// Physical layout for a DPI, from the logical 360x96 design: a 28px header with three
    /// 20px buttons, then the task input, the elapsed time and a 32px start/stop circle (its
    /// button is 2px larger on each side to leave room for the focus ring).
    fn layout(dpi: u32, edit_height: i32) -> Layout {
        let r = |left, top, right, bottom| RECT {
            left: scale(left, dpi),
            top: scale(top, dpi),
            right: scale(right, dpi),
            bottom: scale(bottom, dpi),
        };
        let body_mid = scale(62, dpi);
        let edit_top = body_mid - edit_height / 2;
        Layout {
            header_height: scale(28, dpi),
            pin: r(286, 4, 306, 24),
            main: r(308, 4, 328, 24),
            close: r(330, 4, 350, 24),
            edit: RECT {
                left: scale(12, dpi),
                top: edit_top,
                right: scale(226, dpi),
                bottom: edit_top + edit_height,
            },
            time: r(236, 50, 306, 74),
            toggle: r(314, 44, 350, 80),
        }
    }

    struct Fonts {
        title: HFONT,
        chip: HFONT,
        input: HFONT,
        time: HFONT,
        icon: HFONT,
        input_line_height: i32,
    }

    impl Fonts {
        unsafe fn new(dpi: u32) -> Self {
            let input = create_font("Segoe UI", 13, FW_MEDIUM, dpi);
            Self {
                title: create_font("Segoe UI", 11, FW_SEMIBOLD, dpi),
                chip: create_font("Segoe UI", 10, FW_NORMAL, dpi),
                input,
                time: create_font("Consolas", 15, FW_SEMIBOLD, dpi),
                icon: create_font("Segoe MDL2 Assets", 12, FW_NORMAL, dpi),
                input_line_height: line_height(input),
            }
        }
    }

    impl Drop for Fonts {
        fn drop(&mut self) {
            unsafe {
                for font in [self.title, self.chip, self.input, self.time, self.icon] {
                    let _ = DeleteObject(font.into());
                }
            }
        }
    }

    unsafe fn create_font(face: &str, px: i32, weight: FONT_WEIGHT, dpi: u32) -> HFONT {
        let mut logfont = LOGFONTW {
            lfHeight: -scale(px, dpi),
            lfWeight: weight.0 as i32,
            lfCharSet: DEFAULT_CHARSET,
            lfQuality: CLEARTYPE_QUALITY,
            ..Default::default()
        };
        for (slot, unit) in logfont
            .lfFaceName
            .iter_mut()
            .zip(face.encode_utf16().take(31))
        {
            *slot = unit;
        }
        CreateFontIndirectW(&logfont)
    }

    unsafe fn line_height(font: HFONT) -> i32 {
        let hdc = GetDC(None);
        let previous = SelectObject(hdc, font.into());
        let mut metrics = TEXTMETRICW::default();
        let _ = GetTextMetricsW(hdc, &mut metrics);
        SelectObject(hdc, previous);
        ReleaseDC(None, hdc);
        metrics.tmHeight
    }

    // -------------------------------------------------------------------------------------
    // Window state
    // -------------------------------------------------------------------------------------

    #[derive(Clone, Copy, Default)]
    struct Controls {
        pin: HWND,
        main: HWND,
        close: HWND,
        edit: HWND,
        time: HWND,
        toggle: HWND,
        tooltip: HWND,
    }

    struct ProjectChip {
        name: String,
        color: u32,
    }

    struct View {
        running: Option<TimeEntry>,
        project: Option<ProjectChip>,
        theme: AppTheme,
        always_on_top: bool,
        dpi: u32,
        fonts: Fonts,
        bg_brush: HBRUSH,
        /// Windows 11 draws the rounded border itself in the color we hand it.
        dwm_border: bool,
    }

    impl View {
        fn palette(&self) -> &'static Palette {
            match self.theme {
                AppTheme::Dark => &DARK,
                AppTheme::Light => &LIGHT,
            }
        }

        fn edit_height(&self) -> i32 {
            self.fonts.input_line_height + 2
        }

        unsafe fn set_theme(&mut self, theme: AppTheme) {
            self.theme = theme;
            let _ = DeleteObject(self.bg_brush.into());
            self.bg_brush = CreateSolidBrush(colorref(self.palette().bg));
        }
    }

    impl Drop for View {
        fn drop(&mut self) {
            unsafe {
                let _ = DeleteObject(self.bg_brush.into());
            }
        }
    }

    /// Owned by the window through `GWLP_USERDATA` from `WM_NCCREATE` to `WM_NCDESTROY`, and
    /// only touched on the UI thread. Win32 calls can re-enter the window procedure, so `view`
    /// is only ever borrowed briefly and with `try_borrow*`.
    struct MiniTimer {
        app: AppHandle,
        controls: Cell<Controls>,
        hot: Cell<HWND>,
        saved_focus: Cell<HWND>,
        acc_props: OnceCell<IAccPropServices>,
        gdiplus_token: usize,
        view: RefCell<View>,
    }

    impl Drop for MiniTimer {
        fn drop(&mut self) {
            if self.gdiplus_token != 0 {
                unsafe { GdiplusShutdown(self.gdiplus_token) };
            }
        }
    }

    unsafe fn state_of<'a>(hwnd: HWND) -> Option<&'a MiniTimer> {
        (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const MiniTimer).as_ref()
    }

    // -------------------------------------------------------------------------------------
    // Creation
    // -------------------------------------------------------------------------------------

    unsafe fn create_window(app: &AppHandle) -> windows::core::Result<()> {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        REGISTER_CLASS.call_once(|| {
            let class = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: CLASS_NAME,
                ..Default::default()
            };
            RegisterClassExW(&class);
        });

        let settings = app
            .try_state::<AppState>()
            .and_then(|state| state.db.get_settings().ok())
            .unwrap_or_default();

        let mut gdiplus_token = 0usize;
        let startup = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        let _ = GdiplusStartup(&mut gdiplus_token, &startup, std::ptr::null_mut());

        let view = View {
            running: None,
            project: None,
            theme: settings.theme,
            always_on_top: settings.mini_timer_always_on_top,
            dpi: 96,
            fonts: Fonts::new(96),
            bg_brush: CreateSolidBrush(colorref(match settings.theme {
                AppTheme::Dark => DARK.bg,
                AppTheme::Light => LIGHT.bg,
            })),
            dwm_border: false,
        };
        let state = Box::new(MiniTimer {
            app: app.clone(),
            controls: Cell::new(Controls::default()),
            hot: Cell::new(HWND::default()),
            saved_focus: Cell::new(HWND::default()),
            acc_props: OnceCell::new(),
            gdiplus_token,
            view: RefCell::new(view),
        });

        let ex_style = if settings.mini_timer_always_on_top {
            WS_EX_TOPMOST
        } else {
            WINDOW_EX_STYLE(0)
        };
        let remembered = remembered_position();
        let (x, y) = remembered.unwrap_or((0, 0));
        let hwnd = CreateWindowExW(
            ex_style,
            CLASS_NAME,
            w!("tempo mini"),
            WS_POPUP | WS_CLIPCHILDREN,
            x,
            y,
            WIDTH,
            HEIGHT,
            None,
            None,
            Some(instance),
            Some(Box::into_raw(state) as *const c_void),
        )?;
        let Some(this) = state_of(hwnd) else {
            let _ = DestroyWindow(hwnd);
            return Ok(());
        };
        WINDOW.store(hwnd.0 as isize, Ordering::Release);
        REFRESH_PENDING.store(false, Ordering::Release);

        if let Err(err) = create_controls(this, hwnd, instance) {
            let _ = DestroyWindow(hwnd);
            return Err(err);
        }
        apply_dpi(this, hwnd, GetDpiForWindow(hwnd), None);
        if remembered.is_none() {
            place_bottom_right(hwnd);
        }
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const c_void,
            std::mem::size_of_val(&corner) as u32,
        );
        // Focus rings appear once the keyboard is used, like `:focus-visible`.
        SendMessageW(
            hwnd,
            WM_CHANGEUISTATE,
            Some(WPARAM(make_wparam(UIS_SET, UISF_HIDEFOCUS))),
            None,
        );
        reload(this, hwnd);

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        hide_from_taskbar(hwnd);
        Ok(())
    }

    unsafe fn create_controls(
        this: &MiniTimer,
        hwnd: HWND,
        instance: HINSTANCE,
    ) -> windows::core::Result<()> {
        let child = |class: PCWSTR, text: &str, style: WINDOW_STYLE, id: i32| {
            let control = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                &HSTRING::from(text),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
                0,
                0,
                0,
                0,
                Some(hwnd),
                Some(HMENU(id as isize as *mut c_void)),
                Some(instance),
                None,
            )?;
            subclass(control);
            windows::core::Result::Ok(control)
        };
        let owner_drawn = WINDOW_STYLE(BS_OWNERDRAW as u32);
        // Creation order is the Tab order, matching the visual order.
        let mut controls = Controls {
            pin: child(w!("BUTTON"), PIN_OFF_LABEL, owner_drawn, ID_PIN)?,
            main: child(w!("BUTTON"), MAIN_LABEL, owner_drawn, ID_MAIN)?,
            close: child(w!("BUTTON"), CLOSE_LABEL, owner_drawn, ID_CLOSE)?,
            edit: child(w!("EDIT"), "", WINDOW_STYLE(ES_AUTOHSCROLL as u32), ID_EDIT)?,
            // A real text control rather than painted text, so screen readers can read it.
            time: CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("00:00:00"),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(SS_RIGHT.0 | SS_CENTERIMAGE.0 | SS_NOPREFIX.0),
                0,
                0,
                0,
                0,
                Some(hwnd),
                Some(HMENU(ID_TIME as isize as *mut c_void)),
                Some(instance),
                None,
            )?,
            toggle: child(w!("BUTTON"), START_LABEL, owner_drawn, ID_TOGGLE)?,
            tooltip: HWND::default(),
        };
        SendMessageW(
            controls.edit,
            EM_SETMARGINS,
            Some(WPARAM(0x3)),
            Some(LPARAM(0)),
        );

        if let Ok(tooltip) = CreateWindowExW(
            WS_EX_TOPMOST,
            TOOLTIPS_CLASSW,
            PCWSTR::null(),
            WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX),
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            Some(hwnd),
            None,
            Some(instance),
            None,
        ) {
            for (button, label) in [
                (controls.pin, PIN_OFF_LABEL),
                (controls.main, MAIN_LABEL),
                (controls.close, CLOSE_LABEL),
            ] {
                send_tool_info(tooltip, TTM_ADDTOOLW, hwnd, button, label);
            }
            controls.tooltip = tooltip;
        }
        this.controls.set(controls);

        // The input has no visible label; give screen readers the placeholder's wording.
        if let Ok(services) =
            CoCreateInstance::<_, IAccPropServices>(&CAccPropServices, None, CLSCTX_INPROC_SERVER)
        {
            let _ = services.SetHwndPropStr(
                controls.edit,
                OBJID_CLIENT.0 as u32,
                CHILDID_SELF,
                PROPID_ACC_NAME,
                EDIT_LABEL,
            );
            let _ = this.acc_props.set(services);
        }
        Ok(())
    }

    unsafe fn send_tool_info(tooltip: HWND, message: u32, owner: HWND, tool: HWND, text: &str) {
        let mut wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        let info = TTTOOLINFOW {
            cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_IDISHWND | TTF_SUBCLASS,
            hwnd: owner,
            uId: tool.0 as usize,
            lpszText: PWSTR(wide.as_mut_ptr()),
            ..Default::default()
        };
        SendMessageW(
            tooltip,
            message,
            None,
            Some(LPARAM(&info as *const TTTOOLINFOW as isize)),
        );
    }

    unsafe fn subclass(control: HWND) {
        SetWindowLongPtrW(
            control,
            GWLP_USERDATA,
            GetWindowLongPtrW(control, GWLP_WNDPROC),
        );
        SetWindowLongPtrW(control, GWLP_WNDPROC, child_proc as *const () as isize);
    }

    /// Where the window was closed earlier this session, if that spot is still on a monitor.
    fn remembered_position() -> Option<(i32, i32)> {
        let (x, y) = LAST_POSITION.lock().ok().and_then(|pos| *pos)?;
        let monitor = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) };
        (!monitor.is_invalid()).then_some((x, y))
    }

    /// First open of the session: bottom-right corner of the primary work area.
    unsafe fn place_bottom_right(hwnd: HWND) {
        let mut work = RECT::default();
        if SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut work as *mut RECT as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_err()
        {
            return;
        }
        let mut window = RECT::default();
        let _ = GetWindowRect(hwnd, &mut window);
        let margin = scale(16, GetDpiForWindow(hwnd));
        let _ = SetWindowPos(
            hwnd,
            None,
            work.right - (window.right - window.left) - margin,
            work.bottom - (window.bottom - window.top) - margin,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }

    /// Keeps the window out of the taskbar while leaving it in Alt+Tab, so the keyboard can
    /// still reach it.
    unsafe fn hide_from_taskbar(hwnd: HWND) {
        if let Ok(taskbar) =
            CoCreateInstance::<_, ITaskbarList>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
        {
            if taskbar.HrInit().is_ok() {
                let _ = taskbar.DeleteTab(hwnd);
            }
        }
    }

    unsafe fn apply_dpi(this: &MiniTimer, hwnd: HWND, dpi: u32, suggested: Option<RECT>) {
        let fonts = Fonts::new(dpi);
        let (input_font, time_font) = (fonts.input, fonts.time);
        let previous = match this.view.try_borrow_mut() {
            Ok(mut view) => {
                view.dpi = dpi;
                std::mem::replace(&mut view.fonts, fonts)
            }
            Err(_) => return,
        };
        let controls = this.controls.get();
        for (control, font) in [(controls.edit, input_font), (controls.time, time_font)] {
            SendMessageW(
                control,
                WM_SETFONT,
                Some(WPARAM(font.0 as usize)),
                Some(LPARAM(1)),
            );
        }
        drop(previous);

        let _ = match suggested {
            Some(rect) => SetWindowPos(
                hwnd,
                None,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            ),
            None => SetWindowPos(
                hwnd,
                None,
                0,
                0,
                scale(WIDTH, dpi),
                scale(HEIGHT, dpi),
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            ),
        };

        let edit_height = match this.view.try_borrow() {
            Ok(view) => view.edit_height(),
            Err(_) => return,
        };
        let layout = layout(dpi, edit_height);
        for (control, rect) in [
            (controls.pin, layout.pin),
            (controls.main, layout.main),
            (controls.close, layout.close),
            (controls.edit, layout.edit),
            (controls.time, layout.time),
            (controls.toggle, layout.toggle),
        ] {
            let _ = MoveWindow(
                control,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                true,
            );
        }
        let _ = RedrawWindow(
            Some(hwnd),
            None,
            None,
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
        );
    }

    // -------------------------------------------------------------------------------------
    // State sync and actions
    // -------------------------------------------------------------------------------------

    unsafe fn reload(this: &MiniTimer, hwnd: HWND) {
        REFRESH_PENDING.store(false, Ordering::Release);
        let Some(state) = this.app.try_state::<AppState>() else {
            return;
        };
        let running = state.db.get_running_timer().ok().flatten();
        let settings = state.db.get_settings().unwrap_or_default();
        let project = running
            .as_ref()
            .and_then(|entry| entry.ticktick_project_id.as_deref())
            .and_then(|project_id| {
                state
                    .db
                    .list_ticktick_projects(false)
                    .ok()?
                    .into_iter()
                    .find(|project| project.id == project_id)
            })
            .map(|project| ProjectChip {
                color: project
                    .color
                    .as_deref()
                    .and_then(parse_hex_color)
                    .unwrap_or(0x6366f1),
                name: project.name,
            });

        let controls = this.controls.get();
        let previous_id = match this.view.try_borrow() {
            Ok(view) => view.running.as_ref().map(|entry| entry.id.clone()),
            Err(_) => return,
        };
        // Same rule as the web mini timer: follow the running entry unless the user is typing
        // into the input for the entry that is already shown.
        let next_text = match &running {
            Some(entry)
                if previous_id.as_deref() != Some(entry.id.as_str())
                    || GetFocus() != controls.edit =>
            {
                Some(entry.description.clone())
            }
            None if previous_id.is_some() => Some(String::new()),
            _ => None,
        };
        let started_at = running.as_ref().map(|entry| entry.started_at);
        let always_on_top = settings.mini_timer_always_on_top;
        let palette = match settings.theme {
            AppTheme::Dark => &DARK,
            AppTheme::Light => &LIGHT,
        };
        let border = colorref(if started_at.is_some() {
            palette.border_running
        } else {
            palette.border
        });
        let dwm_border = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border as *const COLORREF as *const c_void,
            std::mem::size_of::<COLORREF>() as u32,
        )
        .is_ok();

        match this.view.try_borrow_mut() {
            Ok(mut view) => {
                view.running = running;
                view.project = project;
                view.always_on_top = always_on_top;
                view.dwm_border = dwm_border;
                if view.theme != settings.theme {
                    view.set_theme(settings.theme);
                }
            }
            Err(_) => return,
        }

        if let Some(text) = next_text {
            if window_text(controls.edit) != text {
                let _ = SetWindowTextW(controls.edit, &HSTRING::from(text));
            }
        }
        let is_topmost = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
        if is_topmost != always_on_top {
            let _ = SetWindowPos(
                hwnd,
                Some(if always_on_top {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                }),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        set_label(
            controls.toggle,
            if started_at.is_some() {
                STOP_LABEL
            } else {
                START_LABEL
            },
        );
        let pin_label = if always_on_top {
            PIN_ON_LABEL
        } else {
            PIN_OFF_LABEL
        };
        if set_label(controls.pin, pin_label) && !controls.tooltip.0.is_null() {
            send_tool_info(
                controls.tooltip,
                TTM_UPDATETIPTEXTW,
                hwnd,
                controls.pin,
                pin_label,
            );
        }
        set_label(controls.time, &format_hms(elapsed_since(started_at)));
        schedule_tick(hwnd, started_at);
        let _ = RedrawWindow(
            Some(hwnd),
            None,
            None,
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
        );
    }

    fn elapsed_since(started_at: Option<i64>) -> i64 {
        started_at.map_or(0, |started_at| current_timestamp_ms() - started_at)
    }

    /// Sets a control's text (its accessible name for buttons); returns whether it changed.
    unsafe fn set_label(control: HWND, label: &str) -> bool {
        if window_text(control) == label {
            return false;
        }
        let _ = SetWindowTextW(control, &HSTRING::from(label));
        true
    }

    /// Wakes up right after the displayed second changes instead of polling.
    unsafe fn schedule_tick(hwnd: HWND, started_at: Option<i64>) {
        match started_at {
            Some(started_at) => {
                let elapsed = (current_timestamp_ms() - started_at).max(0);
                let delay = 1_000 - (elapsed % 1_000) as u32 + 10;
                SetTimer(Some(hwnd), TICK_TIMER_ID, delay, None);
            }
            None => {
                let _ = KillTimer(Some(hwnd), TICK_TIMER_ID);
            }
        }
    }

    unsafe fn toggle_timer(this: &MiniTimer, hwnd: HWND) {
        let Some(state) = this.app.try_state::<AppState>() else {
            return;
        };
        let is_running = this
            .view
            .try_borrow()
            .map(|view| view.running.is_some())
            .unwrap_or(false);
        if is_running {
            commit_description(this);
            let _ = stop_timer_and_notify(&this.app, &state);
        } else {
            let input = window_text(this.controls.get().edit);
            if let Ok(entry) = state.db.start_timer_from_quick_entry(&input) {
                notify_timer_started(&this.app, &state, &entry);
            }
        }
        reload(this, hwnd);
    }

    unsafe fn commit_description(this: &MiniTimer) {
        let Some(running) = this
            .view
            .try_borrow()
            .ok()
            .and_then(|view| view.running.clone())
        else {
            return;
        };
        let text = window_text(this.controls.get().edit);
        let trimmed = text.trim();
        if trimmed == running.description {
            return;
        }
        let Some(state) = this.app.try_state::<AppState>() else {
            return;
        };
        let input = UpdateTimeEntryInput {
            description: Some(
                if trimmed.is_empty() {
                    "(Untitled)"
                } else {
                    trimmed
                }
                .to_string(),
            ),
            ..Default::default()
        };
        if let Ok(Some(updated)) =
            update_time_entry_and_notify(&this.app, &state, &running.id, input)
        {
            if let Ok(mut view) = this.view.try_borrow_mut() {
                view.running = Some(updated);
            }
        }
    }

    /// Enter in the input: rename the running entry, or start a new timer from it.
    unsafe fn submit(this: &MiniTimer, hwnd: HWND) {
        let is_running = this
            .view
            .try_borrow()
            .map(|view| view.running.is_some())
            .unwrap_or(false);
        if is_running {
            commit_description(this);
            let _ = SetFocus(Some(hwnd));
        } else {
            toggle_timer(this, hwnd);
        }
    }

    unsafe fn toggle_always_on_top(this: &MiniTimer, hwnd: HWND) {
        let Some(state) = this.app.try_state::<AppState>() else {
            return;
        };
        let Ok(mut settings) = state.db.get_settings() else {
            return;
        };
        settings.mini_timer_always_on_top = !settings.mini_timer_always_on_top;
        if let Ok(saved) = state.db.update_settings(&settings) {
            let _ = this.app.emit(EVENT_SETTINGS_CHANGED, &saved);
        }
        reload(this, hwnd);
    }

    unsafe fn move_focus(parent: HWND, from: Option<HWND>, backwards: bool) {
        let Some(this) = state_of(parent) else {
            return;
        };
        let controls = this.controls.get();
        let order = [
            controls.pin,
            controls.main,
            controls.close,
            controls.edit,
            controls.toggle,
        ];
        let count = order.len();
        let next = match from.and_then(|current| order.iter().position(|&c| c == current)) {
            Some(index) if backwards => (index + count - 1) % count,
            Some(index) => (index + 1) % count,
            None if backwards => count - 1,
            None => 0,
        };
        SendMessageW(
            parent,
            WM_CHANGEUISTATE,
            Some(WPARAM(make_wparam(UIS_CLEAR, UISF_HIDEFOCUS))),
            None,
        );
        let target = order[next];
        let _ = SetFocus(Some(target));
        if target == controls.edit {
            SendMessageW(target, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        }
    }

    fn make_wparam(low: u32, high: u32) -> usize {
        ((high & 0xffff) << 16 | (low & 0xffff)) as usize
    }

    unsafe fn window_text(hwnd: HWND) -> String {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let copied = GetWindowTextW(hwnd, &mut buf).max(0) as usize;
        String::from_utf16_lossy(&buf[..copied])
    }

    // -------------------------------------------------------------------------------------
    // Window procedures
    // -------------------------------------------------------------------------------------

    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_NCCREATE {
            let create = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut MiniTimer;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        if msg == WM_NCDESTROY {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        handle_message(&*ptr, hwnd, msg, wparam, lparam)
            .unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam))
    }

    unsafe fn handle_message(
        this: &MiniTimer,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_PAINT => {
                paint(this, hwnd);
                Some(LRESULT(0))
            }
            WM_NCHITTEST => {
                let hit = DefWindowProcW(hwnd, msg, wparam, lparam);
                let mut point = POINT {
                    x: (lparam.0 & 0xffff) as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xffff) as i16 as i32,
                };
                let _ = ScreenToClient(hwnd, &mut point);
                let header_height = this
                    .view
                    .try_borrow()
                    .map(|view| scale(28, view.dpi))
                    .unwrap_or(0);
                if hit.0 == HTCLIENT as isize && point.y < header_height {
                    Some(LRESULT(HTCAPTION as isize))
                } else {
                    Some(hit)
                }
            }
            WM_CTLCOLOREDIT => {
                let view = this.view.try_borrow().ok()?;
                let hdc = HDC(wparam.0 as *mut c_void);
                let palette = view.palette();
                SetTextColor(hdc, colorref(palette.text));
                SetBkColor(hdc, colorref(palette.bg));
                Some(LRESULT(view.bg_brush.0 as isize))
            }
            WM_CTLCOLORSTATIC => {
                let view = this.view.try_borrow().ok()?;
                let hdc = HDC(wparam.0 as *mut c_void);
                let palette = view.palette();
                let color = if view.running.is_some() {
                    palette.danger_text
                } else {
                    palette.muted
                };
                SetTextColor(hdc, colorref(color));
                SetBkColor(hdc, colorref(palette.bg));
                Some(LRESULT(view.bg_brush.0 as isize))
            }
            // Owner-drawn buttons paint their whole rectangle; skip the default erase.
            WM_CTLCOLORBTN => Some(LRESULT(GetStockObject(NULL_BRUSH).0 as isize)),
            WM_DRAWITEM => {
                draw_button(this, &*(lparam.0 as *const DRAWITEMSTRUCT));
                Some(LRESULT(1))
            }
            WM_COMMAND => {
                let id = (wparam.0 & 0xffff) as i32;
                let code = ((wparam.0 >> 16) & 0xffff) as u32;
                match (id, code) {
                    (ID_TOGGLE, BN_CLICKED) => toggle_timer(this, hwnd),
                    (ID_PIN, BN_CLICKED) => toggle_always_on_top(this, hwnd),
                    (ID_MAIN, BN_CLICKED) => focus_main_window(&this.app),
                    // Posted so the button finishes its click before the window goes away.
                    (ID_CLOSE, BN_CLICKED) => {
                        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    (ID_EDIT, EN_KILLFOCUS) => commit_description(this),
                    // Repaint fully so the placeholder never lingers behind typed text.
                    (ID_EDIT, EN_CHANGE) => {
                        let _ = InvalidateRect(Some(this.controls.get().edit), None, true);
                    }
                    _ => {}
                }
                Some(LRESULT(0))
            }
            WM_KEYDOWN if wparam.0 == VK_TAB.0 as usize => {
                move_focus(hwnd, None, GetKeyState(VK_SHIFT.0 as i32) < 0);
                Some(LRESULT(0))
            }
            WM_ACTIVATE => {
                if wparam.0 & 0xffff == 0 {
                    let focus = GetFocus();
                    if !focus.0.is_null() && GetParent(focus).ok() == Some(hwnd) {
                        this.saved_focus.set(focus);
                    }
                    None
                } else {
                    let saved = this.saved_focus.get();
                    if saved.0.is_null() {
                        None
                    } else {
                        let _ = SetFocus(Some(saved));
                        Some(LRESULT(0))
                    }
                }
            }
            WM_TIMER if wparam.0 == TICK_TIMER_ID => {
                let started_at = this
                    .view
                    .try_borrow()
                    .ok()?
                    .running
                    .as_ref()
                    .map(|entry| entry.started_at);
                set_label(
                    this.controls.get().time,
                    &format_hms(elapsed_since(started_at)),
                );
                schedule_tick(hwnd, started_at);
                Some(LRESULT(0))
            }
            WM_APP_REFRESH => {
                reload(this, hwnd);
                Some(LRESULT(0))
            }
            WM_APP_SUBMIT => {
                submit(this, hwnd);
                Some(LRESULT(0))
            }
            WM_DPICHANGED => {
                let dpi = ((wparam.0 >> 16) & 0xffff) as u32;
                let suggested = *(lparam.0 as *const RECT);
                apply_dpi(this, hwnd, dpi, Some(suggested));
                Some(LRESULT(0))
            }
            WM_DESTROY => {
                let mut rect = RECT::default();
                if GetWindowRect(hwnd, &mut rect).is_ok() {
                    if let Ok(mut position) = LAST_POSITION.lock() {
                        *position = Some((rect.left, rect.top));
                    }
                }
                let _ = KillTimer(Some(hwnd), TICK_TIMER_ID);
                if let Some(services) = this.acc_props.get() {
                    let _ = services.ClearHwndProps(
                        this.controls.get().edit,
                        OBJID_CLIENT.0 as u32,
                        CHILDID_SELF,
                        &[PROPID_ACC_NAME],
                    );
                }
                WINDOW.store(0, Ordering::Release);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    /// Keyboard handling the dialog manager would normally provide (Tab cycling, Enter), hover
    /// tracking for the owner-drawn buttons, and the input's placeholder.
    unsafe extern "system" fn child_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let previous: WNDPROC = std::mem::transmute(GetWindowLongPtrW(hwnd, GWLP_USERDATA));
        let id = GetDlgCtrlID(hwnd);
        let parent = GetParent(hwnd).unwrap_or_default();
        match msg {
            WM_KEYDOWN if wparam.0 == VK_TAB.0 as usize => {
                move_focus(parent, Some(hwnd), GetKeyState(VK_SHIFT.0 as i32) < 0);
                return LRESULT(0);
            }
            WM_KEYDOWN if wparam.0 == VK_RETURN.0 as usize => {
                if id == ID_EDIT {
                    let _ = PostMessageW(Some(parent), WM_APP_SUBMIT, WPARAM(0), LPARAM(0));
                } else {
                    SendMessageW(hwnd, BM_CLICK, None, None);
                }
                return LRESULT(0);
            }
            // A single-line edit beeps on Tab and Enter characters.
            WM_CHAR if wparam.0 == 0x09 || wparam.0 == 0x0d => return LRESULT(0),
            WM_MOUSEMOVE if id != ID_EDIT => set_hot(parent, hwnd),
            WM_MOUSELEAVE if id != ID_EDIT => clear_hot(parent, hwnd),
            WM_PAINT if id == ID_EDIT => {
                let result = CallWindowProcW(previous, hwnd, msg, wparam, lparam);
                paint_placeholder(parent, hwnd);
                return result;
            }
            _ => {}
        }
        CallWindowProcW(previous, hwnd, msg, wparam, lparam)
    }

    unsafe fn set_hot(parent: HWND, button: HWND) {
        let Some(this) = state_of(parent) else {
            return;
        };
        if this.hot.get() == button {
            return;
        }
        let previous = this.hot.replace(button);
        let mut track = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: button,
            dwHoverTime: 0,
        };
        let _ = TrackMouseEvent(&mut track);
        if !previous.0.is_null() {
            let _ = InvalidateRect(Some(previous), None, false);
        }
        let _ = InvalidateRect(Some(button), None, false);
    }

    unsafe fn clear_hot(parent: HWND, button: HWND) {
        let Some(this) = state_of(parent) else {
            return;
        };
        if this.hot.get() == button {
            this.hot.set(HWND::default());
            let _ = InvalidateRect(Some(button), None, false);
        }
    }

    // -------------------------------------------------------------------------------------
    // Painting
    // -------------------------------------------------------------------------------------

    unsafe fn paint(this: &MiniTimer, hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        if let Ok(view) = this.view.try_borrow() {
            let mut client = RECT::default();
            let _ = GetClientRect(hwnd, &mut client);
            // Double-buffered so the per-second repaint never flickers.
            let mem = CreateCompatibleDC(Some(hdc));
            let bitmap = CreateCompatibleBitmap(hdc, client.right, client.bottom);
            let previous = SelectObject(mem, bitmap.into());
            draw_window(&view, mem, client);
            let _ = BitBlt(
                hdc,
                0,
                0,
                client.right,
                client.bottom,
                Some(mem),
                0,
                0,
                SRCCOPY,
            );
            SelectObject(mem, previous);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(mem);
        }
        let _ = EndPaint(hwnd, &ps);
    }

    unsafe fn draw_window(view: &View, hdc: HDC, client: RECT) {
        let palette = view.palette();
        let s = |value: i32| scale(value, view.dpi);
        let layout = layout(view.dpi, view.edit_height());
        let running = view.running.is_some();
        let header_mid = layout.header_height / 2;
        let line = s(1).max(1);

        fill(hdc, client, palette.bg);
        fill(
            hdc,
            RECT {
                bottom: layout.header_height,
                ..client
            },
            palette.header,
        );
        fill(
            hdc,
            RECT {
                top: layout.header_height - line,
                bottom: layout.header_height,
                ..client
            },
            palette.header_line,
        );

        let title_left = s(40);
        let title_width = text_width(hdc, view.fonts.title, "tempo");
        let chip = view.project.as_ref().map(|project| {
            let left = title_left + title_width + s(6);
            let available = layout.pin.left - s(6) - left - s(22);
            let text_width = text_width(hdc, view.fonts.chip, &project.name)
                .min(s(90))
                .min(available.max(0));
            let height = s(18);
            let rect = RECT {
                left,
                top: header_mid - height / 2,
                right: left + s(16) + text_width + s(6),
                bottom: header_mid - height / 2 + height,
            };
            (project, rect, text_width)
        });

        if let Some(canvas) = Canvas::new(hdc) {
            if running {
                canvas.fill_fade(
                    argb(palette.danger),
                    client.right as f32,
                    s(2).max(2) as f32,
                );
            }
            let dot = s(6) as f32;
            let dot_top = header_mid as f32 - dot / 2.0;
            canvas.fill_ellipse(
                argb(if running {
                    palette.danger
                } else {
                    palette.faint
                }),
                s(28) as f32,
                dot_top,
                dot,
                dot,
            );
            if let Some((project, rect, _)) = &chip {
                canvas.fill_round_rect(
                    argb(palette.chip),
                    *rect,
                    (rect.bottom - rect.top) as f32 / 2.0,
                );
                canvas.fill_ellipse(
                    argb(project.color),
                    (rect.left + s(6)) as f32,
                    dot_top,
                    dot,
                    dot,
                );
            }
        }

        let centered = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX;
        draw_text(
            hdc,
            view.fonts.icon,
            GLYPH_GRIP,
            RECT {
                left: s(10),
                top: 0,
                right: s(22),
                bottom: layout.header_height,
            },
            palette.faint,
            centered | DT_CENTER,
        );
        draw_text(
            hdc,
            view.fonts.title,
            "tempo",
            RECT {
                left: title_left,
                top: 0,
                right: title_left + title_width + 1,
                bottom: layout.header_height,
            },
            palette.text,
            centered | DT_LEFT,
        );
        if let Some((project, rect, text_width)) = chip {
            draw_text(
                hdc,
                view.fonts.chip,
                &project.name,
                RECT {
                    left: rect.left + s(16),
                    right: rect.left + s(16) + text_width,
                    ..rect
                },
                palette.secondary,
                centered | DT_LEFT | DT_END_ELLIPSIS,
            );
        }

        if !view.dwm_border {
            let brush = CreateSolidBrush(colorref(if running {
                palette.border_running
            } else {
                palette.border
            }));
            FrameRect(hdc, &client, brush);
            let _ = DeleteObject(brush.into());
        }
    }

    unsafe fn draw_button(this: &MiniTimer, item: &DRAWITEMSTRUCT) {
        let Ok(view) = this.view.try_borrow() else {
            return;
        };
        let palette = view.palette();
        let s = |value: i32| scale(value, view.dpi);
        let hdc = item.hDC;
        let rect = item.rcItem;
        let id = item.CtlID as i32;
        let active = this.hot.get() == item.hwndItem || item.itemState.0 & ODS_SELECTED.0 != 0;
        let focused =
            item.itemState.0 & ODS_FOCUS.0 != 0 && item.itemState.0 & ODS_NOFOCUSRECT.0 == 0;
        let ring = (s(3) as f32 / 2.0).max(1.5);

        if id == ID_TOGGLE {
            let running = view.running.is_some();
            let fill_color = match (running, active) {
                (true, true) => palette.danger_hover,
                (true, false) => palette.danger,
                (false, true) => palette.accent_hover,
                (false, false) => palette.accent,
            };
            fill(hdc, rect, palette.bg);
            if let Some(canvas) = Canvas::new(hdc) {
                let inset = s(2) as f32;
                let size = (rect.right - rect.left) as f32 - inset * 2.0;
                let (left, top) = (rect.left as f32 + inset, rect.top as f32 + inset);
                canvas.fill_ellipse(argb(fill_color), left, top, size, size);
                if focused {
                    let half = ring / 2.0;
                    canvas.stroke_ellipse(
                        argb(palette.focus),
                        ring,
                        rect.left as f32 + half,
                        rect.top as f32 + half,
                        (rect.right - rect.left) as f32 - ring,
                        (rect.bottom - rect.top) as f32 - ring,
                    );
                }
                let (cx, cy) = (left + size / 2.0, top + size / 2.0);
                if running {
                    let side = s(9) as f32;
                    let square = RECT {
                        left: (cx - side / 2.0).round() as i32,
                        top: (cy - side / 2.0).round() as i32,
                        right: (cx + side / 2.0).round() as i32,
                        bottom: (cy + side / 2.0).round() as i32,
                    };
                    canvas.fill_round_rect(0xffff_ffff, square, s(2) as f32);
                } else {
                    let (w, h) = (s(8) as f32, s(10) as f32);
                    let left = cx - w / 2.0 + s(1) as f32;
                    canvas.fill_polygon(
                        0xffff_ffff,
                        &[
                            PointF {
                                X: left,
                                Y: cy - h / 2.0,
                            },
                            PointF { X: left + w, Y: cy },
                            PointF {
                                X: left,
                                Y: cy + h / 2.0,
                            },
                        ],
                    );
                }
            }
            return;
        }

        let is_close = id == ID_CLOSE;
        fill(hdc, rect, palette.header);
        if let Some(canvas) = Canvas::new(hdc) {
            let radius = s(4) as f32;
            if active {
                canvas.fill_round_rect(
                    argb(if is_close {
                        palette.danger_soft
                    } else {
                        palette.hover
                    }),
                    rect,
                    radius,
                );
            }
            if focused {
                canvas.stroke_round_rect(argb(palette.focus), ring, rect, radius);
            }
        }
        let glyph_color = if id == ID_PIN && view.always_on_top {
            palette.pin_active
        } else if is_close && active {
            palette.danger_text
        } else if active {
            palette.text
        } else {
            palette.muted
        };
        let glyph = match id {
            ID_PIN if view.always_on_top => GLYPH_PIN,
            ID_PIN => GLYPH_UNPIN,
            ID_MAIN => GLYPH_OPEN_MAIN,
            _ => GLYPH_CLOSE,
        };
        draw_text(
            hdc,
            view.fonts.icon,
            glyph,
            rect,
            glyph_color,
            DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_NOPREFIX,
        );
    }

    unsafe fn paint_placeholder(parent: HWND, edit: HWND) {
        if GetWindowTextLengthW(edit) > 0 {
            return;
        }
        let Some(this) = state_of(parent) else {
            return;
        };
        let Ok(view) = this.view.try_borrow() else {
            return;
        };
        let mut rect = RECT::default();
        SendMessageW(
            edit,
            EM_GETRECT,
            None,
            Some(LPARAM(&mut rect as *mut RECT as isize)),
        );
        // Keep the caret's XOR drawing intact while painting outside WM_PAINT.
        let hid_caret = HideCaret(Some(edit)).is_ok();
        let hdc = GetDC(Some(edit));
        draw_text(
            hdc,
            view.fonts.input,
            PLACEHOLDER,
            rect,
            view.palette().muted,
            DT_SINGLELINE | DT_LEFT | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        ReleaseDC(Some(edit), hdc);
        if hid_caret {
            let _ = ShowCaret(Some(edit));
        }
    }

    unsafe fn fill(hdc: HDC, rect: RECT, rgb: u32) {
        let brush = CreateSolidBrush(colorref(rgb));
        FillRect(hdc, &rect, brush);
        let _ = DeleteObject(brush.into());
    }

    unsafe fn text_width(hdc: HDC, font: HFONT, text: &str) -> i32 {
        let previous = SelectObject(hdc, font.into());
        let mut rect = RECT::default();
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        DrawTextW(
            hdc,
            &mut wide,
            &mut rect,
            DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(hdc, previous);
        rect.right - rect.left
    }

    unsafe fn draw_text(
        hdc: HDC,
        font: HFONT,
        text: &str,
        mut rect: RECT,
        rgb: u32,
        format: DRAW_TEXT_FORMAT,
    ) {
        let previous = SelectObject(hdc, font.into());
        SetTextColor(hdc, colorref(rgb));
        SetBkMode(hdc, TRANSPARENT);
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        DrawTextW(hdc, &mut wide, &mut rect, format);
        SelectObject(hdc, previous);
    }

    /// Anti-aliased shapes through the GDI+ flat API; text stays on GDI for ClearType.
    struct Canvas(*mut GpGraphics);

    impl Canvas {
        unsafe fn new(hdc: HDC) -> Option<Self> {
            let mut graphics = std::ptr::null_mut();
            if GdipCreateFromHDC(hdc, &mut graphics) != GDIPLUS_OK || graphics.is_null() {
                return None;
            }
            GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(graphics, PixelOffsetModeHalf);
            Some(Self(graphics))
        }

        unsafe fn with_brush(&self, argb: u32, paint: impl FnOnce(*mut GpBrush)) {
            let mut brush = std::ptr::null_mut();
            if GdipCreateSolidFill(argb, &mut brush) == GDIPLUS_OK {
                paint(brush as *mut GpBrush);
                GdipDeleteBrush(brush as *mut GpBrush);
            }
        }

        unsafe fn with_pen(&self, argb: u32, width: f32, paint: impl FnOnce(*mut GpPen)) {
            let mut pen = std::ptr::null_mut();
            if GdipCreatePen1(argb, width, UnitPixel, &mut pen) == GDIPLUS_OK {
                paint(pen);
                GdipDeletePen(pen);
            }
        }

        unsafe fn with_rounded_path(
            &self,
            rect: RECT,
            radius: f32,
            paint: impl FnOnce(*mut GpPath),
        ) {
            let mut path = std::ptr::null_mut();
            if GdipCreatePath(FillModeAlternate, &mut path) != GDIPLUS_OK {
                return;
            }
            let (x, y) = (rect.left as f32, rect.top as f32);
            let (w, h) = (
                (rect.right - rect.left) as f32,
                (rect.bottom - rect.top) as f32,
            );
            let d = (radius * 2.0).min(w).min(h);
            GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
            GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
            paint(path);
            GdipDeletePath(path);
        }

        unsafe fn fill_ellipse(&self, argb: u32, x: f32, y: f32, w: f32, h: f32) {
            self.with_brush(argb, |brush| {
                GdipFillEllipse(self.0, brush, x, y, w, h);
            });
        }

        unsafe fn stroke_ellipse(&self, argb: u32, width: f32, x: f32, y: f32, w: f32, h: f32) {
            self.with_pen(argb, width, |pen| {
                GdipDrawEllipse(self.0, pen, x, y, w, h);
            });
        }

        unsafe fn fill_round_rect(&self, argb: u32, rect: RECT, radius: f32) {
            self.with_brush(argb, |brush| {
                self.with_rounded_path(rect, radius, |path| {
                    GdipFillPath(self.0, brush, path);
                });
            });
        }

        unsafe fn stroke_round_rect(&self, argb: u32, width: f32, rect: RECT, radius: f32) {
            let half = (width / 2.0).ceil() as i32;
            let inner = RECT {
                left: rect.left + half,
                top: rect.top + half,
                right: rect.right - half,
                bottom: rect.bottom - half,
            };
            self.with_pen(argb, width, |pen| {
                self.with_rounded_path(inner, radius, |path| {
                    GdipDrawPath(self.0, pen, path);
                });
            });
        }

        unsafe fn fill_polygon(&self, argb: u32, points: &[PointF]) {
            self.with_brush(argb, |brush| {
                GdipFillPolygon(
                    self.0,
                    brush,
                    points.as_ptr(),
                    points.len() as i32,
                    FillModeAlternate,
                );
            });
        }

        /// The running accent along the top edge, fading out to the right.
        unsafe fn fill_fade(&self, argb: u32, width: f32, height: f32) {
            let start = PointF { X: 0.0, Y: 0.0 };
            let end = PointF { X: width, Y: 0.0 };
            let mut brush = std::ptr::null_mut();
            if GdipCreateLineBrush(
                &start,
                &end,
                argb,
                argb & 0x00ff_ffff,
                WrapModeTileFlipX,
                &mut brush,
            ) == GDIPLUS_OK
            {
                GdipFillRectangle(self.0, brush as *mut GpBrush, 0.0, 0.0, width, height);
                GdipDeleteBrush(brush as *mut GpBrush);
            }
        }
    }

    impl Drop for Canvas {
        fn drop(&mut self) {
            unsafe {
                GdipDeleteGraphics(self.0);
            }
        }
    }
}
