#[cfg(target_os = "windows")]
mod imp {
    use crate::history::{self, GamifyProfile};
    use crate::supporter::SupporterUiInfo;
    use crate::win_gfx::{
        argb, dpi_scale, ensure_gdiplus, gp_draw_agnaa_brand_mark, gp_draw_agnaa_delta_logo, gp_draw_agnaa_upi_qr,
        gp_draw_aurora_canvas, gp_draw_ava_triangles, gp_draw_rank_shield, gp_draw_text, gp_draw_toggle_pill,
        gp_fill_gradient_round_rect, gp_fill_round_rect, palette, rect,
        rgb, rui_badge_bg, rui_button, rui_card, rui_status_dot, rui_tab_trigger, rui_tabs_track,
        rui_theme_toggle, sc, to_wide, AppleTypo, Palette, RuiBadgeTone, RuiBtnVariant,
    };
    use arboard::Clipboard;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::mpsc::Sender;
    use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC,
        DeleteObject, InvalidateRect, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, SRCCOPY,
    };
    use windows_sys::Win32::Graphics::GdiPlus::{
        CombineModeReplace, GdipCreateFromHDC, GdipDeleteFont, GdipDeleteGraphics,
        GdipGraphicsClear, GdipResetClip, GdipSetClipRectI, GdipSetSmoothingMode, GpFont,
        GpGraphics, SmoothingModeAntiAlias8x8,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetSystemMetrics, GetWindowLongPtrW,
        IsWindow, IsWindowVisible, KillTimer, LoadCursorW, LoadIconW, MoveWindow, RegisterClassExW,
        SetCursor, SetForegroundWindow, SetTimer, SetWindowLongPtrW, ShowWindow,
        SystemParametersInfoW, UpdateLayeredWindow, CW_USEDEFAULT, GWLP_USERDATA, HTCLIENT,
        IDC_ARROW, IDC_HAND, MINMAXINFO, SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA, SW_HIDE,
        SW_RESTORE, SW_SHOW, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_CLOSE, WM_DESTROY, WM_DPICHANGED,
        WM_CHAR, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
        WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SETCURSOR, WM_SIZE, WM_TIMER, WNDCLASSEXW,
        WS_CAPTION,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_MAXIMIZEBOX,
        WS_MINIMIZEBOX, WS_OVERLAPPED, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
    };

    pub const UPI_ID: &str = "8826214348@ybl";

    const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
    const TIMER_COPY_FLASH: usize = 1;
    const TIMER_CLEAR_CONFIRM: usize = 2;
    const TIMER_ACTIVE_ANIM: usize = 3;
    const TIMER_HUD_AUTOHIDE: usize = 5;
    const TIMER_NUDGE_COPY: usize = 6;
    const TIMER_NUDGE_AUTOHIDE: usize = 7;
    const TIMER_IDLE_LIFE: usize = 8;

    #[derive(Clone, Debug)]
    pub struct UiEntry {
        pub orig_index: usize,
        pub timestamp: String,
        pub text: String,
        pub words: usize,
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum VisualState {
        Idle,
        Recording,
        Processing,
        Speaking,
        Success,
        Error,
    }

    impl VisualState {
        fn mark_kind(self) -> u8 {
            match self {
                VisualState::Idle => 0,
                VisualState::Recording => 1,
                VisualState::Processing => 2,
                VisualState::Speaking => 3,
                VisualState::Success => 4,
                VisualState::Error => 5,
            }
        }

        fn is_active_motion(self) -> bool {
            matches!(
                self,
                VisualState::Recording | VisualState::Processing | VisualState::Speaking
            )
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum UiPage {
        Home,
        Settings,
        Support,
    }

    pub enum UiAction {
        CopyLast,
        CopyEntry(usize),
        SpeakEntry(usize),
        DeleteEntry(usize),
        ClearHistory,
        StopSpeech,
        SelectModelKey(String),
        ToggleLang,
        ToggleTheme(bool),
        ToggleHud(bool),
        ToggleLivePreview(bool),
        ToggleAutostart(bool),
        ExportMd,
        OpenJournal,
        CycleMic,
        SelectSensKey(String),
        TestMic,
        OpenSite,
        OpenRazorpay,
        VerifySupporter(String),
        ClearSupporter,
        PreviewDailyNudge,
        UpdateAction,
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum HitId {
        TabHome,
        TabSettings,
        TabSupport,
        ThemeBtn,
        HideBtn,
        SiteLinkBtn,
        CopyLastBtn,
        StopReadBtn,
        CopyUpiBtn,
        RazorpayBtn,
        RefInputBox,
        VerifyRefBtn,
        ClearSupporterBtn,
        PreviewNudgeBtn,
        CardSpeak(usize),
        CardCopy(usize),
        CardDelete(usize),
        ScrollTrack,
        ScrollThumb,
        // Unified Settings hits
        ModelChoice(u8),
        LangBtn,
        MicBtn,
        SensChoice(u8),
        TestMicBtn,
        LivePreviewToggle,
        HudToggle,
        AutostartToggle,
        ExportMdBtn,
        OpenJournalBtn,
        ClearBtn,
        UpdateBtn,
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum NudgeHitId {
        Close,
        CopyUpi,
        Razorpay,
        ConfirmPaid,
    }

    #[derive(Clone, Copy)]
    struct HitRegion {
        rect: RECT,
        id: HitId,
    }

    struct WindowState {
        main_hwnd: HWND,
        hud_hwnd: HWND,
        hud_active: bool,
        nudge_hwnd: HWND,
        nudge_active: bool,
        nudge_hovered: Option<NudgeHitId>,
        nudge_copied: bool,
        nudge_hits: Vec<(RECT, NudgeHitId)>,
        page: UiPage,
        supporter: SupporterUiInfo,
        ref_input: String,
        ref_focused: bool,
        entries: Vec<UiEntry>,
        gamify: GamifyProfile,
        words_formatted: String,
        time_saved_short: String,
        time_compare_sub: String,
        model_label: String,
        lang_label: String,
        mic_label: String,
        sens_label: String,
        hud_enabled: bool,
        live_preview_enabled: bool,
        autostart_enabled: bool,
        update_label: String,
        update_ready: bool,
        status: String,
        live_text: String,
        visual_state: VisualState,
        dark_mode: bool,
        scroll_y: i32,
        max_scroll: i32,
        viewport_top: i32,
        viewport_bottom: i32,
        thumb_travel: i32,
        dragging_scroll: bool,
        drag_start_y: i32,
        drag_start_scroll: i32,
        hovered: Option<HitId>,
        hovered_card: Option<usize>,
        copied_upi: bool,
        copied_card: Option<usize>,
        confirm_clear: bool,
        live_level: f32,
        smooth_level: f32,
        live_bands: [f32; 3],
        smooth_bands: [f32; 3],
        spring_vel: [f32; 3],
        anim_phase: u32,
        cached_bg: HBITMAP,
        cached_bg_w: i32,
        cached_bg_h: i32,
        cached_bg_dark: bool,
        hits: Vec<HitRegion>,
        card_rects: Vec<(RECT, usize)>,
        action_tx: Sender<UiAction>,
    }

    pub struct AvaWindow {
        hwnd: HWND,
        state_ptr: *mut WindowState,
    }

    impl AvaWindow {
        #[allow(clippy::too_many_arguments)]
        pub fn create(
            entries: Vec<UiEntry>,
            gamify: GamifyProfile,
            words_formatted: &str,
            time_saved_short: &str,
            time_compare_sub: &str,
            model_label: &str,
            lang_label: &str,
            mic_label: &str,
            sens_label: &str,
            dark_mode: bool,
            hud_enabled: bool,
            live_preview_enabled: bool,
            autostart_enabled: bool,
            supporter: SupporterUiInfo,
            action_tx: Sender<UiAction>,
        ) -> Option<Self> {
            unsafe {
                let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                ensure_gdiplus();

                let hinstance = GetModuleHandleW(null());
                let class_name = to_wide("AvaMinimalWindowV4");
                let hud_class_name = to_wide("AvaMinimalHudV4");
                let nudge_class_name = to_wide("AvaMinimalDailyNudgeV1");
                let app_icon = LoadIconW(hinstance, 1usize as *const u16);

                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: 0,
                    lpfnWndProc: Some(wnd_proc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: hinstance,
                    hIcon: app_icon,
                    hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                    hbrBackground: null_mut(),
                    lpszMenuName: null(),
                    lpszClassName: class_name.as_ptr(),
                    hIconSm: app_icon,
                };
                RegisterClassExW(&wc);

                let hud_wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: 0,
                    lpfnWndProc: Some(hud_wnd_proc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: hinstance,
                    hIcon: null_mut(),
                    hCursor: LoadCursorW(null_mut(), IDC_HAND),
                    hbrBackground: null_mut(),
                    lpszMenuName: null(),
                    lpszClassName: hud_class_name.as_ptr(),
                    hIconSm: null_mut(),
                };
                RegisterClassExW(&hud_wc);

                let nudge_wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: 0,
                    lpfnWndProc: Some(nudge_wnd_proc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: hinstance,
                    hIcon: null_mut(),
                    hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                    hbrBackground: null_mut(),
                    lpszMenuName: null(),
                    lpszClassName: nudge_class_name.as_ptr(),
                    hIconSm: null_mut(),
                };
                RegisterClassExW(&nudge_wc);

                let title = to_wide("AVA - AGNAA™ Voice Agent");
                let hwnd = CreateWindowExW(
                    0,
                    class_name.as_ptr(),
                    title.as_ptr(),
                    WS_OVERLAPPED
                        | WS_CAPTION
                        | WS_SYSMENU
                        | WS_MINIMIZEBOX
                        | WS_MAXIMIZEBOX
                        | WS_THICKFRAME,
                    CW_USEDEFAULT,
                    CW_USEDEFAULT,
                    560,
                    680,
                    null_mut(),
                    null_mut(),
                    hinstance,
                    null(),
                );
                if hwnd.is_null() {
                    return None;
                }

                let hud_title = to_wide("AVA Voice HUD");
                let hud_hwnd = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    hud_class_name.as_ptr(),
                    hud_title.as_ptr(),
                    WS_POPUP,
                    0,
                    0,
                    200,
                    48,
                    null_mut(),
                    null_mut(),
                    hinstance,
                    null(),
                );

                let s = dpi_scale(hwnd);
                let screen_w = GetSystemMetrics(SM_CXSCREEN);
                let screen_h = GetSystemMetrics(SM_CYSCREEN);
                let win_w = sc(560, s).min((screen_w - 32).max(400));
                let win_h = sc(680, s).min((screen_h - 48).max(480));
                let x = ((screen_w - win_w) / 2).max(0);
                let y = ((screen_h - win_h) / 2).max(0);
                MoveWindow(hwnd, x, y, win_w, win_h, 0);

                let nudge_title = to_wide("AVA Daily Time Saved");
                let nudge_hwnd = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    nudge_class_name.as_ptr(),
                    nudge_title.as_ptr(),
                    WS_POPUP,
                    0,
                    0,
                    434,
                    228,
                    null_mut(),
                    null_mut(),
                    hinstance,
                    null(),
                );

                let state = Box::new(WindowState {
                    main_hwnd: hwnd,
                    hud_hwnd,
                    hud_active: false,
                    nudge_hwnd,
                    nudge_active: false,
                    nudge_hovered: None,
                    nudge_copied: false,
                    nudge_hits: Vec::new(),
                    page: UiPage::Home,
                    supporter,
                    ref_input: String::new(),
                    ref_focused: false,
                    entries,
                    gamify,
                    words_formatted: words_formatted.to_string(),
                    time_saved_short: time_saved_short.to_string(),
                    time_compare_sub: time_compare_sub.to_string(),
                    model_label: model_label.to_string(),
                    lang_label: lang_label.to_string(),
                    mic_label: mic_label.to_string(),
                    sens_label: sens_label.to_string(),
                    hud_enabled,
                    live_preview_enabled,
                    autostart_enabled,
                    update_label: "Check Updates".to_string(),
                    update_ready: false,
                    status: "Hold [Ctrl + Win] to dictate  ·  Double-tap hands-free".to_string(),
                    live_text: String::new(),
                    visual_state: VisualState::Idle,
                    dark_mode,
                    scroll_y: 0,
                    max_scroll: 0,
                    viewport_top: 0,
                    viewport_bottom: 0,
                    thumb_travel: 1,
                    dragging_scroll: false,
                    drag_start_y: 0,
                    drag_start_scroll: 0,
                    hovered: None,
                    hovered_card: None,
                    copied_upi: false,
                    copied_card: None,
                    confirm_clear: false,
                    live_level: 0.0,
                    smooth_level: 0.0,
                    live_bands: [0.0; 3],
                    smooth_bands: [0.5; 3],
                    spring_vel: [0.0; 3],
                    anim_phase: 0,
                    cached_bg: null_mut(),
                    cached_bg_w: 0,
                    cached_bg_h: 0,
                    cached_bg_dark: dark_mode,
                    hits: Vec::new(),
                    card_rects: Vec::new(),
                    action_tx,
                });
                let state_ptr = Box::into_raw(state);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
                if !hud_hwnd.is_null() {
                    SetWindowLongPtrW(hud_hwnd, GWLP_USERDATA, state_ptr as isize);
                }
                if !nudge_hwnd.is_null() {
                    SetWindowLongPtrW(nudge_hwnd, GWLP_USERDATA, state_ptr as isize);
                }

                apply_dwm_theme(hwnd, dark_mode);
                ShowWindow(hwnd, SW_SHOW);
                SetTimer(hwnd, TIMER_IDLE_LIFE, 33, None);
                InvalidateRect(hwnd, null(), 0);
                Some(Self { hwnd, state_ptr })
            }
        }

        pub fn show(&self) {
            unsafe {
                if IsWindow(self.hwnd) == 0 {
                    return;
                }
                ShowWindow(self.hwnd, SW_RESTORE);
                SetForegroundWindow(self.hwnd);
                SetTimer(self.hwnd, TIMER_IDLE_LIFE, 33, None);
                InvalidateRect(self.hwnd, null(), 0);
            }
        }

        pub fn destroy(&self) {
            unsafe {
                if IsWindow(self.hwnd) != 0 {
                    let _ = KillTimer(self.hwnd, TIMER_IDLE_LIFE);
                    let _ = KillTimer(self.hwnd, TIMER_ACTIVE_ANIM);
                    let _ = KillTimer(self.hwnd, TIMER_HUD_AUTOHIDE);
                    if !self.state_ptr.is_null() {
                        let st = &mut *self.state_ptr;
                        st.hud_active = false;
                        st.nudge_active = false;
                        if !st.hud_hwnd.is_null() && IsWindow(st.hud_hwnd) != 0 {
                            ShowWindow(st.hud_hwnd, SW_HIDE);
                            SetWindowLongPtrW(st.hud_hwnd, GWLP_USERDATA, 0);
                            DestroyWindow(st.hud_hwnd);
                            st.hud_hwnd = null_mut();
                        }
                        if !st.nudge_hwnd.is_null() && IsWindow(st.nudge_hwnd) != 0 {
                            ShowWindow(st.nudge_hwnd, SW_HIDE);
                            SetWindowLongPtrW(st.nudge_hwnd, GWLP_USERDATA, 0);
                            DestroyWindow(st.nudge_hwnd);
                            st.nudge_hwnd = null_mut();
                        }
                    }
                    DestroyWindow(self.hwnd);
                }
            }
        }

        pub fn set_live_modulation(&self, level: f32, bands: [f32; 3]) {
            unsafe {
                if !self.state_ptr.is_null() {
                    let st = &mut *self.state_ptr;
                    st.live_level = level.clamp(0.0, 1.0);
                    st.live_bands = [
                        bands[0].clamp(0.0, 1.0),
                        bands[1].clamp(0.0, 1.0),
                        bands[2].clamp(0.0, 1.0),
                    ];
                }
            }
        }

        pub fn set_live_transcript(&self, text: &str) {
            unsafe {
                if !self.state_ptr.is_null() {
                    let st = &mut *self.state_ptr;
                    if st.live_text != text {
                        st.live_text = text.to_string();
                        if st.hud_active && st.hud_enabled {
                            paint_hud_layered(st);
                        }
                        if IsWindowVisible(self.hwnd) != 0 && st.page == UiPage::Home {
                            let mut cli: RECT = std::mem::zeroed();
                            GetClientRect(self.hwnd, &mut cli);
                            let s = dpi_scale(self.hwnd);
                            let dirty = RECT {
                                left: 0,
                                top: sc(130, s),
                                right: cli.right,
                                bottom: sc(196, s),
                            };
                            InvalidateRect(self.hwnd, &dirty, 0);
                        }
                    }
                }
            }
        }

        pub fn set_status(&self, status: &str, visual_state: VisualState) {
            unsafe {
                if !self.state_ptr.is_null() {
                    let st = &mut *self.state_ptr;
                    let was_motion = st.visual_state.is_active_motion();
                    st.status = status.to_string();
                    st.visual_state = visual_state;
                    if !visual_state.is_active_motion() {
                        st.live_level = 0.0;
                        st.live_bands = [0.5; 3];
                    }
                    if !matches!(visual_state, VisualState::Recording | VisualState::Processing) {
                        st.live_text.clear();
                    }

                    if visual_state.is_active_motion() {
                        KillTimer(self.hwnd, TIMER_IDLE_LIFE);
                        KillTimer(self.hwnd, TIMER_HUD_AUTOHIDE);
                        st.hud_active = st.hud_enabled;
                        SetTimer(self.hwnd, TIMER_ACTIVE_ANIM, 18, None);
                        if st.hud_enabled && !st.hud_hwnd.is_null() {
                            paint_hud_layered(st);
                            ShowWindow(st.hud_hwnd, SW_SHOWNOACTIVATE);
                        }
                    } else if matches!(visual_state, VisualState::Success | VisualState::Error) {
                        KillTimer(self.hwnd, TIMER_IDLE_LIFE);
                        st.anim_phase = 1;
                        SetTimer(self.hwnd, TIMER_ACTIVE_ANIM, 18, None);
                        SetTimer(self.hwnd, TIMER_HUD_AUTOHIDE, 760, None);
                        if was_motion && st.hud_enabled && !st.hud_hwnd.is_null() {
                            st.hud_active = true;
                            paint_hud_layered(st);
                            ShowWindow(st.hud_hwnd, SW_SHOWNOACTIVATE);
                        } else {
                            st.hud_active = false;
                        }
                    } else {
                        KillTimer(self.hwnd, TIMER_ACTIVE_ANIM);
                        KillTimer(self.hwnd, TIMER_HUD_AUTOHIDE);
                        st.hud_active = false;
                        if !st.hud_hwnd.is_null() {
                            ShowWindow(st.hud_hwnd, SW_HIDE);
                        }
                        if IsWindowVisible(self.hwnd) != 0 {
                            SetTimer(self.hwnd, TIMER_IDLE_LIFE, 33, None);
                        }
                    }
                    if IsWindowVisible(self.hwnd) != 0 {
                        InvalidateRect(self.hwnd, null(), 0);
                    }
                }
            }
        }

        pub fn set_model_and_lang(&self, model_label: &str, lang_label: &str) {
            unsafe {
                if !self.state_ptr.is_null() {
                    (*self.state_ptr).model_label = model_label.to_string();
                    (*self.state_ptr).lang_label = lang_label.to_string();
                    if IsWindowVisible(self.hwnd) != 0 {
                        InvalidateRect(self.hwnd, null(), 0);
                    }
                }
            }
        }

        pub fn set_mic_and_sens(&self, mic_label: &str, sens_label: &str) {
            unsafe {
                if !self.state_ptr.is_null() {
                    (*self.state_ptr).mic_label = mic_label.to_string();
                    (*self.state_ptr).sens_label = sens_label.to_string();
                    if IsWindowVisible(self.hwnd) != 0 {
                        InvalidateRect(self.hwnd, null(), 0);
                    }
                }
            }
        }

        pub fn set_update_ui(&self, label: &str, ready: bool) {
            unsafe {
                if !self.state_ptr.is_null() {
                    let st = &mut *self.state_ptr;
                    st.update_label = label.to_string();
                    st.update_ready = ready;
                    if IsWindowVisible(self.hwnd) != 0 {
                        InvalidateRect(self.hwnd, null(), 0);
                    }
                }
            }
        }

        pub fn set_entries(
            &self,
            entries: Vec<UiEntry>,
            gamify: GamifyProfile,
            words_formatted: &str,
            time_saved_short: &str,
            time_compare_sub: &str,
        ) {
            unsafe {
                if !self.state_ptr.is_null() {
                    let st = &mut *self.state_ptr;
                    st.entries = entries;
                    st.gamify = gamify;
                    st.words_formatted = words_formatted.to_string();
                    st.time_saved_short = time_saved_short.to_string();
                    st.time_compare_sub = time_compare_sub.to_string();
                    st.confirm_clear = false;
                    if st.entries.is_empty() {
                        st.scroll_y = 0;
                    }
                    if st.nudge_active {
                        paint_daily_nudge_layered(st);
                    }
                    if IsWindowVisible(self.hwnd) != 0 {
                        InvalidateRect(self.hwnd, null(), 0);
                    }
                }
            }
        }

        pub fn set_supporter(
            &self,
            info: SupporterUiInfo,
            gamify: GamifyProfile,
            clear_input: bool,
            status_msg: Option<(&str, VisualState)>,
        ) {
            unsafe {
                if !self.state_ptr.is_null() {
                    let st = &mut *self.state_ptr;
                    let became_active = info.active;
                    st.supporter = info;
                    st.gamify = gamify;
                    if clear_input {
                        st.ref_input.clear();
                        st.ref_focused = false;
                    }
                    if let Some((msg, kind)) = status_msg {
                        st.status = msg.to_string();
                        st.visual_state = kind;
                    }
                    if became_active && st.nudge_active {
                        hide_daily_nudge_internal(st);
                    }
                    if IsWindowVisible(self.hwnd) != 0 {
                        InvalidateRect(self.hwnd, null(), 0);
                    }
                }
            }
        }

        pub fn show_daily_nudge(&self) {
            unsafe {
                if !self.state_ptr.is_null() {
                    let st = &mut *self.state_ptr;
                    if st.nudge_hwnd.is_null() {
                        return;
                    }
                    st.nudge_copied = false;
                    st.nudge_hovered = None;
                    st.nudge_active = true;
                    paint_daily_nudge_layered(st);
                    ShowWindow(st.nudge_hwnd, SW_SHOWNOACTIVATE);
                    SetTimer(st.nudge_hwnd, TIMER_NUDGE_AUTOHIDE, 24_000, None);
                }
            }
        }
    }

    unsafe fn hide_daily_nudge_internal(st: &mut WindowState) {
        st.nudge_active = false;
        st.nudge_hovered = None;
        if !st.nudge_hwnd.is_null() {
            KillTimer(st.nudge_hwnd, TIMER_NUDGE_AUTOHIDE);
            KillTimer(st.nudge_hwnd, TIMER_NUDGE_COPY);
            ShowWindow(st.nudge_hwnd, SW_HIDE);
        }
    }

    unsafe fn apply_dwm_theme(hwnd: HWND, dark: bool) {
        let pal = palette(dark);
        let dark_val: i32 = if dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &dark_val as *const _ as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let cap_col = rgb(pal.bg.0, pal.bg.1, pal.bg.2);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR as u32,
            &cap_col as *const _ as *const c_void,
            std::mem::size_of::<COLORREF>() as u32,
        );
        let txt_col = rgb(pal.ink.0, pal.ink.1, pal.ink.2);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TEXT_COLOR as u32,
            &txt_col as *const _ as *const c_void,
            std::mem::size_of::<COLORREF>() as u32,
        );
        let bdr_col = if dark { rgb(30, 58, 138) } else { rgb(219, 224, 234) };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            &bdr_col as *const _ as *const c_void,
            std::mem::size_of::<COLORREF>() as u32,
        );
    }

    unsafe fn advance_wave_animation(st: &mut WindowState) {
        st.anim_phase = st.anim_phase.wrapping_add(1);
        let p = st.anim_phase as f32;
        let target_lvl = match st.visual_state {
            VisualState::Recording => st.live_level.max(0.04),
            VisualState::Speaking => 0.42 + 0.34 * (p * 0.14).sin().abs(),
            VisualState::Processing => 0.35,
            _ => 0.0,
        };
        st.smooth_level = (st.smooth_level * 0.25 + target_lvl * 0.75).clamp(0.0, 1.0);

        let band_avg = (st.live_bands[0] + st.live_bands[1] + st.live_bands[2]) / 3.0;
        for i in 0..3 {
            let target_band = match st.visual_state {
                VisualState::Recording => {
                    // Inter-band modulation contrast boost preserves lively voice separation inside 90%-110%
                    let raw = st.live_bands[i];
                    let rel = (raw - band_avg) * 0.55;
                    (raw + rel).clamp(0.0, 1.0)
                }
                VisualState::Speaking => {
                    let phase_off = [0.0f32, 1.35, 2.55][i];
                    0.22 + ((p * 0.22 + phase_off).sin() * 0.5 + 0.5) * 0.72
                }
                VisualState::Processing => 0.25 + ((p * 0.16 - (i as f32) * 0.9).sin() * 0.5 + 0.5) * 0.50,
                _ => 0.5, // Idle center = exact 100% scale
            };
            // Underdamped spring physics (stiffness = 0.24, damping = 0.72) for tactile bounce
            st.spring_vel[i] = (st.spring_vel[i] + (target_band - st.smooth_bands[i]) * 0.24) * 0.72;
            st.smooth_bands[i] = (st.smooth_bands[i] + st.spring_vel[i]).clamp(0.0, 1.0);
        }
    }

    fn tail_caption_text(raw: &str, max_chars: usize) -> String {
        let clean = raw.trim();
        let count = clean.chars().count();
        if count <= max_chars {
            clean.to_string()
        } else {
            let tail: String = clean.chars().skip(count - max_chars + 1).collect();
            format!("…{tail}")
        }
    }

    unsafe extern "system" fn hud_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowState;
        match msg {
            WM_ERASEBKGND => 1,
            WM_LBUTTONDOWN => {
                if !state_ptr.is_null() {
                    let st = &*state_ptr;
                    ShowWindow(st.main_hwnd, SW_RESTORE);
                    SetForegroundWindow(st.main_hwnd);
                    InvalidateRect(st.main_hwnd, null(), 0);
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe fn paint_hud_layered(st: &WindowState) {
        if st.hud_hwnd.is_null() {
            return;
        }
        let s = dpi_scale(st.main_hwnd);
        let show_caption = st.visual_state == VisualState::Recording && !st.live_text.trim().is_empty();
        let pad_x = sc(6, s);
        let pad_y = sc(5, s);
        let pw = if show_caption { sc(368, s) } else { sc(166, s) };
        let ph = sc(40, s);
        let w = pw + pad_x * 2;
        let h = ph + pad_y * 2;

        let mut work_rc = RECT {
            left: 0,
            top: 0,
            right: GetSystemMetrics(SM_CXSCREEN),
            bottom: GetSystemMetrics(SM_CYSCREEN),
        };
        let _ = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut work_rc as *mut _ as *mut c_void,
            0,
        );
        let dst_x = work_rc.left + ((work_rc.right - work_rc.left) - w) / 2;
        let dst_y = work_rc.bottom - h - sc(14, s);

        let screen_dc = windows_sys::Win32::Graphics::Gdi::GetDC(null_mut());
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [std::mem::zeroed()],
        };
        let mut bits: *mut c_void = null_mut();
        let dib = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if dib.is_null() {
            DeleteDC(mem_dc);
            windows_sys::Win32::Graphics::Gdi::ReleaseDC(null_mut(), screen_dc);
            return;
        }
        let old_bmp = SelectObject(mem_dc, dib as _);

        let mut gp: *mut GpGraphics = null_mut();
        GdipCreateFromHDC(mem_dc, &mut gp);
        if !gp.is_null() {
            GdipSetSmoothingMode(gp, SmoothingModeAntiAlias8x8);
            GdipGraphicsClear(gp, 0);

            let x = pad_x as f32;
            let y = pad_y as f32;
            let fpw = pw as f32;
            let fph = ph as f32;
            let r = fph * 0.5;

            gp_fill_round_rect(
                gp,
                x,
                y + 2.0,
                fpw,
                fph,
                r,
                argb(if st.dark_mode { 72 } else { 20 }, 0, 0, 0),
                None,
            );
            let (g_fill, g_rim) = if st.dark_mode {
                (argb(242, 24, 26, 33), argb(165, 59, 130, 246))
            } else {
                (argb(248, 255, 255, 255), argb(155, 30, 64, 175))
            };
            gp_fill_round_rect(gp, x, y, fpw, fph, r, g_fill, Some(g_rim));

            if show_caption {
                gp_draw_ava_triangles(
                    gp,
                    x + 40.0 * s,
                    y + fph * 0.5,
                    48.0 * s,
                    st.visual_state.mark_kind(),
                    st.smooth_level,
                    st.smooth_bands,
                    st.anim_phase,
                    st.dark_mode,
                );
                let caption = tail_caption_text(&st.live_text, 44);
                let txt_col = if st.dark_mode {
                    argb(245, 243, 244, 246)
                } else {
                    argb(255, 17, 24, 39)
                };
                gp_draw_text(
                    gp,
                    &caption,
                    x + 74.0 * s,
                    y,
                    fpw - 88.0 * s,
                    fph,
                    9.5,
                    false,
                    txt_col,
                    false,
                );
            } else {
                gp_draw_ava_triangles(
                    gp,
                    x + 46.0 * s,
                    y + fph * 0.5,
                    52.0 * s,
                    st.visual_state.mark_kind(),
                    st.smooth_level,
                    st.smooth_bands,
                    st.anim_phase,
                    st.dark_mode,
                );
                let lbl = match st.visual_state {
                    VisualState::Recording => "Listening",
                    VisualState::Processing => "Working",
                    VisualState::Speaking => "Speaking",
                    VisualState::Success => "Pasted",
                    VisualState::Error => "Error",
                    VisualState::Idle => "Ready",
                };
                let lbl_col = if st.visual_state == VisualState::Error {
                    argb(255, 167, 139, 250)
                } else if st.visual_state == VisualState::Success {
                    argb(255, 167, 139, 250)
                } else if st.dark_mode {
                    argb(255, 255, 255, 255)
                } else {
                    argb(255, 10, 12, 16)
                };
                gp_draw_text(
                    gp,
                    lbl,
                    x + 86.0 * s,
                    y,
                    fpw - 98.0 * s,
                    fph,
                    9.5,
                    true,
                    lbl_col,
                    true,
                );
            }

            GdipDeleteGraphics(gp);
        }

        let pt_dst = POINT { x: dst_x, y: dst_y };
        let sz = SIZE { cx: w, cy: h };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            st.hud_hwnd,
            null_mut(),
            &pt_dst,
            &sz,
            mem_dc,
            &pt_src,
            0,
            &blend,
            ULW_ALPHA,
        );

        SelectObject(mem_dc, old_bmp);
        DeleteObject(dib as _);
        DeleteDC(mem_dc);
        windows_sys::Win32::Graphics::Gdi::ReleaseDC(null_mut(), screen_dc);
    }
    unsafe fn nudge_hit_test(st: &WindowState, x: i32, y: i32) -> Option<NudgeHitId> {
        for &(rc, id) in st.nudge_hits.iter().rev() {
            if x >= rc.left && x <= rc.right && y >= rc.top && y <= rc.bottom {
                return Some(id);
            }
        }
        None
    }

    unsafe extern "system" fn nudge_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowState;
        match msg {
            WM_ERASEBKGND => 1,
            WM_SETCURSOR => {
                let hit_code = (lparam & 0xFFFF) as u32;
                if hit_code == HTCLIENT && !state_ptr.is_null() {
                    let st = &*state_ptr;
                    if st.nudge_hovered.is_some() {
                        SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                        return 1;
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_MOUSEMOVE => {
                if !state_ptr.is_null() {
                    let st = &mut *state_ptr;
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tme);
                    KillTimer(hwnd, TIMER_NUDGE_AUTOHIDE);
                    let mx = (lparam & 0xFFFF) as i16 as i32;
                    let my = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                    let nh = nudge_hit_test(st, mx, my);
                    if nh != st.nudge_hovered {
                        st.nudge_hovered = nh;
                        paint_daily_nudge_layered(st);
                    }
                }
                0
            }
            WM_MOUSELEAVE_MSG => {
                if !state_ptr.is_null() {
                    let st = &mut *state_ptr;
                    st.nudge_hovered = None;
                    paint_daily_nudge_layered(st);
                    SetTimer(hwnd, TIMER_NUDGE_AUTOHIDE, 12_000, None);
                }
                0
            }
            WM_LBUTTONDOWN => {
                if !state_ptr.is_null() {
                    let st = &mut *state_ptr;
                    let mx = (lparam & 0xFFFF) as i16 as i32;
                    let my = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                    if let Some(hit) = nudge_hit_test(st, mx, my) {
                        match hit {
                            NudgeHitId::Close => hide_daily_nudge_internal(st),
                            NudgeHitId::CopyUpi => {
                                if let Ok(mut cb) = Clipboard::new() {
                                    let _ = cb.set_text(UPI_ID.to_string());
                                }
                                st.nudge_copied = true;
                                paint_daily_nudge_layered(st);
                                SetTimer(hwnd, TIMER_NUDGE_COPY, 1600, None);
                            }
                            NudgeHitId::Razorpay => {
                                let _ = st.action_tx.send(UiAction::OpenRazorpay);
                            }
                            NudgeHitId::ConfirmPaid => {
                                hide_daily_nudge_internal(st);
                                st.page = UiPage::Support;
                                st.ref_focused = true;
                                st.hovered = None;
                                st.hovered_card = None;
                                ShowWindow(st.main_hwnd, SW_RESTORE);
                                SetForegroundWindow(st.main_hwnd);
                                InvalidateRect(st.main_hwnd, null(), 0);
                            }
                        }
                    }
                }
                0
            }
            WM_TIMER => {
                if !state_ptr.is_null() {
                    let st = &mut *state_ptr;
                    if wparam == TIMER_NUDGE_COPY {
                        KillTimer(hwnd, TIMER_NUDGE_COPY);
                        st.nudge_copied = false;
                        if st.nudge_active {
                            paint_daily_nudge_layered(st);
                        }
                    } else if wparam == TIMER_NUDGE_AUTOHIDE {
                        hide_daily_nudge_internal(st);
                    }
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe fn paint_daily_nudge_card_at(
        gp: *mut GpGraphics,
        x0: i32,
        y0: i32,
        cw: i32,
        ch: i32,
        s: f32,
        st: &mut WindowState,
        collect_hits: bool,
    ) {
        let pal = palette(st.dark_mode);
        let f = UiFonts::new(s);
        let card_rc = rect(x0, y0, cw, ch);

        let top_h = sc(38, s);
        let close_sz = sc(24, s);
        let close_rc = rect(x0 + cw - sc(12, s) - close_sz, y0 + sc(10, s), close_sz, close_sz);

        let qr_sz = sc(118, s);
        let qr_x = x0 + sc(14, s);
        let qr_y = y0 + top_h + sc(14, s);

        let rx = qr_x + qr_sz + sc(14, s);
        let rw = (x0 + cw - sc(14, s) - rx).max(sc(180, s));
        let kpi_y = qr_y - sc(2, s);
        let saved_lbl = format!("{} saved", st.time_saved_short);
        let words_lbl = format!("{} words", st.words_formatted);
        let words_w = sc(78, s);
        let words_rc = rect(rx + rw - words_w, kpi_y + sc(3, s), words_w, sc(18, s));

        let org_y = kpi_y + sc(28, s);
        let upi_pill_rc = rect(rx, org_y + sc(36, s), rw, sc(22, s));

        let btn_y = y0 + ch - sc(42, s);
        let btn_h = sc(28, s);
        let gap = sc(6, s);
        let b1_w = sc(76, s);
        let b2_w = sc(74, s);
        let b3_w = (rw - b1_w - b2_w - gap * 2).max(sc(80, s));
        let b_copy = rect(rx, btn_y, b1_w, btn_h);
        let b_rzp = rect(b_copy.right + gap, btn_y, b2_w, btn_h);
        let b_paid = rect(b_rzp.right + gap, btn_y, b3_w, btn_h);

        if collect_hits {
            st.nudge_hits.clear();
            st.nudge_hits.push((close_rc, NudgeHitId::Close));
            st.nudge_hits.push((b_copy, NudgeHitId::CopyUpi));
            st.nudge_hits.push((b_rzp, NudgeHitId::Razorpay));
            st.nudge_hits.push((b_paid, NudgeHitId::ConfirmPaid));
        }

        gp_fill_round_rect(
            gp,
            (x0 + sc(1, s)) as f32,
            (y0 + sc(3, s)) as f32,
            cw as f32,
            ch as f32,
            16.0 * s,
            argb(if st.dark_mode { 110 } else { 28 }, 0, 0, 0),
            None,
        );
        rui_card(gp, card_rc, 16.0 * s, &pal, true, false, false);
        crate::win_gfx::gp_fill_rect(
            gp,
            (x0 + sc(14, s)) as f32,
            (y0 + top_h + sc(4, s)) as f32,
            (cw - sc(28, s)) as f32,
            1.0,
            pal.divider,
        );

        gp_draw_ava_triangles(
            gp,
            (x0 + sc(26, s)) as f32,
            (y0 + sc(22, s)) as f32,
            24.0 * s,
            0,
            0.0,
            [0.0; 3],
            0,
            st.dark_mode,
        );
        rui_button(
            gp,
            close_rc,
            6.0 * s,
            &pal,
            RuiBtnVariant::Ghost,
            st.nudge_hovered == Some(NudgeHitId::Close),
        );
        gp_draw_agnaa_upi_qr(gp, qr_x as f32, qr_y as f32, qr_sz as f32, st.dark_mode);

        let w_fg = rui_badge_bg(gp, words_rc, 5.0 * s, &pal, RuiBadgeTone::Muted);
        let u_fg = rui_badge_bg(gp, upi_pill_rc, 11.0 * s, &pal, RuiBadgeTone::Blue);
        rui_button(
            gp,
            b_copy,
            7.0 * s,
            &pal,
            RuiBtnVariant::Primary,
            st.nudge_hovered == Some(NudgeHitId::CopyUpi),
        );
        rui_button(
            gp,
            b_rzp,
            7.0 * s,
            &pal,
            RuiBtnVariant::Outline,
            st.nudge_hovered == Some(NudgeHitId::Razorpay),
        );
        rui_button(
            gp,
            b_paid,
            7.0 * s,
            &pal,
            RuiBtnVariant::Secondary,
            st.nudge_hovered == Some(NudgeHitId::ConfirmPaid),
        );

        f.typo.draw_single(
            gp,
            f.btn,
            "AVA",
            rect(x0 + sc(46, s), y0 + sc(10, s), sc(90, s), sc(24, s)),
            c_argb(pal.ink, 255),
            0,
        );
        let rank_lbl = format!("LV {} · {}", st.gamify.level, st.gamify.rank.to_ascii_uppercase());
        let rank_rc = rect(close_rc.left - sc(138, s), y0 + sc(12, s), sc(130, s), sc(20, s));
        let r_fg = rui_badge_bg(gp, rank_rc, 10.0 * s, &pal, RuiBadgeTone::Violet);
        gp_draw_rank_shield(gp, (rank_rc.left + sc(11, s)) as f32, (rank_rc.top + sc(10, s)) as f32, 11.5 * s, st.gamify.level, st.dark_mode);
        f.typo.draw_single(gp, f.stat_lbl, &rank_lbl, rect(rank_rc.left + sc(18, s), rank_rc.top, rank_rc.right - (rank_rc.left + sc(22, s)), sc(20, s)), r_fg, 1);
        f.typo.draw_single(gp, f.btn, "×", close_rc, c_argb(pal.muted, 255), 1);

        let f_kpi = f.typo.font(20.0 * s, true);
        f.typo.draw_single(
            gp,
            f_kpi,
            &saved_lbl,
            rect(rx, kpi_y - sc(2, s), rw - words_w - sc(6, s), sc(26, s)),
            c_argb(pal.violet, 255),
            0,
        );
        if !f_kpi.is_null() {
            GdipDeleteFont(f_kpi);
        }
        f.typo.draw_single(gp, f.stat_lbl, &words_lbl, words_rc, w_fg, 1);

        f.typo.draw_single(
            gp,
            f.btn,
            "AVA - AGNAA™ VOICE AGENT",
            rect(rx, org_y, rw, sc(16, s)),
            c_argb(pal.ink, 255),
            0,
        );
        f.typo.draw_single(
            gp,
            f.meta,
            "AGNAA FOUNDATION",
            rect(rx, org_y + sc(17, s), rw, sc(16, s)),
            c_argb(pal.muted, 255),
            0,
        );
        f.typo.draw_single(gp, f.stat_lbl, "UPI: 8826214348@ybl", upi_pill_rc, u_fg, 1);

        let f_sm = f.typo.font(11.0 * s, true);
        f.typo.draw_single(
            gp,
            f_sm,
            if st.nudge_copied { "Copied!" } else { "Copy UPI" },
            b_copy,
            argb(255, 255, 255, 255),
            1,
        );
        f.typo.draw_single(gp, f_sm, "Razorpay", b_rzp, c_argb(pal.ink, 255), 1);
        f.typo.draw_single(gp, f_sm, "Verify", b_paid, c_argb(pal.ink, 255), 1);
        if !f_sm.is_null() {
            GdipDeleteFont(f_sm);
        }

        f.typo.draw_single(
            gp,
            f.meta,
            "90d mute on verify",
            rect(qr_x, y0 + ch - sc(32, s), qr_sz + sc(4, s), sc(22, s)),
            c_argb(pal.muted, 255),
            0,
        );
    }

    unsafe fn paint_daily_nudge_layered(st: &mut WindowState) {
        if st.nudge_hwnd.is_null() {
            return;
        }
        let s = dpi_scale(st.main_hwnd);
        let pad_x = sc(8, s);
        let pad_y = sc(8, s);
        let cw = sc(418, s);
        let ch = sc(212, s);
        let w = cw + pad_x * 2;
        let h = ch + pad_y * 2;

        let mut work_rc = RECT {
            left: 0,
            top: 0,
            right: GetSystemMetrics(SM_CXSCREEN),
            bottom: GetSystemMetrics(SM_CYSCREEN),
        };
        let _ = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut work_rc as *mut _ as *mut c_void,
            0,
        );
        let dst_x = (work_rc.right - w - sc(12, s)).max(work_rc.left);
        let dst_y = (work_rc.bottom - h - sc(12, s)).max(work_rc.top);

        let screen_dc = windows_sys::Win32::Graphics::Gdi::GetDC(null_mut());
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [std::mem::zeroed()],
        };
        let mut bits: *mut c_void = null_mut();
        let dib = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if dib.is_null() {
            DeleteDC(mem_dc);
            windows_sys::Win32::Graphics::Gdi::ReleaseDC(null_mut(), screen_dc);
            return;
        }
        let old_bmp = SelectObject(mem_dc, dib as _);

        let mut gp: *mut GpGraphics = null_mut();
        GdipCreateFromHDC(mem_dc, &mut gp);
        if !gp.is_null() {
            GdipSetSmoothingMode(gp, SmoothingModeAntiAlias8x8);
            GdipGraphicsClear(gp, 0);
            paint_daily_nudge_card_at(gp, pad_x, pad_y, cw, ch, s, st, true);
            GdipDeleteGraphics(gp);
        }

        let pt_dst = POINT { x: dst_x, y: dst_y };
        let sz = SIZE { cx: w, cy: h };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            st.nudge_hwnd,
            null_mut(),
            &pt_dst,
            &sz,
            mem_dc,
            &pt_src,
            0,
            &blend,
            ULW_ALPHA,
        );

        SelectObject(mem_dc, old_bmp);
        DeleteObject(dib as _);
        DeleteDC(mem_dc);
        windows_sys::Win32::Graphics::Gdi::ReleaseDC(null_mut(), screen_dc);
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowState;

        match msg {
            WM_CLOSE => {
                KillTimer(hwnd, TIMER_IDLE_LIFE);
                ShowWindow(hwnd, SW_HIDE);
                0
            }
            WM_DESTROY => {
                if !state_ptr.is_null() {
                    let st = &mut *state_ptr;
                    if !st.cached_bg.is_null() {
                        DeleteObject(st.cached_bg as _);
                        st.cached_bg = null_mut();
                    }
                    if !st.hud_hwnd.is_null() && IsWindow(st.hud_hwnd) != 0 {
                        SetWindowLongPtrW(st.hud_hwnd, GWLP_USERDATA, 0);
                        DestroyWindow(st.hud_hwnd);
                        st.hud_hwnd = null_mut();
                    }
                    if !st.nudge_hwnd.is_null() && IsWindow(st.nudge_hwnd) != 0 {
                        SetWindowLongPtrW(st.nudge_hwnd, GWLP_USERDATA, 0);
                        DestroyWindow(st.nudge_hwnd);
                        st.nudge_hwnd = null_mut();
                    }
                }
                0
            }
            WM_ERASEBKGND => 1,
            WM_GETMINMAXINFO => {
                let mmi = &mut *(lparam as *mut MINMAXINFO);
                let s = dpi_scale(hwnd);
                mmi.ptMinTrackSize.x = sc(450, s);
                mmi.ptMinTrackSize.y = sc(540, s);
                0
            }
            WM_SIZE => {
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_DPICHANGED => {
                let suggested = &*(lparam as *const RECT);
                MoveWindow(
                    hwnd,
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    1,
                );
                0
            }
            WM_SETCURSOR => {
                let hit_code = (lparam & 0xFFFF) as u32;
                if hit_code == HTCLIENT && !state_ptr.is_null() {
                    let st = &*state_ptr;
                    if st.hovered.is_some() {
                        SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                        return 1;
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_MOUSEMOVE => {
                if !state_ptr.is_null() {
                    let st = &mut *state_ptr;
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tme);

                    let mx = (lparam & 0xFFFF) as i16 as i32;
                    let my = ((lparam >> 16) & 0xFFFF) as i16 as i32;

                    if st.dragging_scroll && st.max_scroll > 0 && st.thumb_travel > 0 {
                        let dy = my - st.drag_start_y;
                        let delta_scroll =
                            ((dy as f64) * (st.max_scroll as f64) / (st.thumb_travel as f64))
                                .round() as i32;
                        st.scroll_y = (st.drag_start_scroll + delta_scroll).clamp(0, st.max_scroll);
                        InvalidateRect(hwnd, null(), 0);
                        return 0;
                    }

                    let new_hit = hit_test(st, mx, my);
                    let new_card = if st.page == UiPage::Home {
                        card_hit_test(st, mx, my)
                    } else {
                        None
                    };
                    if new_hit != st.hovered || new_card != st.hovered_card {
                        st.hovered = new_hit;
                        st.hovered_card = new_card;
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                0
            }
            WM_MOUSELEAVE_MSG => {
                if !state_ptr.is_null() {
                    let st = &mut *state_ptr;
                    if st.hovered.is_some() || st.hovered_card.is_some() {
                        st.hovered = None;
                        st.hovered_card = None;
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                0
            }
            WM_LBUTTONDOWN => {
                if !state_ptr.is_null() {
                    let st = &mut *state_ptr;
                    let mx = (lparam & 0xFFFF) as i16 as i32;
                    let my = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                    let hit_opt = hit_test(st, mx, my);
                    if st.ref_focused && !matches!(hit_opt, Some(HitId::RefInputBox) | Some(HitId::VerifyRefBtn)) {
                        st.ref_focused = false;
                        InvalidateRect(hwnd, null(), 0);
                    }
                    if let Some(hit) = hit_opt {
                        match hit {
                            HitId::TabHome | HitId::TabSettings | HitId::TabSupport => {
                                st.page = match hit {
                                    HitId::TabHome => UiPage::Home,
                                    HitId::TabSettings => UiPage::Settings,
                                    _ => UiPage::Support,
                                };
                                st.confirm_clear = false;
                                st.hovered = None;
                                st.hovered_card = None;
                                InvalidateRect(hwnd, null(), 0);
                            }
                            HitId::ThemeBtn => {
                                st.dark_mode = !st.dark_mode;
                                apply_dwm_theme(hwnd, st.dark_mode);
                                if st.hud_active {
                                    paint_hud_layered(st);
                                }
                                if st.nudge_active {
                                    paint_daily_nudge_layered(st);
                                }
                                let _ = st.action_tx.send(UiAction::ToggleTheme(st.dark_mode));
                                InvalidateRect(hwnd, null(), 0);
                            }
                            HitId::HideBtn => {
                                KillTimer(hwnd, TIMER_IDLE_LIFE);
                                ShowWindow(hwnd, SW_HIDE);
                            }
                            HitId::SiteLinkBtn => {
                                let _ = st.action_tx.send(UiAction::OpenSite);
                            }
                            HitId::RazorpayBtn => {
                                let _ = st.action_tx.send(UiAction::OpenRazorpay);
                            }
                            HitId::RefInputBox => {
                                st.ref_focused = true;
                                InvalidateRect(hwnd, null(), 0);
                            }
                            HitId::VerifyRefBtn => {
                                let raw = if st.ref_input.trim().is_empty() {
                                    Clipboard::new().ok().and_then(|mut cb| cb.get_text().ok()).unwrap_or_default()
                                } else {
                                    st.ref_input.clone()
                                };
                                st.ref_input = raw.trim().chars().take(40).collect();
                                let _ = st.action_tx.send(UiAction::VerifySupporter(st.ref_input.clone()));
                                InvalidateRect(hwnd, null(), 0);
                            }
                            HitId::ClearSupporterBtn => {
                                let _ = st.action_tx.send(UiAction::ClearSupporter);
                            }
                            HitId::PreviewNudgeBtn => {
                                let _ = st.action_tx.send(UiAction::PreviewDailyNudge);
                            }
                            HitId::ModelChoice(idx) => {
                                let key = match idx {
                                    0 => "parakeet-v3",
                                    1 => "intl-base",
                                    2 => "intl-small",
                                    _ => "turbo-v3",
                                };
                                let _ = st.action_tx.send(UiAction::SelectModelKey(key.to_string()));
                            }
                            HitId::LangBtn => {
                                let _ = st.action_tx.send(UiAction::ToggleLang);
                            }
                            HitId::MicBtn => {
                                let _ = st.action_tx.send(UiAction::CycleMic);
                            }
                            HitId::SensChoice(idx) => {
                                let key = match idx {
                                    0 => "auto",
                                    1 => "boost6",
                                    2 => "boost12",
                                    _ => "soft",
                                };
                                let _ = st.action_tx.send(UiAction::SelectSensKey(key.to_string()));
                            }
                            HitId::TestMicBtn => {
                                let _ = st.action_tx.send(UiAction::TestMic);
                            }
                            HitId::LivePreviewToggle => {
                                st.live_preview_enabled = !st.live_preview_enabled;
                                let _ = st
                                    .action_tx
                                    .send(UiAction::ToggleLivePreview(st.live_preview_enabled));
                                InvalidateRect(hwnd, null(), 0);
                            }
                            HitId::HudToggle => {
                                st.hud_enabled = !st.hud_enabled;
                                if !st.hud_enabled && !st.hud_hwnd.is_null() {
                                    ShowWindow(st.hud_hwnd, SW_HIDE);
                                    st.hud_active = false;
                                }
                                let _ = st.action_tx.send(UiAction::ToggleHud(st.hud_enabled));
                                InvalidateRect(hwnd, null(), 0);
                            }
                            HitId::AutostartToggle => {
                                st.autostart_enabled = !st.autostart_enabled;
                                let _ = st
                                    .action_tx
                                    .send(UiAction::ToggleAutostart(st.autostart_enabled));
                                InvalidateRect(hwnd, null(), 0);
                            }
                            HitId::ExportMdBtn => {
                                let _ = st.action_tx.send(UiAction::ExportMd);
                            }
                            HitId::OpenJournalBtn => {
                                let _ = st.action_tx.send(UiAction::OpenJournal);
                            }
                            HitId::UpdateBtn => {
                                let _ = st.action_tx.send(UiAction::UpdateAction);
                            }
                            HitId::CopyLastBtn => {
                                let _ = st.action_tx.send(UiAction::CopyLast);
                                if let Some(first) = st.entries.first() {
                                    st.copied_card = Some(first.orig_index);
                                    SetTimer(hwnd, TIMER_COPY_FLASH, 1200, None);
                                    InvalidateRect(hwnd, null(), 0);
                                }
                            }
                            HitId::ClearBtn => {
                                if !st.entries.is_empty() {
                                    if st.confirm_clear {
                                        st.confirm_clear = false;
                                        KillTimer(hwnd, TIMER_CLEAR_CONFIRM);
                                        let _ = st.action_tx.send(UiAction::ClearHistory);
                                    } else {
                                        st.confirm_clear = true;
                                        SetTimer(hwnd, TIMER_CLEAR_CONFIRM, 2800, None);
                                    }
                                    InvalidateRect(hwnd, null(), 0);
                                }
                            }
                            HitId::CopyUpiBtn => {
                                if let Ok(mut cb) = Clipboard::new() {
                                    let _ = cb.set_text(UPI_ID.to_string());
                                }
                                st.copied_upi = true;
                                SetTimer(hwnd, TIMER_COPY_FLASH, 1600, None);
                                InvalidateRect(hwnd, null(), 0);
                            }
                            HitId::CardSpeak(orig_idx) => {
                                let _ = st.action_tx.send(UiAction::SpeakEntry(orig_idx));
                            }
                            HitId::StopReadBtn => {
                                let _ = st.action_tx.send(UiAction::StopSpeech);
                            }
                            HitId::CardCopy(orig_idx) => {
                                let _ = st.action_tx.send(UiAction::CopyEntry(orig_idx));
                                st.copied_card = Some(orig_idx);
                                SetTimer(hwnd, TIMER_COPY_FLASH, 1200, None);
                                InvalidateRect(hwnd, null(), 0);
                            }
                            HitId::CardDelete(orig_idx) => {
                                let _ = st.action_tx.send(UiAction::DeleteEntry(orig_idx));
                            }
                            HitId::ScrollThumb => {
                                st.dragging_scroll = true;
                                st.drag_start_y = my;
                                st.drag_start_scroll = st.scroll_y;
                                SetCapture(hwnd);
                            }
                            HitId::ScrollTrack => {
                                let page = ((st.viewport_bottom - st.viewport_top) * 3 / 4).max(80);
                                if let Some(thumb) = st.hits.iter().find(|h| h.id == HitId::ScrollThumb) {
                                    if my < thumb.rect.top {
                                        st.scroll_y = (st.scroll_y - page).clamp(0, st.max_scroll);
                                    } else {
                                        st.scroll_y = (st.scroll_y + page).clamp(0, st.max_scroll);
                                    }
                                    InvalidateRect(hwnd, null(), 0);
                                }
                            }
                        }
                    }
                }
                0
            }
            WM_LBUTTONUP => {
                if !state_ptr.is_null() {
                    let st = &mut *state_ptr;
                    if st.dragging_scroll {
                        st.dragging_scroll = false;
                        ReleaseCapture();
                    }
                }
                0
            }
            WM_CHAR => {
                if !state_ptr.is_null() {
                    let st = &mut *state_ptr;
                    if st.page == UiPage::Support && st.ref_focused && !st.supporter.active {
                        if let Some(ch) = char::from_u32(wparam as u32) {
                            match ch {
                                '\x08' => {
                                    st.ref_input.pop();
                                    InvalidateRect(hwnd, null(), 0);
                                }
                                '\x16' => {
                                    if let Ok(mut cb) = Clipboard::new() {
                                        if let Ok(txt) = cb.get_text() {
                                            st.ref_input = txt.trim().chars().take(40).collect();
                                            InvalidateRect(hwnd, null(), 0);
                                        }
                                    }
                                }
                                '\r' => {
                                    let val = st.ref_input.trim().to_string();
                                    let _ = st.action_tx.send(UiAction::VerifySupporter(val));
                                }
                                '\x1b' => {
                                    st.ref_focused = false;
                                    InvalidateRect(hwnd, null(), 0);
                                }
                                c if c.is_ascii() && !c.is_ascii_control() => {
                                    if st.ref_input.len() < 40 {
                                        st.ref_input.push(c);
                                        InvalidateRect(hwnd, null(), 0);
                                    }
                                }
                                _ => {}
                            }
                        }
                        return 0;
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_KEYDOWN => {
                if !state_ptr.is_null() {
                    let st = &mut *state_ptr;
                    if st.page == UiPage::Support && st.ref_focused && !st.supporter.active && wparam == 0x2E {
                        st.ref_input.clear();
                        InvalidateRect(hwnd, null(), 0);
                        return 0;
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_MOUSEWHEEL => {
                if !state_ptr.is_null() {
                    let st = &mut *state_ptr;
                    if st.page == UiPage::Home && st.max_scroll > 0 {
                        let delta = ((wparam >> 16) & 0xFFFF) as i16 as i32;
                        let s = dpi_scale(hwnd);
                        let step = sc(54, s);
                        st.scroll_y = (st.scroll_y - delta * step / 120).clamp(0, st.max_scroll);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                0
            }
            WM_TIMER => {
                if !state_ptr.is_null() {
                    let st = &mut *state_ptr;
                    match wparam {
                        TIMER_COPY_FLASH => {
                            KillTimer(hwnd, TIMER_COPY_FLASH);
                            st.copied_upi = false;
                            st.copied_card = None;
                            InvalidateRect(hwnd, null(), 0);
                        }
                        TIMER_CLEAR_CONFIRM => {
                            KillTimer(hwnd, TIMER_CLEAR_CONFIRM);
                            st.confirm_clear = false;
                            InvalidateRect(hwnd, null(), 0);
                        }
                        TIMER_ACTIVE_ANIM => {
                            advance_wave_animation(st);
                            if st.hud_active && st.hud_enabled {
                                paint_hud_layered(st);
                            }
                            if IsWindowVisible(hwnd) != 0 {
                                let mut cli: RECT = std::mem::zeroed();
                                GetClientRect(hwnd, &mut cli);
                                let s = dpi_scale(hwnd);
                                let dirty = if st.page == UiPage::Home {
                                    RECT { left: 0, top: 0, right: cli.right, bottom: sc(196, s) }
                                } else {
                                    RECT { left: 0, top: 0, right: sc(96, s), bottom: sc(64, s) }
                                };
                                InvalidateRect(hwnd, &dirty, 0);
                            }
                        }
                        TIMER_IDLE_LIFE => {
                            if IsWindowVisible(hwnd) == 0 {
                                KillTimer(hwnd, TIMER_IDLE_LIFE);
                            } else {
                                st.anim_phase = st.anim_phase.wrapping_add(1);
                                let mut cli: RECT = std::mem::zeroed();
                                GetClientRect(hwnd, &mut cli);
                                let s = dpi_scale(hwnd);
                                if st.page == UiPage::Home && st.entries.is_empty() {
                                    InvalidateRect(hwnd, null(), 0);
                                } else {
                                    let dirty = RECT { left: 0, top: 0, right: sc(96, s), bottom: sc(64, s) };
                                    InvalidateRect(hwnd, &dirty, 0);
                                }
                            }
                        }
                        TIMER_HUD_AUTOHIDE => {
                            KillTimer(hwnd, TIMER_HUD_AUTOHIDE);
                            KillTimer(hwnd, TIMER_ACTIVE_ANIM);
                            st.hud_active = false;
                            if !st.hud_hwnd.is_null() {
                                ShowWindow(st.hud_hwnd, SW_HIDE);
                            }
                            if IsWindowVisible(hwnd) != 0 && !st.visual_state.is_active_motion() {
                                SetTimer(hwnd, TIMER_IDLE_LIFE, 33, None);
                            }
                        }
                        _ => {}
                    }
                }
                0
            }
            WM_PAINT => {
                let mut ps: windows_sys::Win32::Graphics::Gdi::PAINTSTRUCT = std::mem::zeroed();
                let hdc = windows_sys::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut ps);
                if !state_ptr.is_null() {
                    let st = &mut *state_ptr;
                    paint_window_clip(hwnd, hdc, st, ps.rcPaint.bottom);
                }
                windows_sys::Win32::Graphics::Gdi::EndPaint(hwnd, &ps);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe fn paint_window_clip(hwnd: HWND, hdc: HDC, st: &mut WindowState, paint_bottom: i32) {
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        let w = (rc.right - rc.left).max(1);
        let h = (rc.bottom - rc.top).max(1);
        let s = dpi_scale(hwnd);
        let top_only = st.page == UiPage::Home
            && !st.cached_bg.is_null()
            && st.cached_bg_w == w
            && st.cached_bg_h == h
            && st.cached_bg_dark == st.dark_mode
            && !st.hits.is_empty()
            && paint_bottom > 0
            && paint_bottom <= sc(196, s);
        paint_window_dims(w, h, s, hdc, st, top_only);
    }


    const fn c_argb(c: (u8, u8, u8), alpha: u8) -> u32 {
        ((alpha as u32) << 24) | ((c.0 as u32) << 16) | ((c.1 as u32) << 8) | (c.2 as u32)
    }

    struct UiFonts {
        typo: AppleTypo,
        title: *mut GpFont,
        sub: *mut GpFont,
        meta: *mut GpFont,
        stat_num: *mut GpFont,
        stat_lbl: *mut GpFont,
        body: *mut GpFont,
        btn: *mut GpFont,
    }

    impl UiFonts {
        unsafe fn new(s: f32) -> Self {
            let typo = AppleTypo::new();
            Self {
                title: typo.font(21.0 * s, true),
                sub: typo.font(12.5 * s, false),
                meta: typo.font(11.5 * s, false),
                stat_num: typo.font(26.0 * s, true),
                stat_lbl: typo.font(10.5 * s, true),
                body: typo.font(14.0 * s, false),
                btn: typo.font(12.0 * s, true),
                typo,
            }
        }
    }

    impl Drop for UiFonts {
        fn drop(&mut self) {
            unsafe {
                for f in [self.title, self.sub, self.meta, self.stat_num, self.stat_lbl, self.body, self.btn] {
                    if !f.is_null() {
                        GdipDeleteFont(f);
                    }
                }
            }
        }
    }

    unsafe fn paint_window_dims(
        w: i32,
        h: i32,
        s: f32,
        hdc: HDC,
        st: &mut WindowState,
        top_only: bool,
    ) {
        let top_h = sc(190, s).min(h);
        let mem_h = if top_only { top_h } else { h };
        let mem_dc = CreateCompatibleDC(hdc);
        let mem_bmp = CreateCompatibleBitmap(hdc, w, mem_h);
        let old_bmp = SelectObject(mem_dc, mem_bmp as _);

        let pal = palette(st.dark_mode);
        if !top_only {
            st.hits.clear();
            st.card_rects.clear();
        }

        let f = UiFonts::new(s);
        let pad = sc(22, s);
        let cw = (w - pad * 2).max(sc(220, s));
        let header_y = sc(16, s);

        let hide_w = sc(42, s);
        let theme_w = sc(28, s);
        let tabs_w = sc(208, s);
        let btn_h = sc(28, s);
        let hide_rc = rect(pad + cw - hide_w, header_y + sc(6, s), hide_w, btn_h);
        let theme_rc = rect(hide_rc.left - sc(6, s) - theme_w, header_y + sc(6, s), theme_w, btn_h);
        let tabs_rc = rect(theme_rc.left - sc(8, s) - tabs_w, header_y + sc(5, s), tabs_w, sc(30, s));
        let tp = sc(3, s);
        let tw = (tabs_w - tp * 2) / 3;
        let tab_h = sc(30, s) - tp * 2;
        let t_home_rc = rect(tabs_rc.left + tp, tabs_rc.top + tp, tw, tab_h);
        let t_set_rc = rect(t_home_rc.right, tabs_rc.top + tp, tw, tab_h);
        let t_sup_rc = rect(t_set_rc.right, tabs_rc.top + tp, tabs_rc.right - tp - t_set_rc.right, tab_h);
        let site_rc = rect(pad + sc(44, s), header_y + sc(23, s), sc(170, s), sc(17, s));

        if !top_only {
            st.hits.push(HitRegion { rect: site_rc, id: HitId::SiteLinkBtn });
            st.hits.push(HitRegion { rect: t_home_rc, id: HitId::TabHome });
            st.hits.push(HitRegion { rect: t_set_rc, id: HitId::TabSettings });
            st.hits.push(HitRegion { rect: t_sup_rc, id: HitId::TabSupport });
            st.hits.push(HitRegion { rect: theme_rc, id: HitId::ThemeBtn });
            st.hits.push(HitRegion { rect: hide_rc, id: HitId::HideBtn });
        }

        let mut gp: *mut GpGraphics = null_mut();
        GdipCreateFromHDC(mem_dc, &mut gp);
        if !gp.is_null() {
            GdipSetSmoothingMode(gp, SmoothingModeAntiAlias8x8);
            if st.cached_bg.is_null()
                || st.cached_bg_w != w
                || st.cached_bg_h != h
                || st.cached_bg_dark != st.dark_mode
            {
                if !st.cached_bg.is_null() {
                    DeleteObject(st.cached_bg as _);
                    st.cached_bg = null_mut();
                }
                let bg_dc = CreateCompatibleDC(hdc);
                let bg_bmp = CreateCompatibleBitmap(hdc, w, h);
                if !bg_dc.is_null() && !bg_bmp.is_null() {
                    let old_bg = SelectObject(bg_dc, bg_bmp as _);
                    let mut gp_bg: *mut GpGraphics = null_mut();
                    GdipCreateFromHDC(bg_dc, &mut gp_bg);
                    if !gp_bg.is_null() {
                        GdipSetSmoothingMode(gp_bg, SmoothingModeAntiAlias8x8);
                        gp_draw_aurora_canvas(gp_bg, w as f32, h as f32, st.dark_mode);
                        GdipDeleteGraphics(gp_bg);
                    }
                    SelectObject(bg_dc, old_bg);
                    st.cached_bg = bg_bmp;
                    st.cached_bg_w = w;
                    st.cached_bg_h = h;
                    st.cached_bg_dark = st.dark_mode;
                }
                if !bg_dc.is_null() {
                    DeleteDC(bg_dc);
                }
            }
            if !st.cached_bg.is_null() {
                let bg_dc = CreateCompatibleDC(hdc);
                let old_bg = SelectObject(bg_dc, st.cached_bg as _);
                BitBlt(mem_dc, 0, 0, w, mem_h, bg_dc, 0, 0, SRCCOPY);
                SelectObject(bg_dc, old_bg);
                DeleteDC(bg_dc);
            } else {
                gp_draw_aurora_canvas(gp, w as f32, h as f32, st.dark_mode);
            }

            let hdr_kind = match st.visual_state {
                VisualState::Success | VisualState::Error if st.anim_phase >= 46 || st.anim_phase == 0 => 0,
                other => other.mark_kind(),
            };
            gp_draw_ava_triangles(
                gp,
                (pad + sc(18, s)) as f32,
                (header_y + sc(20, s)) as f32,
                34.0 * s,
                hdr_kind,
                st.smooth_level,
                st.smooth_bands,
                st.anim_phase,
                st.dark_mode,
            );

            rui_tabs_track(gp, tabs_rc, 8.0 * s, &pal);
            rui_tab_trigger(gp, t_home_rc, 6.0 * s, &pal, st.page == UiPage::Home, st.hovered == Some(HitId::TabHome));
            rui_tab_trigger(gp, t_set_rc, 6.0 * s, &pal, st.page == UiPage::Settings, st.hovered == Some(HitId::TabSettings));
            rui_tab_trigger(gp, t_sup_rc, 6.0 * s, &pal, st.page == UiPage::Support, st.hovered == Some(HitId::TabSupport));
            rui_theme_toggle(gp, theme_rc, 8.0 * s, &pal, st.dark_mode, st.hovered == Some(HitId::ThemeBtn));
            rui_button(gp, hide_rc, 8.0 * s, &pal, RuiBtnVariant::Outline, st.hovered == Some(HitId::HideBtn));

            f.typo.draw_single(gp, f.title, "AVA", rect(pad + sc(44, s), header_y, sc(120, s), sc(24, s)), c_argb(pal.ink, 255), 0);
            let site_col = if st.hovered == Some(HitId::SiteLinkBtn) { pal.blue } else { pal.muted };
            f.typo.draw_single(gp, f.meta, "by AGNAA™", site_rc, c_argb(site_col, 255), 0);

            let tab_fg = |active: bool| if active { argb(255, 255, 255, 255) } else { c_argb(pal.muted, 255) };
            f.typo.draw_single(gp, f.btn, "Dictate", t_home_rc, tab_fg(st.page == UiPage::Home), 1);
            f.typo.draw_single(gp, f.btn, "Settings", t_set_rc, tab_fg(st.page == UiPage::Settings), 1);
            f.typo.draw_single(gp, f.btn, "Support", t_sup_rc, tab_fg(st.page == UiPage::Support), 1);
            f.typo.draw_single(gp, f.btn, "Hide", hide_rc, c_argb(pal.ink, 255), 1);

            let state_rgb = state_color(&pal, st.visual_state);
            match st.page {
                UiPage::Home => paint_home_view(w, h, s, gp, mem_dc, hdc, st, &pal, pad, cw, top_only, state_rgb, &f),
                UiPage::Settings => paint_settings_view(h, s, gp, st, &pal, pad, cw, &f),
                UiPage::Support => paint_support_view(h, s, gp, st, &pal, pad, cw, &f),
            }

            GdipDeleteGraphics(gp);
        }

        if !top_only {
            BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
        }

        SelectObject(mem_dc, old_bmp);
        DeleteObject(mem_bmp as _);
        DeleteDC(mem_dc);
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn paint_home_view(
        w: i32,
        h: i32,
        s: f32,
        gp: *mut GpGraphics,
        mem_dc: HDC,
        hdc: HDC,
        st: &mut WindowState,
        pal: &Palette,
        pad: i32,
        cw: i32,
        top_only: bool,
        state_rgb: (u8, u8, u8),
        f: &UiFonts,
    ) {
        let stats_y = sc(64, s);
        let stats_h = sc(66, s);
        let status_y = sc(138, s);
        let status_h = sc(46, s);
        let tags_y = sc(193, s);
        let toolbar_y = sc(225, s);
        let feed_top = sc(251, s);
        let footer_h = sc(28, s);
        let footer_y = (h - sc(12, s) - footer_h).max(feed_top + sc(80, s));
        let feed_bottom = (footer_y - sc(10, s)).max(feed_top + sc(40, s));
        st.viewport_top = feed_top;
        st.viewport_bottom = feed_bottom;

        let gap = sc(10, s);
        let kpi_w = (cw - gap) / 2;

        for i in 0..2 {
            let kx = pad + i * (kpi_w + gap);
            let kw = if i == 1 { cw - (kpi_w + gap) } else { kpi_w };
            rui_card(gp, rect(kx, stats_y, kw, stats_h), 11.0 * s, pal, false, false, i == 1);
        }

        let words_sub = format!(
            "{} saved · {}d streak",
            st.gamify.lifetime_dictations,
            st.gamify.streak_days.max(1)
        );
        let right_badge = format!("LV {} · {}", st.gamify.level, st.gamify.rank.to_ascii_uppercase());
        let saved_sub = if let Some(nxt) = st.gamify.next_rank {
            format!("{} · {} to {}", st.time_compare_sub, history::format_with_commas(st.gamify.words_to_next), nxt)
        } else {
            format!("{} · Max rank", st.time_compare_sub)
        };

        // Card 1: Lifetime Words + Streak
        f.typo.draw_single(gp, f.stat_num, &st.words_formatted, rect(pad + sc(16, s), stats_y + sc(6, s), (kpi_w - sc(98, s)).max(60), sc(30, s)), c_argb(pal.ink, 255), 0);
        let b1_rc = rect(pad + kpi_w - sc(82, s), stats_y + sc(10, s), sc(68, s), sc(18, s));
        let b1_fg = rui_badge_bg(gp, b1_rc, 5.0 * s, pal, RuiBadgeTone::Muted);
        f.typo.draw_single(gp, f.stat_lbl, "WORDS", b1_rc, b1_fg, 1);
        f.typo.draw_single(gp, f.meta, &words_sub, rect(pad + sc(16, s), stats_y + sc(39, s), kpi_w - sc(28, s), sc(16, s)), c_argb(pal.muted, 255), 0);

        // Card 2: Time Saved + Legendary Shield Rank Badge + XP Progress Bar
        let k2x = pad + kpi_w + gap;
        let k2w = cw - (kpi_w + gap);
        let b2_w = sc(126, s);
        let b2_h = sc(20, s);
        let b2_rc = rect(k2x + k2w - b2_w - sc(12, s), stats_y + sc(9, s), b2_w, b2_h);
        let saved_num_w = (k2w - b2_w - sc(32, s)).max(sc(72, s));
        let saved_custom_font = if st.time_saved_short.len() >= 10 {
            f.typo.font(18.5 * s, true)
        } else if st.time_saved_short.len() >= 7 {
            f.typo.font(21.5 * s, true)
        } else {
            null_mut()
        };
        let saved_font = if saved_custom_font.is_null() { f.stat_num } else { saved_custom_font };
        f.typo.draw_single(gp, saved_font, &st.time_saved_short, rect(k2x + sc(16, s), stats_y + sc(6, s), saved_num_w, sc(30, s)), c_argb(pal.blue, 255), 0);
        if !saved_custom_font.is_null() {
            windows_sys::Win32::Graphics::GdiPlus::GdipDeleteFont(saved_custom_font);
        }
        let b2_fg = rui_badge_bg(gp, b2_rc, 5.5 * s, pal, RuiBadgeTone::Violet);
        gp_draw_rank_shield(
            gp,
            (b2_rc.left + sc(11, s)) as f32,
            (b2_rc.top + b2_h / 2) as f32,
            11.5 * s,
            st.gamify.level,
            st.dark_mode,
        );
        f.typo.draw_single(
            gp,
            f.stat_lbl,
            &right_badge,
            rect(b2_rc.left + sc(18, s), b2_rc.top, b2_w - sc(22, s), b2_h),
            b2_fg,
            1,
        );
        f.typo.draw_single(gp, f.meta, &saved_sub, rect(k2x + sc(16, s), stats_y + sc(39, s), k2w - sc(28, s), sc(16, s)), c_argb(pal.muted, 255), 0);
        let xp_w = (k2w - sc(32, s)).max(40);
        let xp_y = (stats_y + stats_h - sc(6, s)) as f32;
        gp_fill_round_rect(gp, (k2x + sc(16, s)) as f32, xp_y, xp_w as f32, 2.5 * s, 1.25 * s, pal.divider, None);
        let fill_w = ((xp_w as f32) * st.gamify.progress_pct.clamp(0.06, 1.0)).max(6.0 * s);
        gp_fill_gradient_round_rect(gp, (k2x + sc(16, s)) as f32, xp_y, fill_w, 2.5 * s, 1.25 * s, argb(255, 34, 100, 229), argb(255, 107, 37, 214), true, None);

        let is_live = st.visual_state.is_active_motion();
        rui_card(gp, rect(pad, status_y, cw, status_h), 11.0 * s, pal, is_live, false, false);

        if is_live {
            gp_draw_ava_triangles(
                gp,
                (pad + sc(38, s)) as f32,
                (status_y + status_h / 2) as f32,
                50.0 * s,
                st.visual_state.mark_kind(),
                st.smooth_level,
                st.smooth_bands,
                st.anim_phase,
                st.dark_mode,
            );
        } else {
            rui_status_dot(gp, (pad + sc(20, s)) as f32, (status_y + status_h / 2) as f32, 4.0 * s, state_rgb, false);
        }

        let cap_w = if st.visual_state == VisualState::Speaking {
            sc(66, s)
        } else if st.visual_state == VisualState::Recording {
            sc(54, s)
        } else {
            sc(88, s)
        };
        let cap_h = sc(24, s);
        let cap_rc = rect(pad + cw - sc(12, s) - cap_w, status_y + (status_h - cap_h) / 2, cap_w, cap_h);
        if st.visual_state == VisualState::Speaking {
            if !top_only {
                st.hits.push(HitRegion { rect: cap_rc, id: HitId::StopReadBtn });
            }
            rui_button(gp, cap_rc, 7.0 * s, pal, RuiBtnVariant::Destructive, st.hovered == Some(HitId::StopReadBtn));
            f.typo.draw_single(gp, f.btn, "Stop", cap_rc, c_argb(pal.violet, 255), 1);
        } else if st.visual_state == VisualState::Recording {
            let fg = rui_badge_bg(gp, cap_rc, 7.0 * s, pal, RuiBadgeTone::Live);
            f.typo.draw_single(gp, f.btn, "LIVE", cap_rc, fg, 1);
        } else {
            let fg = rui_badge_bg(gp, cap_rc, 7.0 * s, pal, RuiBadgeTone::Outline);
            f.typo.draw_single(gp, f.meta, "Ctrl + Win", cap_rc, fg, 1);
        }

        let tx_x = if is_live { pad + sc(74, s) } else { pad + sc(34, s) };
        let tx_w = (cap_rc.left - tx_x - sc(10, s)).max(80);
        let disp_status = if st.visual_state == VisualState::Recording && !st.live_text.trim().is_empty() {
            tail_caption_text(&st.live_text, 48)
        } else {
            st.status.clone()
        };
        f.typo.draw_single(gp, f.sub, &disp_status, rect(tx_x, status_y, tx_w, status_h), c_argb(pal.ink, 255), 0);

        if top_only {
            BitBlt(hdc, 0, 0, w, sc(190, s).min(h), mem_dc, 0, 0, SRCCOPY);
            return;
        }

        // Gamified Earned Tags + Day-1 .md/.txt Journal Link Row
        let log_w = sc(96, s);
        let log_rc = rect(pad + cw - log_w, tags_y, log_w, sc(20, s));
        st.hits.push(HitRegion { rect: log_rc, id: HitId::OpenJournalBtn });
        rui_button(gp, log_rc, 6.0 * s, pal, RuiBtnVariant::Outline, st.hovered == Some(HitId::OpenJournalBtn));
        f.typo.draw_single(gp, f.stat_lbl, "Day-1 .md/.txt", log_rc, c_argb(pal.blue, 255), 1);

        let mut tx = pad;
        let max_tx = log_rc.left - sc(8, s);
        for (idx, tag) in st.gamify.tags.iter().enumerate() {
            let tw = ((tag.chars().count() as i32) * sc(7, s) + sc(18, s)).max(sc(60, s));
            if tx + tw > max_tx {
                break;
            }
            let t_rc = rect(tx, tags_y, tw, sc(20, s));
            let tone = match idx % 3 {
                0 => RuiBadgeTone::Violet,
                1 => RuiBadgeTone::Blue,
                _ => RuiBadgeTone::Outline,
            };
            let t_fg = rui_badge_bg(gp, t_rc, 10.0 * s, pal, tone);
            f.typo.draw_single(gp, f.stat_lbl, tag, t_rc, t_fg, 1);
            tx += tw + sc(6, s);
        }

        let copy_last_w = sc(78, s);
        let copy_last_rc = rect(pad + cw - copy_last_w, toolbar_y - sc(2, s), copy_last_w, sc(22, s));
        if !st.entries.is_empty() {
            st.hits.push(HitRegion { rect: copy_last_rc, id: HitId::CopyLastBtn });
            rui_button(gp, copy_last_rc, 6.0 * s, pal, RuiBtnVariant::Outline, st.hovered == Some(HitId::CopyLastBtn));
            f.typo.draw_single(gp, f.btn, "Copy Last", copy_last_rc, c_argb(pal.blue, 255), 1);
        }
        f.typo.draw_single(gp, f.stat_lbl, "RECENT", rect(pad, toolbar_y + sc(1, s), sc(180, s), sc(16, s)), c_argb(pal.muted, 255), 0);

        let view_h = (feed_bottom - feed_top).max(1);
        let cards_w = cw - sc(12, s);
        let card_pad = sc(15, s);
        let card_gap = sc(9, s);
        let meta_h = sc(20, s);

        let mut layouts: Vec<(usize, i32, i32, i32)> = Vec::with_capacity(st.entries.len());
        let mut total_h = 0;
        for (idx, entry) in st.entries.iter().enumerate() {
            let text_w = (cards_w - card_pad * 2).max(sc(80, s));
            let text_h = f.typo.measure_wrapped_h(gp, f.body, &entry.text, text_w).max(sc(18, s));
            let card_h = card_pad + meta_h + sc(6, s) + text_h + card_pad;
            layouts.push((idx, total_h, card_h, text_h));
            total_h += card_h + card_gap;
        }
        if total_h > card_gap {
            total_h -= card_gap;
        }
        st.max_scroll = (total_h - view_h).max(0);
        st.scroll_y = st.scroll_y.clamp(0, st.max_scroll);

        GdipSetClipRectI(gp, pad, feed_top, cw, view_h, CombineModeReplace);
        if st.entries.is_empty() {
            let empty_h = sc(168, s).min(view_h);
            let empty_y = feed_top + sc(10, s);
            rui_card(gp, rect(pad, empty_y, cw, empty_h), 12.0 * s, pal, false, false, false);
            gp_draw_ava_triangles(gp, (pad + cw / 2) as f32, (empty_y + sc(42, s)) as f32, 42.0 * s, 0, 0.0, [0.5; 3], st.anim_phase, st.dark_mode);
            f.typo.draw_single(gp, f.btn, "Ready when you speak", rect(pad + sc(16, s), empty_y + sc(72, s), cw - sc(32, s), sc(22, s)), c_argb(pal.ink, 255), 1);
            f.typo.draw_wrapped(
                gp,
                f.sub,
                "Hold [Ctrl + Win] for live preview  ·  [Ctrl + Shift + Space] hands-free typing",
                rect(pad + sc(24, s), empty_y + sc(100, s), cw - sc(48, s), sc(48, s)),
                c_argb(pal.muted, 255),
            );
        } else {
            let eff_w = if st.max_scroll > 0 { cards_w } else { cw };
            for &(idx, rel_y, card_h, text_h) in &layouts {
                let cy = feed_top + rel_y - st.scroll_y;
                if cy + card_h < feed_top || cy > feed_bottom {
                    continue;
                }
                let entry = &st.entries[idx];
                let card_rc = rect(pad, cy, eff_w, card_h);
                st.card_rects.push((card_rc, entry.orig_index));

                let is_hover = st.hovered_card == Some(entry.orig_index);
                let is_copied = st.copied_card == Some(entry.orig_index);
                let show_actions = is_hover || is_copied;

                let del_w = sc(22, s);
                let copy_w = if is_copied { sc(58, s) } else { sc(48, s) };
                let read_w = sc(44, s);
                let btn_y = cy + sc(11, s);
                let btn_h_card = sc(20, s);
                let del_rc = rect(pad + eff_w - card_pad - del_w, btn_y, del_w, btn_h_card);
                let copy_rc = rect(del_rc.left - sc(5, s) - copy_w, btn_y, copy_w, btn_h_card);
                let read_rc = rect(copy_rc.left - sc(5, s) - read_w, btn_y, read_w, btn_h_card);

                if show_actions {
                    st.hits.push(HitRegion { rect: read_rc, id: HitId::CardSpeak(entry.orig_index) });
                    st.hits.push(HitRegion { rect: copy_rc, id: HitId::CardCopy(entry.orig_index) });
                    st.hits.push(HitRegion { rect: del_rc, id: HitId::CardDelete(entry.orig_index) });
                }

                rui_card(gp, card_rc, 11.0 * s, pal, false, is_hover, false);
                if show_actions {
                    rui_button(gp, read_rc, 6.0 * s, pal, RuiBtnVariant::Outline, st.hovered == Some(HitId::CardSpeak(entry.orig_index)));
                    if is_copied {
                        rui_button(gp, copy_rc, 6.0 * s, pal, RuiBtnVariant::Primary, false);
                    } else {
                        rui_button(gp, copy_rc, 6.0 * s, pal, RuiBtnVariant::Secondary, st.hovered == Some(HitId::CardCopy(entry.orig_index)));
                    }
                    let del_hover = st.hovered == Some(HitId::CardDelete(entry.orig_index));
                    rui_button(gp, del_rc, 6.0 * s, pal, if del_hover { RuiBtnVariant::Destructive } else { RuiBtnVariant::Ghost }, del_hover);

                    f.typo.draw_single(gp, f.meta, "Read", read_rc, c_argb(pal.blue, 255), 1);
                    f.typo.draw_single(gp, f.meta, if is_copied { "Copied" } else { "Copy" }, copy_rc, if is_copied { argb(255, 255, 255, 255) } else { c_argb(pal.ink, 255) }, 1);
                    f.typo.draw_single(gp, f.meta, "×", del_rc, if del_hover { c_argb(pal.violet, 255) } else { c_argb(pal.muted, 255) }, 1);
                }

                let meta_lbl = format!(
                    "{}  ·  {} {}",
                    entry.timestamp,
                    entry.words,
                    if entry.words == 1 { "word" } else { "words" }
                );
                f.typo.draw_single(gp, f.meta, &meta_lbl, rect(pad + card_pad, btn_y, read_rc.left - (pad + card_pad + sc(8, s)), btn_h_card), c_argb(pal.muted, 255), 0);
                f.typo.draw_wrapped(gp, f.body, &entry.text, rect(pad + card_pad, cy + card_pad + meta_h + sc(6, s), eff_w - card_pad * 2, text_h + sc(4, s)), c_argb(pal.ink, 255));
            }

            if st.max_scroll > 0 {
                let sb_w = sc(5, s);
                let sb_x = pad + cw - sb_w;
                let track_rc = rect(sb_x, feed_top, sb_w, view_h);
                let thumb_h = ((view_h as f64) * (view_h as f64) / (total_h as f64)).round().max(sc(28, s) as f64) as i32;
                let travel = (view_h - thumb_h).max(1);
                st.thumb_travel = travel;
                let thumb_y = feed_top + ((st.scroll_y as f64) * (travel as f64) / (st.max_scroll as f64)).round() as i32;
                let thumb_rc = rect(sb_x, thumb_y, sb_w, thumb_h);
                st.hits.push(HitRegion { rect: thumb_rc, id: HitId::ScrollThumb });
                st.hits.push(HitRegion { rect: track_rc, id: HitId::ScrollTrack });
                gp_fill_round_rect(gp, sb_x as f32, feed_top as f32, sb_w as f32, view_h as f32, 2.5 * s, pal.scroll_track, None);
                let th_col = if st.dragging_scroll || st.hovered == Some(HitId::ScrollThumb) { c_argb(pal.violet, 255) } else { pal.scroll_thumb };
                gp_fill_round_rect(gp, thumb_rc.left as f32, thumb_rc.top as f32, sb_w as f32, thumb_h as f32, 2.5 * s, th_col, None);
            }
        }
        GdipResetClip(gp);

        crate::win_gfx::gp_fill_rect(gp, pad as f32, (footer_y - sc(3, s)) as f32, cw as f32, 1.0, pal.divider);
        let upi_w = sc(152, s);
        let upi_rc = rect(pad + cw - upi_w, footer_y + sc(3, s), upi_w, sc(22, s));
        st.hits.push(HitRegion { rect: upi_rc, id: HitId::CopyUpiBtn });
        if st.copied_upi || st.hovered == Some(HitId::CopyUpiBtn) {
            rui_button(gp, upi_rc, 6.0 * s, pal, if st.copied_upi { RuiBtnVariant::Primary } else { RuiBtnVariant::Ghost }, st.hovered == Some(HitId::CopyUpiBtn));
        }
        let engine_foot = format!("{} · {} · © 2026 AGNAA™", st.model_label, st.lang_label);
        f.typo.draw_single(gp, f.meta, &engine_foot, rect(pad, footer_y + sc(1, s), upi_rc.left - pad - sc(8, s), footer_h), c_argb(pal.muted, 255), 0);
        let sup_col = if st.copied_upi { argb(255, 255, 255, 255) } else if st.hovered == Some(HitId::CopyUpiBtn) { c_argb(pal.violet, 255) } else { c_argb(pal.blue, 255) };
        let sup_lbl = if st.copied_upi { "Copied!" } else { "Support · Copy UPI" };
        f.typo.draw_single(gp, f.meta, sup_lbl, upi_rc, sup_col, 2);
    }

    unsafe fn paint_settings_view(
        h: i32,
        s: f32,
        gp: *mut GpGraphics,
        st: &mut WindowState,
        pal: &Palette,
        pad: i32,
        cw: i32,
        f: &UiFonts,
    ) {
        let panel_y = sc(68, s);
        let panel_h = (h - panel_y - sc(18, s)).max(sc(400, s));
        let inner_x = pad + sc(18, s);
        let inner_w = cw - sc(36, s);

        let y_sec1 = panel_y + sc(16, s);
        let model_track_y = y_sec1 + sc(22, s);
        let track_h = sc(34, s);
        let tp = sc(3, s);
        let seg_h = track_h - tp * 2;
        let model_track_rc = rect(inner_x, model_track_y, inner_w, track_h);
        let m_w = (inner_w - tp * 2) / 4;
        let model_rects: [RECT; 4] = [
            rect(inner_x + tp, model_track_y + tp, m_w, seg_h),
            rect(inner_x + tp + m_w, model_track_y + tp, m_w, seg_h),
            rect(inner_x + tp + 2 * m_w, model_track_y + tp, m_w, seg_h),
            rect(inner_x + tp + 3 * m_w, model_track_y + tp, inner_w - tp * 2 - 3 * m_w, seg_h),
        ];
        for (i, rc) in model_rects.iter().enumerate() {
            st.hits.push(HitRegion { rect: *rc, id: HitId::ModelChoice(i as u8) });
        }

        let lang_row_y = model_track_y + sc(44, s);
        let lang_rc = rect(inner_x + inner_w - sc(110, s), lang_row_y, sc(110, s), sc(26, s));
        st.hits.push(HitRegion { rect: lang_rc, id: HitId::LangBtn });

        let y_sec2 = lang_row_y + sc(42, s);
        let mic_row_y = y_sec2 + sc(22, s);
        let test_w = sc(96, s);
        let mic_w = (inner_w - test_w - sc(8, s)).max(sc(140, s));
        let mic_rc = rect(inner_x, mic_row_y, mic_w, sc(30, s));
        let test_rc = rect(mic_rc.right + sc(8, s), mic_row_y, test_w, sc(30, s));
        st.hits.push(HitRegion { rect: mic_rc, id: HitId::MicBtn });
        st.hits.push(HitRegion { rect: test_rc, id: HitId::TestMicBtn });

        let sens_row_y = mic_row_y + sc(38, s);
        let sens_track_h = sc(30, s);
        let sens_track_rc = rect(inner_x, sens_row_y, inner_w, sens_track_h);
        let s_w = (inner_w - tp * 2) / 4;
        let sens_h = sens_track_h - tp * 2;
        let sens_rects: [RECT; 4] = [
            rect(inner_x + tp, sens_row_y + tp, s_w, sens_h),
            rect(inner_x + tp + s_w, sens_row_y + tp, s_w, sens_h),
            rect(inner_x + tp + 2 * s_w, sens_row_y + tp, s_w, sens_h),
            rect(inner_x + tp + 3 * s_w, sens_row_y + tp, inner_w - tp * 2 - 3 * s_w, sens_h),
        ];
        for (i, rc) in sens_rects.iter().enumerate() {
            st.hits.push(HitRegion { rect: *rc, id: HitId::SensChoice(i as u8) });
        }

        let y_sec3 = sens_row_y + sc(44, s);
        let tog_w = sc(40, s);
        let tog_h = sc(22, s);
        let r1_y = y_sec3 + sc(20, s);
        let r2_y = r1_y + sc(30, s);
        let r3_y = r2_y + sc(30, s);
        let tog1_rc = rect(inner_x + inner_w - tog_w, r1_y, tog_w, tog_h);
        let tog2_rc = rect(inner_x + inner_w - tog_w, r2_y, tog_w, tog_h);
        let tog3_rc = rect(inner_x + inner_w - tog_w, r3_y, tog_w, tog_h);
        st.hits.push(HitRegion { rect: tog1_rc, id: HitId::LivePreviewToggle });
        st.hits.push(HitRegion { rect: tog2_rc, id: HitId::HudToggle });
        st.hits.push(HitRegion { rect: tog3_rc, id: HitId::AutostartToggle });

        let y_sec4 = r3_y + sc(37, s);
        let data_y = y_sec4 + sc(21, s);
        let seg_gap = sc(8, s);
        let d_w = (inner_w - seg_gap * 2) / 3;
        let export_rc = rect(inner_x, data_y, d_w, sc(32, s));
        let copylast_rc = rect(inner_x + d_w + seg_gap, data_y, d_w, sc(32, s));
        let clear_rc = rect(inner_x + 2 * (d_w + seg_gap), data_y, inner_w - 2 * (d_w + seg_gap), sc(32, s));
        st.hits.push(HitRegion { rect: export_rc, id: HitId::ExportMdBtn });
        st.hits.push(HitRegion { rect: copylast_rc, id: HitId::OpenJournalBtn });
        st.hits.push(HitRegion { rect: clear_rc, id: HitId::ClearBtn });

        let sup_y = data_y + sc(44, s);
        let upi_w = sc(82, s);
        let scan_w = sc(54, s);
        let upi_rc = rect(inner_x + inner_w - upi_w, sup_y, upi_w, sc(26, s));
        let scan_rc = rect(upi_rc.left - sc(6, s) - scan_w, sup_y, scan_w, sc(26, s));
        st.hits.push(HitRegion { rect: scan_rc, id: HitId::TabSupport });
        st.hits.push(HitRegion { rect: upi_rc, id: HitId::CopyUpiBtn });

        let active_model_idx = if st.model_label.contains("Swift") || st.model_label.contains("Parakeet") {
            0
        } else if st.model_label.contains("Core") || st.model_label.contains("Base") {
            1
        } else if st.model_label.contains("Pro") || st.model_label.contains("Small") {
            2
        } else {
            3
        };
        let active_sens_idx = if st.sens_label.contains("+6") {
            1
        } else if st.sens_label.contains("+12") {
            2
        } else if st.sens_label.contains("Soft") {
            3
        } else {
            0
        };

        rui_card(gp, rect(pad, panel_y, cw, panel_h), 12.0 * s, pal, false, false, false);

        rui_tabs_track(gp, model_track_rc, 8.0 * s, pal);
        for (i, rc) in model_rects.iter().enumerate() {
            rui_tab_trigger(gp, *rc, 6.0 * s, pal, i == active_model_idx, st.hovered == Some(HitId::ModelChoice(i as u8)));
        }
        rui_button(gp, lang_rc, 7.0 * s, pal, RuiBtnVariant::Outline, st.hovered == Some(HitId::LangBtn));
        rui_button(gp, mic_rc, 8.0 * s, pal, RuiBtnVariant::Secondary, st.hovered == Some(HitId::MicBtn));
        rui_button(gp, test_rc, 8.0 * s, pal, RuiBtnVariant::Outline, st.hovered == Some(HitId::TestMicBtn));

        rui_tabs_track(gp, sens_track_rc, 8.0 * s, pal);
        for (i, rc) in sens_rects.iter().enumerate() {
            rui_tab_trigger(gp, *rc, 6.0 * s, pal, i == active_sens_idx, st.hovered == Some(HitId::SensChoice(i as u8)));
        }

        gp_draw_toggle_pill(gp, tog1_rc, st.live_preview_enabled, pal);
        gp_draw_toggle_pill(gp, tog2_rc, st.hud_enabled, pal);
        gp_draw_toggle_pill(gp, tog3_rc, st.autostart_enabled, pal);

        rui_button(gp, export_rc, 8.0 * s, pal, RuiBtnVariant::Primary, st.hovered == Some(HitId::ExportMdBtn));
        rui_button(gp, copylast_rc, 8.0 * s, pal, RuiBtnVariant::Secondary, st.hovered == Some(HitId::OpenJournalBtn));
        rui_button(gp, clear_rc, 8.0 * s, pal, if st.confirm_clear { RuiBtnVariant::Destructive } else { RuiBtnVariant::Outline }, st.hovered == Some(HitId::ClearBtn));

        rui_button(gp, scan_rc, 7.0 * s, pal, RuiBtnVariant::Outline, st.hovered == Some(HitId::TabSupport));
        rui_button(gp, upi_rc, 7.0 * s, pal, RuiBtnVariant::Primary, st.hovered == Some(HitId::CopyUpiBtn));

        for div_y in [y_sec2 - sc(10, s), y_sec3 - sc(10, s), y_sec4 - sc(10, s), sup_y - sc(10, s)] {
            crate::win_gfx::gp_fill_rect(gp, inner_x as f32, div_y as f32, inner_w as f32, 1.0, pal.divider);
        }

        f.typo.draw_single(gp, f.stat_lbl, "VOICE", rect(inner_x, y_sec1, inner_w, sc(16, s)), c_argb(pal.violet, 255), 0);
        f.typo.draw_single(gp, f.stat_lbl, "MICROPHONE", rect(inner_x, y_sec2, inner_w, sc(16, s)), c_argb(pal.violet, 255), 0);
        f.typo.draw_single(gp, f.stat_lbl, "GENERAL", rect(inner_x, y_sec3, inner_w, sc(16, s)), c_argb(pal.violet, 255), 0);
        f.typo.draw_single(gp, f.stat_lbl, "DATA", rect(inner_x, y_sec4, inner_w, sc(16, s)), c_argb(pal.violet, 255), 0);

        let model_names = ["Swift", "Core", "Pro", "Ultra"];
        for (i, rc) in model_rects.iter().enumerate() {
            let col = if i == active_model_idx { argb(255, 255, 255, 255) } else { c_argb(pal.ink, 255) };
            f.typo.draw_single(gp, f.btn, model_names[i], *rc, col, 1);
        }

        f.typo.draw_single(gp, f.sub, "Language", rect(inner_x, lang_row_y, inner_w - sc(120, s), sc(26, s)), c_argb(pal.ink, 255), 0);
        f.typo.draw_single(gp, f.btn, &st.lang_label, lang_rc, c_argb(pal.violet, 255), 1);

        f.typo.draw_single(gp, f.sub, &st.mic_label, rect(mic_rc.left + sc(10, s), mic_rc.top, (mic_w - sc(20, s)).max(40), sc(30, s)), c_argb(pal.ink, 255), 0);
        f.typo.draw_single(gp, f.btn, "Test Mic", test_rc, c_argb(pal.blue, 255), 1);

        let sens_names = ["Auto", "+6 dB", "+12 dB", "Soft"];
        for (i, rc) in sens_rects.iter().enumerate() {
            let col = if i == active_sens_idx { argb(255, 255, 255, 255) } else { c_argb(pal.muted, 255) };
            f.typo.draw_single(gp, f.btn, sens_names[i], *rc, col, 1);
        }

        f.typo.draw_single(gp, f.sub, "Live captions", rect(inner_x, r1_y, inner_w - tog_w - sc(12, s), tog_h), c_argb(pal.ink, 255), 0);
        f.typo.draw_single(gp, f.sub, "Floating HUD", rect(inner_x, r2_y, inner_w - tog_w - sc(12, s), tog_h), c_argb(pal.ink, 255), 0);
        f.typo.draw_single(gp, f.sub, "Launch at login", rect(inner_x, r3_y, inner_w - tog_w - sc(12, s), tog_h), c_argb(pal.ink, 255), 0);

        f.typo.draw_single(gp, f.btn, "Export .md", export_rc, argb(255, 255, 255, 255), 1);
        f.typo.draw_single(gp, f.btn, "Day-1 .md/.txt", copylast_rc, c_argb(pal.ink, 255), 1);
        if st.confirm_clear {
            f.typo.draw_single(gp, f.btn, "Confirm Clear?", clear_rc, c_argb(pal.violet, 255), 1);
        } else {
            f.typo.draw_single(gp, f.btn, "Clear", clear_rc, c_argb(pal.muted, 255), 1);
        }

        f.typo.draw_single(gp, f.sub, "AGNAA FOUNDATION · 8826214348@ybl", rect(inner_x, sup_y, scan_rc.left - inner_x - sc(8, s), sc(26, s)), c_argb(pal.muted, 255), 0);
        f.typo.draw_single(gp, f.btn, "QR", scan_rc, c_argb(pal.violet, 255), 1);
        f.typo.draw_single(gp, f.btn, if st.copied_upi { "Copied!" } else { "Copy UPI" }, upi_rc, argb(255, 255, 255, 255), 1);

        let fb_y = sup_y + sc(33, s);
        if fb_y + sc(18, s) < panel_y + panel_h {
            let fb_col = state_color(pal, st.visual_state);
            f.typo.draw_single(gp, f.meta, &st.status, rect(inner_x, fb_y, inner_w, sc(18, s)), c_argb(fb_col, 255), 0);
        }

        let about_div_y = fb_y + sc(24, s);
        if about_div_y + sc(70, s) < panel_y + panel_h {
            crate::win_gfx::gp_fill_rect(gp, inner_x as f32, about_div_y as f32, inner_w as f32, 1.0, pal.divider);
            let det_y = about_div_y + sc(10, s);
            f.typo.draw_single(gp, f.stat_lbl, "DETAILS", rect(inner_x, det_y, inner_w, sc(16, s)), c_argb(pal.violet, 255), 0);
            let row_y = det_y + sc(22, s);
            let upd_w = sc(126, s);
            let upd_rc = rect(inner_x + inner_w - upd_w, row_y + sc(2, s), upd_w, sc(28, s));
            st.hits.push(HitRegion { rect: upd_rc, id: HitId::UpdateBtn });
            let u_var = if st.update_ready { RuiBtnVariant::Primary } else { RuiBtnVariant::Outline };
            rui_button(gp, upd_rc, 7.0 * s, pal, u_var, st.hovered == Some(HitId::UpdateBtn));
            let u_fg = if st.update_ready { argb(255, 255, 255, 255) } else { c_argb(pal.ink, 255) };
            f.typo.draw_single(gp, f.btn, &st.update_label, upd_rc, u_fg, 1);
            let brand_col = c_argb(pal.ink, 255);
            let mw = gp_draw_agnaa_brand_mark(gp, &f.typo, inner_x as f32, row_y as f32, 30.0 * s, brand_col);
            let tx_x = inner_x + mw.round() as i32 + sc(14, s);
            let tx_w = (upd_rc.left - sc(10, s) - tx_x).max(80);
            f.typo.draw_single(gp, f.btn, "Designed by AGNAA FOUNDATION", rect(tx_x, row_y - sc(1, s), tx_w, sc(18, s)), brand_col, 0);
            f.typo.draw_single(gp, f.meta, concat!("AVA v", env!("CARGO_PKG_VERSION"), "  ·  Copyright © 2026 AGNAA™  ·  agnaa.in"), rect(tx_x, row_y + sc(17, s), tx_w, sc(16, s)), c_argb(pal.muted, 255), 0);
        }
    }

    unsafe fn paint_support_view(
        h: i32,
        s: f32,
        gp: *mut GpGraphics,
        st: &mut WindowState,
        pal: &Palette,
        pad: i32,
        cw: i32,
        f: &UiFonts,
    ) {
        let panel_y = sc(66, s);
        let panel_h = (h - panel_y - sc(16, s)).max(sc(420, s));
        let inner_x = pad + sc(18, s);
        let inner_w = cw - sc(36, s);
        let mid_x = pad + cw / 2;

        let badge_w = sc(248, s);
        let badge_rc = rect(mid_x - badge_w / 2, panel_y + sc(14, s), badge_w, sc(22, s));

        let qr_sz = sc(236, s);
        let qr_x = mid_x - qr_sz / 2;
        let qr_y = panel_y + sc(66, s);

        let name_y = qr_y + qr_sz + sc(10, s);
        let upi_pill_w = sc(244, s);
        let upi_pill_h = sc(26, s);
        let upi_pill_y = name_y + sc(26, s);
        let upi_pill_rc = rect(mid_x - upi_pill_w / 2, upi_pill_y, upi_pill_w, upi_pill_h);

        let cta_y = upi_pill_y + upi_pill_h + sc(10, s);
        let cta_gap = sc(10, s);
        let copy_w = sc(186, s);
        let rzp_w = sc(168, s);
        let row_x = mid_x - (copy_w + cta_gap + rzp_w) / 2;
        let copy_rc = rect(row_x, cta_y, copy_w, sc(32, s));
        let rzp_rc = rect(copy_rc.right + cta_gap, cta_y, rzp_w, sc(32, s));
        st.hits.push(HitRegion { rect: copy_rc, id: HitId::CopyUpiBtn });
        st.hits.push(HitRegion { rect: rzp_rc, id: HitId::RazorpayBtn });

        let div1_y = cta_y + sc(42, s);
        let sup_top = div1_y + sc(10, s);
        let foot_div_y = panel_y + panel_h - sc(40, s);

        rui_card(gp, rect(pad, panel_y, cw, panel_h), 12.0 * s, pal, false, false, false);
        let b_fg = rui_badge_bg(gp, badge_rc, 11.0 * s, pal, RuiBadgeTone::Violet);
        gp_draw_agnaa_delta_logo(gp, (badge_rc.left + sc(15, s)) as f32, (badge_rc.top + sc(11, s)) as f32, 15.0 * s);
        gp_draw_agnaa_upi_qr(gp, qr_x as f32, qr_y as f32, qr_sz as f32, st.dark_mode);

        let upi_fg = rui_badge_bg(gp, upi_pill_rc, 13.0 * s, pal, RuiBadgeTone::Blue);
        rui_button(gp, copy_rc, 8.0 * s, pal, RuiBtnVariant::Primary, st.hovered == Some(HitId::CopyUpiBtn));
        rui_button(gp, rzp_rc, 8.0 * s, pal, RuiBtnVariant::Outline, st.hovered == Some(HitId::RazorpayBtn));
        crate::win_gfx::gp_fill_rect(gp, inner_x as f32, div1_y as f32, inner_w as f32, 1.0, pal.divider);
        crate::win_gfx::gp_fill_rect(gp, inner_x as f32, foot_div_y as f32, inner_w as f32, 1.0, pal.divider);

        let f_org = f.typo.font(17.5 * s, true);
        f.typo.draw_single(gp, f.stat_lbl, "   AVA - AGNAA™ VOICE AGENT", badge_rc, b_fg, 1);
        f.typo.draw_single(gp, f.meta, "PhonePe · GPay · Paytm", rect(inner_x, panel_y + sc(41, s), inner_w, sc(18, s)), c_argb(pal.muted, 255), 1);
        f.typo.draw_single(gp, f_org, "AGNAA FOUNDATION", rect(inner_x, name_y, inner_w, sc(22, s)), c_argb(pal.ink, 255), 1);
        if !f_org.is_null() {
            GdipDeleteFont(f_org);
        }
        f.typo.draw_single(gp, f.btn, "UPI ID:  8826214348@ybl", upi_pill_rc, upi_fg, 1);
        f.typo.draw_single(gp, f.btn, if st.copied_upi { "Copied!" } else { "Copy UPI" }, copy_rc, argb(255, 255, 255, 255), 1);
        f.typo.draw_single(gp, f.btn, "Razorpay / agnaa.in", rzp_rc, c_argb(pal.ink, 255), 1);

        if st.supporter.active {
            let b_sup_rc = rect(inner_x, sup_top, sc(244, s), sc(22, s));
            let b_conf_rc = rect(inner_x + inner_w - sc(152, s), sup_top, sc(152, s), sc(22, s));
            let s_fg = rui_badge_bg(gp, b_sup_rc, 11.0 * s, pal, RuiBadgeTone::Success);
            let c_fg = rui_badge_bg(gp, b_conf_rc, 11.0 * s, pal, RuiBadgeTone::Blue);

            let reset_rc = rect(inner_x, sup_top + sc(76, s), sc(74, s), sc(26, s));
            let prev_rc = rect(reset_rc.right + sc(8, s), sup_top + sc(76, s), sc(86, s), sc(26, s));
            st.hits.push(HitRegion { rect: reset_rc, id: HitId::ClearSupporterBtn });
            st.hits.push(HitRegion { rect: prev_rc, id: HitId::PreviewNudgeBtn });
            rui_button(gp, reset_rc, 7.0 * s, pal, RuiBtnVariant::Outline, st.hovered == Some(HitId::ClearSupporterBtn));
            rui_button(gp, prev_rc, 7.0 * s, pal, RuiBtnVariant::Ghost, st.hovered == Some(HitId::PreviewNudgeBtn));

            f.typo.draw_single(gp, f.stat_lbl, "VERIFIED · 90D", b_sup_rc, s_fg, 1);
            let cid_lbl = format!("Receipt: {}", st.supporter.confirmation_id);
            f.typo.draw_single(gp, f.stat_lbl, &cid_lbl, b_conf_rc, c_fg, 1);

            let line1 = format!(
                "Daily reminders muted until {} ({} days left)",
                st.supporter.until_display, st.supporter.days_remaining
            );
            let line2 = format!(
                "Confirmed via {} ({})  ·  {} saved so far",
                st.supporter.channel, st.supporter.masked_ref, st.time_saved_short
            );
            f.typo.draw_single(gp, f.sub, &line1, rect(inner_x, sup_top + sc(28, s), inner_w, sc(20, s)), c_argb(pal.ink, 255), 0);
            f.typo.draw_single(gp, f.meta, &line2, rect(inner_x, sup_top + sc(49, s), inner_w, sc(18, s)), c_argb(pal.muted, 255), 0);
            f.typo.draw_single(gp, f.meta, "Clear", reset_rc, c_argb(pal.muted, 255), 1);
            f.typo.draw_single(gp, f.meta, "Preview", prev_rc, c_argb(pal.blue, 255), 1);
        } else {
            let prev_w = sc(78, s);
            let prev_rc = rect(inner_x + inner_w - prev_w, sup_top - sc(2, s), prev_w, sc(22, s));
            st.hits.push(HitRegion { rect: prev_rc, id: HitId::PreviewNudgeBtn });
            rui_status_dot(gp, (inner_x + sc(6, s)) as f32, (sup_top + sc(9, s)) as f32, 3.6 * s, pal.violet, false);
            rui_button(gp, prev_rc, 6.0 * s, pal, RuiBtnVariant::Outline, st.hovered == Some(HitId::PreviewNudgeBtn));

            let row_y = sup_top + sc(46, s);
            let ver_w = sc(132, s);
            let box_w = (inner_w - ver_w - sc(8, s)).max(sc(160, s));
            let input_rc = rect(inner_x, row_y, box_w, sc(32, s));
            let ver_rc = rect(input_rc.right + sc(8, s), row_y, ver_w, sc(32, s));
            st.hits.push(HitRegion { rect: input_rc, id: HitId::RefInputBox });
            st.hits.push(HitRegion { rect: ver_rc, id: HitId::VerifyRefBtn });

            let box_bdr = if st.ref_focused || st.hovered == Some(HitId::RefInputBox) {
                pal.border_hover
            } else {
                pal.border
            };
            gp_fill_round_rect(
                gp,
                input_rc.left as f32,
                input_rc.top as f32,
                box_w as f32,
                (input_rc.bottom - input_rc.top) as f32,
                8.0 * s,
                pal.pill_bot,
                Some(box_bdr),
            );
            rui_button(gp, ver_rc, 8.0 * s, pal, RuiBtnVariant::Primary, st.hovered == Some(HitId::VerifyRefBtn));

            f.typo.draw_single(
                gp,
                f.stat_lbl,
                "SUPPORTER PASS",
                rect(inner_x + sc(16, s), sup_top, prev_rc.left - inner_x - sc(22, s), sc(18, s)),
                c_argb(pal.violet, 255),
                0,
            );
            f.typo.draw_single(gp, f.meta, "Preview", prev_rc, c_argb(pal.blue, 255), 1);
            f.typo.draw_single(
                gp,
                f.meta,
                "Enter UTR or Razorpay ID to mute reminders 90 days.",
                rect(inner_x, sup_top + sc(23, s), inner_w, sc(18, s)),
                c_argb(pal.muted, 255),
                0,
            );

            let has_text = !st.ref_input.is_empty();
            let disp_ref = if has_text {
                if st.ref_focused { format!("{}|", st.ref_input) } else { st.ref_input.clone() }
            } else if st.ref_focused {
                "|".to_string()
            } else {
                "UTR, pay_..., or AVA-...".to_string()
            };
            let box_col = if has_text || st.ref_focused { c_argb(pal.ink, 255) } else { c_argb(pal.muted, 255) };
            f.typo.draw_single(
                gp,
                f.sub,
                &disp_ref,
                rect(input_rc.left + sc(10, s), input_rc.top, box_w - sc(20, s), sc(32, s)),
                box_col,
                0,
            );
            let ver_lbl = if st.ref_input.trim().is_empty() { "Paste & Verify" } else { "Verify 90d" };
            f.typo.draw_single(gp, f.btn, ver_lbl, ver_rc, argb(255, 255, 255, 255), 1);

            let fb_col = state_color(pal, st.visual_state);
            let fb_txt = if st.status.contains("Verified") || st.visual_state == VisualState::Error {
                st.status.clone()
            } else {
                String::new()
            };
            f.typo.draw_single(gp, f.meta, &fb_txt, rect(inner_x, row_y + sc(38, s), inner_w, sc(18, s)), c_argb(fb_col, 255), 0);
        }

        f.typo.draw_single(
            gp,
            f.meta,
            "Optional support · Microsoft is not a sponsor or fundraiser.",
            rect(inner_x, foot_div_y - sc(18, s), inner_w, sc(16, s)),
            c_argb(pal.muted, 255),
            1,
        );
        let foot_y = foot_div_y + sc(9, s);
        let brand_col = c_argb(pal.ink, 255);
        let mw = gp_draw_agnaa_brand_mark(gp, &f.typo, inner_x as f32, foot_y as f32, 21.0 * s, brand_col);
        let fx = inner_x + mw.round() as i32 + sc(10, s);
        f.typo.draw_single(gp, f.meta, "Designed by AGNAA FOUNDATION", rect(fx, foot_y, inner_w - sc(150, s), sc(22, s)), c_argb(pal.muted, 255), 0);
        f.typo.draw_single(gp, f.meta, "© 2026 AGNAA™ · agnaa.in", rect(inner_x, foot_y, inner_w, sc(22, s)), c_argb(pal.muted, 255), 2);
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        unsafe fn save_bmp(w: i32, h: i32, path: &str, draw_fn: impl FnOnce(HDC, *mut GpGraphics)) {
            ensure_gdiplus();
            let screen_dc = windows_sys::Win32::Graphics::Gdi::GetDC(null_mut());
            let mem_dc = CreateCompatibleDC(screen_dc);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [std::mem::zeroed()],
            };
            let mut bits: *mut c_void = null_mut();
            let dib = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let old = SelectObject(mem_dc, dib as _);
            let mut gp: *mut GpGraphics = null_mut();
            GdipCreateFromHDC(mem_dc, &mut gp);
            GdipSetSmoothingMode(gp, SmoothingModeAntiAlias8x8);
            draw_fn(mem_dc, gp);
            GdipDeleteGraphics(gp);

            let raw = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
            let file_size = 54u32 + raw.len() as u32;
            let mut bmp = Vec::with_capacity(file_size as usize);
            bmp.extend_from_slice(b"BM");
            bmp.extend_from_slice(&file_size.to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            bmp.extend_from_slice(&54u32.to_le_bytes());
            bmp.extend_from_slice(&40u32.to_le_bytes());
            bmp.extend_from_slice(&w.to_le_bytes());
            bmp.extend_from_slice(&(-h).to_le_bytes());
            bmp.extend_from_slice(&1u16.to_le_bytes());
            bmp.extend_from_slice(&32u16.to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            bmp.extend_from_slice(&(raw.len() as u32).to_le_bytes());
            bmp.extend_from_slice(&[0u8; 16]);
            bmp.extend_from_slice(raw);
            std::fs::write(path, bmp).unwrap();

            SelectObject(mem_dc, old);
            DeleteObject(dib as _);
            DeleteDC(mem_dc);
            windows_sys::Win32::Graphics::Gdi::ReleaseDC(null_mut(), screen_dc);
        }

        #[test]
        #[ignore]
        fn render_minimal_v4_screenshots() {
            unsafe {
                let out_dir = r"C:\Users\sridh\.gemini\antigravity\brain\131e9f48-0e6e-4409-8efb-5bbf01be38a5\scratch";
                std::fs::create_dir_all(out_dir).unwrap();
                let (tx, _rx) = std::sync::mpsc::channel();
                let mut st = WindowState {
                    main_hwnd: null_mut(),
                    hud_hwnd: null_mut(),
                    hud_active: false,
                    nudge_hwnd: null_mut(),
                    nudge_active: false,
                    nudge_hovered: None,
                    nudge_copied: false,
                    nudge_hits: Vec::new(),
                    page: UiPage::Home,
                    supporter: SupporterUiInfo::default(),
                    ref_input: String::new(),
                    ref_focused: false,
                    entries: vec![
                        UiEntry {
                            orig_index: 0,
                            timestamp: "8:45 AM".to_string(),
                            text: "So are you able to listen to what I am saying and point it down as fast as possible?".to_string(),
                            words: 19,
                        },
                        UiEntry {
                            orig_index: 1,
                            timestamp: "8:41 AM".to_string(),
                            text: "- 70% neutral slate gray canvas\n- 20% dark blue active accents & audio\n- 10% violet peak highlights".to_string(),
                            words: 17,
                        },
                        UiEntry {
                            orig_index: 2,
                            timestamp: "Yesterday".to_string(),
                            text: "Offline voice transcription at the speed of thought.".to_string(),
                            words: 12,
                        },
                    ],
                    gamify: history::compute_gamify_profile(
                        &history::LifetimeStats {
                            installed_ymd: "2026-12-17".to_string(),
                            lifetime_words: 1284,
                            lifetime_dictations: 18,
                            streak_days: 4,
                            last_active_ymd: "2026-12-17".to_string(),
                            hands_free_used: true,
                            read_aloud_used: false,
                        },
                        false,
                    ),
                    words_formatted: "1,284".to_string(),
                    time_saved_short: "49m".to_string(),
                    time_compare_sub: "vs 64m typing".to_string(),
                    model_label: "Swift".to_string(),
                    lang_label: "Auto 25".to_string(),
                    mic_label: "Realtek Mic".to_string(),
                    sens_label: "Auto".to_string(),
                    hud_enabled: true,
                    live_preview_enabled: true,
                    autostart_enabled: false,
                    update_label: "Check Updates".to_string(),
                    update_ready: false,
                    status: "Listening live...".to_string(),
                    live_text: "Almost live transcription streaming cleanly in real time...".to_string(),
                    visual_state: VisualState::Recording,
                    dark_mode: true,
                    scroll_y: 0,
                    max_scroll: 0,
                    viewport_top: 0,
                    viewport_bottom: 0,
                    thumb_travel: 1,
                    dragging_scroll: false,
                    drag_start_y: 0,
                    drag_start_scroll: 0,
                    hovered: None,
                    hovered_card: Some(0),
                    copied_upi: false,
                    copied_card: None,
                    confirm_clear: false,
                    live_level: 0.86,
                    smooth_level: 0.86,
                    live_bands: [0.22, 1.0, 0.65],
                    smooth_bands: [0.22, 1.0, 0.65],
                    spring_vel: [0.0; 3],
                    anim_phase: 14,
                    cached_bg: null_mut(),
                    cached_bg_w: 0,
                    cached_bg_h: 0,
                    cached_bg_dark: true,
                    hits: Vec::new(),
                    card_rects: Vec::new(),
                    action_tx: tx,
                };

                // 1. Dark Mode Home (Live Transcribing)
                save_bmp(560, 680, &format!(r"{out_dir}\design_dark_home_live.bmp"), |hdc, _gp| {
                    paint_window_dims(560, 680, 1.0, hdc, &mut st, false);
                });

                // 2. Dark Mode Unified Settings
                st.page = UiPage::Settings;
                st.visual_state = VisualState::Idle;
                st.live_text.clear();
                st.status = "Swift · Hold Ctrl + Win".to_string();
                save_bmp(560, 680, &format!(r"{out_dir}\design_settings_dark.bmp"), |hdc, _gp| {
                    paint_window_dims(560, 680, 1.0, hdc, &mut st, false);
                });

                // 3. Light Mode Home (70% White + 20% Dark Blue + 10% Violet)
                st.page = UiPage::Home;
                st.dark_mode = false;
                st.hovered_card = None;
                st.status = "Hold Ctrl + Win to dictate".to_string();
                save_bmp(560, 680, &format!(r"{out_dir}\design_light_home.bmp"), |hdc, _gp| {
                    paint_window_dims(560, 680, 1.0, hdc, &mut st, false);
                });

                // 4. Floating HUD Pills Showcase (Pure Voice-Modulated AVA Scaling: no generic bar waveform)
                save_bmp(520, 224, &format!(r"{out_dir}\design_floating_hud.bmp"), |_hdc, gp| {
                    gp_draw_aurora_canvas(gp, 520.0, 224.0, true);

                    // Dark Pill — 90%-110% centroid spring + dynamic spread [96% · 110% · 90%]
                    gp_fill_round_rect(gp, 42.0, 26.0, 166.0, 40.0, 20.0, argb(246, 12, 13, 18), Some(argb(175, 34, 100, 229)));
                    gp_draw_ava_triangles(gp, 88.0, 46.0, 56.0, 1, 0.72, [0.30, 1.0, 0.0], 14, true);
                    gp_draw_text(gp, "Listening", 128.0, 26.0, 68.0, 40.0, 9.5, true, argb(255, 255, 255, 255), true);

                    // Light Pill — 90%-110% consonant swing [110% · 90% · 105%]
                    gp_fill_round_rect(gp, 252.0, 16.0, 224.0, 60.0, 14.0, argb(255, 255, 255, 255), None);
                    gp_fill_round_rect(gp, 281.0, 26.0, 166.0, 40.0, 20.0, argb(255, 255, 255, 255), Some(argb(175, 30, 58, 138)));
                    gp_draw_ava_triangles(gp, 327.0, 46.0, 56.0, 1, 0.76, [1.0, 0.0, 0.74], 18, false);
                    gp_draw_text(gp, "Listening", 367.0, 26.0, 68.0, 40.0, 9.5, true, argb(255, 10, 12, 16), true);

                    // Live Caption Pill — 90%-110% modulated AVA + streaming text
                    gp_fill_round_rect(gp, 76.0, 108.0, 368.0, 40.0, 20.0, argb(246, 12, 13, 18), Some(argb(175, 34, 100, 229)));
                    gp_draw_ava_triangles(gp, 116.0, 128.0, 50.0, 1, 0.78, [0.15, 0.95, 0.62], 14, true);
                    gp_draw_text(gp, "So are you able to listen to what I am...", 150.0, 108.0, 280.0, 40.0, 9.5, false, argb(255, 255, 255, 255), false);

                    // Done / Pasted Pill — crisp Subtle Delight 1-2-3 hop frame
                    gp_fill_round_rect(gp, 177.0, 166.0, 166.0, 40.0, 20.0, argb(246, 12, 13, 18), Some(argb(175, 34, 100, 229)));
                    gp_draw_ava_triangles(gp, 225.0, 186.0, 54.0, 4, 0.0, [0.5; 3], 12, true);
                    gp_draw_text(gp, "Pasted", 263.0, 166.0, 68.0, 40.0, 9.5, true, argb(255, 167, 139, 250), true);
                });

                // 4b. AVA 2 Living Character Emotions Showcase (70% Idle + Active/Transition States)
                save_bmp(620, 414, &format!(r"{out_dir}\design_ava2_emotions.bmp"), |_hdc, gp| {
                    let pal = palette(true);
                    let f = UiFonts::new(1.0);
                    gp_draw_aurora_canvas(gp, 620.0, 414.0, true);

                    f.typo.draw_single(gp, f.title, "AVA · Motion", rect(22, 16, 440, 26), argb(255, 255, 255, 255), 0);
                    f.typo.draw_single(gp, f.meta, "Subtle personality. Zero distraction.", rect(22, 42, 576, 18), c_argb(pal.muted, 255), 0);

                    let cards: [(&str, &str, &str, u8, f32, [f32; 3], u32); 6] = [
                        ("Awake", "70%", "Calm breath", 0, 0.0, [0.5; 3], 42),
                        ("Listening", "VOICE", "Sound reactive", 1, 0.85, [0.25, 1.0, 0.68], 14),
                        ("Thinking", "15%", "Gentle orbit", 2, 0.35, [0.5; 3], 22),
                        ("Nod", "8%", "Warm bow", 6, 0.0, [0.5; 3], 14),
                        ("Delight", "7%", "Done hop", 4, 0.0, [0.5; 3], 12),
                        ("Pardon", "QUIET", "Curious tilt", 5, 0.0, [0.5; 3], 24),
                    ];
                    let pad = 22;
                    let gap = 12;
                    let cw = (620 - pad * 2 - gap) / 2;
                    let ch = 98;
                    for (idx, &(title, badge, sub, kind, lvl, bands, phase)) in cards.iter().enumerate() {
                        let col = (idx % 2) as i32;
                        let row = (idx / 2) as i32;
                        let x = pad + col * (cw + gap);
                        let y = 74 + row * (ch + gap);
                        rui_card(gp, rect(x, y, cw, ch), 12.0, &pal, kind == 1 || kind == 4, false, false);
                        gp_fill_round_rect(gp, (x + 12) as f32, (y + 14) as f32, 74.0, 70.0, 10.0, argb(255, 16, 18, 25), Some(pal.border));
                        gp_draw_ava_triangles(gp, (x + 49) as f32, (y + 49) as f32, 56.0, kind, lvl, bands, phase, true);
                        f.typo.draw_single(gp, f.btn, title, rect(x + 98, y + 14, cw - 110, 22), argb(255, 255, 255, 255), 0);
                        f.typo.draw_single(gp, f.meta, sub, rect(x + 98, y + 37, cw - 110, 20), c_argb(pal.muted, 255), 0);
                        let b_rc = rect(x + 98, y + 63, 76, 18);
                        let b_fg = rui_badge_bg(gp, b_rc, 5.0, &pal, if kind == 1 || kind == 4 { RuiBadgeTone::Violet } else { RuiBadgeTone::Blue });
                        f.typo.draw_single(gp, f.stat_lbl, badge, b_rc, b_fg, 1);
                    }
                });

                // 5. Support Agnaa UPI QR Page (Dark Mode, Pending Confirmation)
                st.page = UiPage::Support;
                st.dark_mode = true;
                save_bmp(560, 680, &format!(r"{out_dir}\design_support_qr.bmp"), |hdc, _gp| {
                    paint_window_dims(560, 680, 1.0, hdc, &mut st, false);
                });

                // 6. Support Verified Supporter Pass (90-Day Muted Confirmation)
                st.supporter = SupporterUiInfo {
                    active: true,
                    until_display: "Mar 15, 2027".to_string(),
                    days_remaining: 90,
                    confirmation_id: "AGNA-7F2A-91C4".to_string(),
                    channel: "Razorpay".to_string(),
                    masked_ref: "pay_Q•••Zr1A".to_string(),
                };
                save_bmp(560, 680, &format!(r"{out_dir}\design_support_verified.bmp"), |hdc, _gp| {
                    paint_window_dims(560, 680, 1.0, hdc, &mut st, false);
                });

                // 7. Once-a-Day Time Saved + Scannable QR Notification Card
                save_bmp(446, 240, &format!(r"{out_dir}\design_daily_notification.bmp"), |_hdc, gp| {
                    gp_draw_aurora_canvas(gp, 446.0, 240.0, true);
                    paint_daily_nudge_card_at(gp, 14, 14, 418, 212, 1.0, &mut st, false);
                });

                // 8. Standalone Master QR Card (1080x1480 Apple SF Pro GDI+)
                save_bmp(1080, 1480, &format!(r"{out_dir}\agnaa_upi_qr_master.bmp"), |_hdc, gp| {
                    let pal = palette(true);
                    let typo = AppleTypo::new();
                    gp_draw_aurora_canvas(gp, 1080.0, 1480.0, true);

                    let f_hdr = typo.font(44.0, true);
                    let f_badge = typo.font(24.0, true);
                    let f_sub = typo.font(27.0, false);
                    let f_org = typo.font(42.0, true);
                    let f_upi = typo.font(30.0, true);
                    let f_foot = typo.font(23.0, false);

                    gp_draw_agnaa_delta_logo(gp, 198.0, 128.0, 74.0);
                    typo.draw_single(
                        gp,
                        f_hdr,
                        "AVA - AGNAA™ VOICE AGENT",
                        rect(248, 92, 720, 72),
                        argb(255, 255, 255, 255),
                        0,
                    );

                    let b_rc = rect(240, 200, 600, 48);
                    let b_fg = rui_badge_bg(gp, b_rc, 24.0, &pal, RuiBadgeTone::Violet);
                    typo.draw_single(gp, f_badge, "AGNAA FOUNDATION · ACCEPTED HERE", b_rc, b_fg, 1);

                    typo.draw_single(
                        gp,
                        f_sub,
                        "Scan any UPI QR · PhonePe · GPay · Paytm",
                        rect(80, 272, 920, 42),
                        c_argb(pal.muted, 255),
                        1,
                    );

                    gp_draw_agnaa_upi_qr(gp, 190.0, 344.0, 700.0, true);

                    typo.draw_single(
                        gp,
                        f_org,
                        "AGNAA FOUNDATION",
                        rect(60, 1082, 960, 62),
                        argb(255, 255, 255, 255),
                        1,
                    );

                    let upi_rc = rect(280, 1170, 520, 64);
                    let upi_fg = rui_badge_bg(gp, upi_rc, 32.0, &pal, RuiBadgeTone::Blue);
                    typo.draw_single(gp, f_upi, "UPI ID:  8826214348@ybl", upi_rc, upi_fg, 1);

                    let est_w = 54.0 * 1.48;
                    gp_draw_agnaa_brand_mark(gp, &typo, (1080.0 - est_w) * 0.5, 1280.0, 54.0, argb(255, 255, 255, 255));
                    typo.draw_single(
                        gp,
                        f_foot,
                        "Designed by AGNAA FOUNDATION  ·  Copyright © 2026 AGNAA™  ·  agnaa.in",
                        rect(60, 1372, 960, 42),
                        c_argb(pal.muted, 255),
                        1,
                    );

                    for gf in [f_hdr, f_badge, f_sub, f_org, f_upi, f_foot] {
                        if !gf.is_null() {
                            GdipDeleteFont(gf);
                        }
                    }
                });
            }
        }
    }
    fn hit_test(st: &WindowState, x: i32, y: i32) -> Option<HitId> {
        for h in st.hits.iter().rev() {
            if x >= h.rect.left && x <= h.rect.right && y >= h.rect.top && y <= h.rect.bottom {
                return Some(h.id);
            }
        }
        None
    }

    fn card_hit_test(st: &WindowState, x: i32, y: i32) -> Option<usize> {
        if y < st.viewport_top || y > st.viewport_bottom {
            return None;
        }
        for &(rc, orig_idx) in &st.card_rects {
            if x >= rc.left && x <= rc.right && y >= rc.top && y <= rc.bottom {
                return Some(orig_idx);
            }
        }
        None
    }

    fn state_color(pal: &Palette, st: VisualState) -> (u8, u8, u8) {
        match st {
            VisualState::Idle => pal.violet,
            VisualState::Recording => pal.violet,
            VisualState::Processing => pal.blue,
            VisualState::Speaking => pal.blue,
            VisualState::Success => pal.blue,
            VisualState::Error => pal.violet,
        }
    }
}

#[cfg(target_os = "windows")]
pub use imp::{AvaWindow, UiAction, UiEntry, VisualState};