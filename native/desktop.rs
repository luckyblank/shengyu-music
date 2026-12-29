//! Native desktop integration. All window operations run on the eframe UI thread.
//! Media keys are received through Windows messages and SMTC without registering
//! system-wide shortcuts. The application owns playback and consumes `poll()`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Toggle,
    Stop,
    Next,
    Previous,
    Show,
    Quit,
    Mini,
}

#[cfg(not(target_os = "windows"))]
pub struct Desktop;

#[cfg(not(target_os = "windows"))]
impl Desktop {
    pub fn new(_: isize) -> Self {
        Self
    }
    pub fn window_corners(&mut self, _: bool, _: bool, _: f32) {}
    pub fn can_hide(&self) -> bool {
        false
    }
    pub fn poll(&mut self) -> Vec<Action> {
        Vec::new()
    }
    pub fn update(&mut self, _: &str, _: &str, _: bool, _: f32, _: f32) {}
}

#[cfg(target_os = "windows")]
pub use platform::{wake, Desktop};

#[cfg(target_os = "windows")]
mod toolbar;

#[cfg(not(target_os = "windows"))]
pub fn wake(_hwnd: isize, _pid: u32) {}

#[cfg(target_os = "windows")]
mod platform {
    use super::{toolbar::ToolbarIcons, Action};
    use std::{
        collections::VecDeque,
        mem::size_of,
        sync::{
            atomic::{AtomicBool, AtomicIsize, Ordering},
            Arc, Mutex,
        },
    };
    use windows::{
        core::{w, HSTRING, PCWSTR},
        Foundation::{EventRegistrationToken, TimeSpan, TypedEventHandler},
        Media::{
            MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
            SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
            SystemMediaTransportControlsTimelineProperties,
        },
        Win32::{
            Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
            System::{
                Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
                WinRT::{
                    ISystemMediaTransportControlsInterop, RoInitialize, RoUninitialize,
                    RO_INIT_SINGLETHREADED,
                },
            },
            UI::{
                Shell::{
                    DefSubclassProc, ITaskbarList3, RemoveWindowSubclass, SetWindowSubclass,
                    Shell_NotifyIconW, TaskbarList, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD,
                    NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
                    TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED, THBF_ENABLED, THBF_HIDDEN,
                    THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON,
                },
                WindowsAndMessaging::{
                    AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, DestroyIcon,
                    DestroyMenu, GetCursorPos, LoadIconW, PostMessageW, RegisterWindowMessageW,
                    SetForegroundWindow, TrackPopupMenu, HICON, IDI_APPLICATION, LR_DEFAULTCOLOR,
                    MF_SEPARATOR, MF_STRING, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP,
                    WM_APPCOMMAND, WM_COMMAND, WM_CONTEXTMENU, WM_DISPLAYCHANGE, WM_DPICHANGED,
                    WM_LBUTTONDBLCLK, WM_NCDESTROY, WM_NULL, WM_RBUTTONUP, WM_SETTINGCHANGE,
                    WM_SYSCOLORCHANGE, WM_THEMECHANGED,
                },
            },
        },
    };

    const SUBCLASS_ID: usize = 0x5348_454e;
    const TRAY_ID: u32 = 1;
    const TRAY_MESSAGE: u32 = WM_APP + 41;
    const WAKE_MESSAGE: u32 = WM_APP + 42;
    pub fn wake(hwnd: isize, pid: u32) {
        use windows::Win32::UI::WindowsAndMessaging::{
            AllowSetForegroundWindow, GetWindowThreadProcessId,
        };
        let mut owner = 0;
        if hwnd == 0 || pid == 0 {
            return;
        }
        unsafe {
            GetWindowThreadProcessId(window(hwnd), Some(&mut owner));
            if owner == pid {
                let _ = AllowSetForegroundWindow(pid);
                let _ = PostMessageW(window(hwnd), WAKE_MESSAGE, WPARAM(0), LPARAM(0));
            }
        }
    }
    const NIN_SELECT: u32 = 0x400;
    const NIN_KEYSELECT: u32 = 0x401;
    const THBN_CLICKED: usize = 0x1800;
    const PREVIOUS_ID: u32 = 1101;
    const TOGGLE_ID: u32 = 1102;
    const NEXT_ID: u32 = 1103;
    const SHOW_ID: usize = 1201;
    const MINI_ID: usize = 1202;
    const QUIT_ID: usize = 1203;

    struct Shared {
        hwnd: AtomicIsize,
        playing: AtomicBool,
        commands: Mutex<VecDeque<Action>>,
        taskbar_created: AtomicBool,
        shell_theme_changed: AtomicBool,
        taskbar_message: u32,
        explorer_message: u32,
        tray_created: AtomicBool,
    }

    impl Shared {
        fn push(&self, action: Action) {
            // A hidden window might not receive a redraw until it is visible again.
            if matches!(action, Action::Show | Action::Mini | Action::Quit) {
                let handle = self.hwnd.load(Ordering::Relaxed);
                if handle != 0 {
                    use windows::Win32::UI::WindowsAndMessaging::{
                        IsWindowVisible, ShowWindowAsync, SW_SHOW,
                    };
                    unsafe {
                        if action == Action::Quit || !IsWindowVisible(window(handle)).as_bool() {
                            let _ = ShowWindowAsync(window(handle), SW_SHOW);
                        }
                    }
                }
            }
            if let Ok(mut queue) = self.commands.lock() {
                // Bound accidental repeats without losing the most recent command.
                if queue.len() == 64 {
                    queue.pop_front();
                }
                queue.push_back(action);
            }
        }
    }

    pub struct Desktop {
        shared: Arc<Shared>,
        corners: WindowCorners,
        taskbar: Option<ITaskbarList3>,
        controls: Option<SystemMediaTransportControls>,
        controls_token: Option<EventRegistrationToken>,
        tray_icon: HICON,
        owns_tray_icon: bool,
        button_icons: ToolbarIcons,
        subclass_installed: bool,
        has_tray: bool,
        toolbar_installed: bool,
        runtime_initialized: bool,
        title: String,
        artist: String,
        playing: Option<bool>,
        progress: Option<(u64, u64)>,
        timeline_second: Option<(u64, u64)>,
    }

    // winit has applied the monitor DPI by now. Work in physical pixels for
    // both rectangles, before the first visible frame. Never run this on redraw,
    // restore or tray activation, so a user-moved window stays where it was left.
    fn center_on_open(hwnd: HWND) {
        use windows::Win32::{
            Foundation::RECT,
            Graphics::Gdi::{
                GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
            },
            UI::WindowsAndMessaging::{
                GetWindowRect, IsIconic, IsZoomed, SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER,
            },
        };
        let mut bounds = RECT::default();
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            if IsIconic(hwnd).as_bool()
                || IsZoomed(hwnd).as_bool()
                || GetWindowRect(hwnd, &mut bounds).is_err()
                || !GetMonitorInfoW(
                    MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                    &mut monitor,
                )
                .as_bool()
            {
                return;
            }
            if let Some([x, y, width, height]) = opening_bounds(
                monitor.rcWork,
                bounds.right - bounds.left,
                bounds.bottom - bounds.top,
            ) {
                let _ = SetWindowPos(
                    hwnd,
                    HWND::default(),
                    x,
                    y,
                    width,
                    height,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }

    fn opening_bounds(
        work: windows::Win32::Foundation::RECT,
        width: i32,
        height: i32,
    ) -> Option<[i32; 4]> {
        let (w, h) = (work.right - work.left, work.bottom - work.top);
        if w <= 0 || h <= 0 || width <= 0 || height <= 0 {
            return None;
        }
        // On a small display, fit the entire player without stretching the art.
        let scale = (w as f64 / width as f64)
            .min(h as f64 / height as f64)
            .min(1.);
        let width = (width as f64 * scale).round() as i32;
        let height = (height as f64 * scale).round() as i32;
        Some([
            work.left + (w - width) / 2,
            work.top + (h - height) / 2,
            width,
            height,
        ])
    }

    #[test]
    fn initial_window_respects_taskbars_and_secondary_monitor_origins() {
        use windows::Win32::Foundation::RECT;
        let work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        assert_eq!(opening_bounds(work, 1320, 880), Some([300, 80, 1320, 880]));
        let second = RECT {
            left: -1872,
            top: -200,
            right: 0,
            bottom: 880,
        };
        assert_eq!(
            opening_bounds(second, 540, 150),
            Some([-1206, 265, 540, 150])
        );
        assert_eq!(opening_bounds(work, 1980, 1320), Some([180, 0, 1560, 1040]));
        assert_eq!(opening_bounds(RECT::default(), 1320, 880), None);
    }

    impl Desktop {
        pub fn new(hwnd: isize) -> Self {
            if hwnd != 0 {
                center_on_open(window(hwnd));
            }
            unsafe {
                let runtime_initialized = RoInitialize(RO_INIT_SINGLETHREADED).is_ok();
                let shared = Arc::new(Shared {
                    hwnd: AtomicIsize::new(hwnd),
                    playing: AtomicBool::new(false),
                    commands: Mutex::new(VecDeque::new()),
                    taskbar_created: AtomicBool::new(false),
                    shell_theme_changed: AtomicBool::new(false),
                    taskbar_message: RegisterWindowMessageW(w!("TaskbarButtonCreated")),
                    explorer_message: RegisterWindowMessageW(w!("TaskbarCreated")),
                    tray_created: AtomicBool::new(false),
                });
                let subclass_installed = hwnd != 0
                    && SetWindowSubclass(
                        window(hwnd),
                        Some(subclass),
                        SUBCLASS_ID,
                        Arc::as_ptr(&shared) as usize,
                    )
                    .as_bool();
                let owned_icon = app_icon();
                let owns_tray_icon = owned_icon.is_some();
                let tray_icon = owned_icon
                    .unwrap_or_else(|| LoadIconW(None, IDI_APPLICATION).unwrap_or_default());
                let taskbar: Option<ITaskbarList3> =
                    CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).ok();
                if let Some(t) = &taskbar {
                    let _ = t.HrInit();
                }
                let (controls, controls_token) = media_controls(hwnd, &shared);
                let mut desktop = Self {
                    shared,
                    corners: WindowCorners::default(),
                    taskbar,
                    controls,
                    controls_token,
                    tray_icon,
                    owns_tray_icon,
                    button_icons: ToolbarIcons::new(),
                    subclass_installed,
                    has_tray: false,
                    toolbar_installed: false,
                    runtime_initialized,
                    title: String::new(),
                    artist: String::new(),
                    playing: None,
                    progress: None,
                    timeline_second: None,
                };
                if subclass_installed {
                    desktop.add_tray();
                    desktop.add_toolbar();
                }
                desktop
            }
        }

        pub fn window_corners(&mut self, square: bool, compact: bool, scale: f32) {
            let hwnd = self.shared.hwnd.load(Ordering::Relaxed);
            if hwnd != 0 {
                self.corners.update(window(hwnd), square, compact, scale)
            }
        }

        pub fn poll(&mut self) -> Vec<Action> {
            unsafe {
                if self.shared.tray_created.swap(false, Ordering::Relaxed) {
                    self.add_tray();
                }
                let created = self.shared.taskbar_created.swap(false, Ordering::Relaxed);
                let theme_changed = self
                    .shared
                    .shell_theme_changed
                    .swap(false, Ordering::Relaxed);
                if created {
                    self.toolbar_installed = false;
                    self.progress = None;
                }
                if created || theme_changed {
                    self.refresh_toolbar();
                }
            }
            self.shared
                .commands
                .lock()
                .map(|mut q| q.drain(..).collect())
                .unwrap_or_default()
        }

        pub fn update(
            &mut self,
            title: &str,
            artist: &str,
            playing: bool,
            position: f32,
            duration: f32,
        ) {
            let hwnd = self.shared.hwnd.load(Ordering::Relaxed);
            if hwnd == 0 {
                return;
            }
            let metadata_changed = title != self.title || artist != self.artist;
            let playing_changed = self.playing != Some(playing);
            self.shared.playing.store(playing, Ordering::Relaxed);
            self.title = title.to_owned();
            self.artist = artist.to_owned();
            self.playing = Some(playing);
            let total = if duration.is_finite() && duration > 0.0 {
                (duration as f64 * 1000.0) as u64
            } else {
                0
            };
            let elapsed = if position.is_finite() && position > 0.0 {
                ((position as f64 * 1000.0) as u64).min(total)
            } else {
                0
            };
            unsafe {
                if metadata_changed || playing_changed {
                    let mut data = self.tray_data();
                    data.uFlags = NIF_TIP;
                    let caption = if title.is_empty() {
                        "声屿音乐".to_owned()
                    } else {
                        format!(
                            "{} · {}{}",
                            title,
                            artist,
                            if playing { "" } else { "（已暂停）" }
                        )
                    };
                    let mut tip = [0; 128];
                    wide_copy(&mut tip, &caption);
                    data.szTip = tip;
                    let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
                    if self.toolbar_installed {
                        if let Some(t) = &self.taskbar {
                            let _ = t.ThumbBarUpdateButtons(window(hwnd), &self.buttons(false));
                        }
                    }
                    if let Some(controls) = &self.controls {
                        let _ = controls.SetPlaybackStatus(if title.is_empty() {
                            MediaPlaybackStatus::Stopped
                        } else if playing {
                            MediaPlaybackStatus::Playing
                        } else {
                            MediaPlaybackStatus::Paused
                        });
                        if metadata_changed {
                            if let Ok(display) = controls.DisplayUpdater() {
                                let _ = display.SetType(MediaPlaybackType::Music);
                                if let Ok(music) = display.MusicProperties() {
                                    let _ = music.SetTitle(&HSTRING::from(title));
                                    let _ = music.SetArtist(&HSTRING::from(artist));
                                }
                                let _ = display.Update();
                            }
                        }
                    }
                }
                if self.progress != Some((elapsed, total)) || playing_changed {
                    if let Some(t) = &self.taskbar {
                        let _ = t.SetProgressState(
                            window(hwnd),
                            if total == 0 {
                                TBPF_NOPROGRESS
                            } else if playing {
                                TBPF_NORMAL
                            } else {
                                TBPF_PAUSED
                            },
                        );
                        if total > 0 {
                            let _ = t.SetProgressValue(window(hwnd), elapsed, total);
                        }
                    }
                    self.progress = Some((elapsed, total));
                }
                let seconds = (elapsed / 1000, total / 1000);
                if self.timeline_second != Some(seconds) {
                    if let Some(controls) = &self.controls {
                        if let Ok(timeline) = SystemMediaTransportControlsTimelineProperties::new()
                        {
                            let end = TimeSpan {
                                Duration: (total.min(i64::MAX as u64 / 10_000) * 10_000) as i64,
                            };
                            let _ = timeline.SetStartTime(TimeSpan { Duration: 0 });
                            let _ = timeline.SetMinSeekTime(TimeSpan { Duration: 0 });
                            let _ = timeline.SetEndTime(end);
                            let _ = timeline.SetMaxSeekTime(end);
                            let _ = timeline.SetPosition(TimeSpan {
                                Duration: (elapsed.min(i64::MAX as u64 / 10_000) * 10_000) as i64,
                            });
                            let _ = controls.UpdateTimelineProperties(&timeline);
                        }
                    }
                    self.timeline_second = Some(seconds);
                }
            }
        }

        pub fn can_hide(&self) -> bool {
            self.has_tray
        }
        fn tray_data(&self) -> NOTIFYICONDATAW {
            NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: window(self.shared.hwnd.load(Ordering::Relaxed)),
                uID: TRAY_ID,
                ..Default::default()
            }
        }

        unsafe fn add_tray(&mut self) {
            if !self.subclass_installed || self.shared.hwnd.load(Ordering::Relaxed) == 0 {
                return;
            }
            let mut data = self.tray_data();
            data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            data.uCallbackMessage = TRAY_MESSAGE;
            data.hIcon = self.tray_icon;
            let mut tip = [0; 128];
            wide_copy(&mut tip, "声屿音乐");
            data.szTip = tip;
            self.has_tray = Shell_NotifyIconW(NIM_ADD, &data).as_bool();
            if self.has_tray {
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
            }
        }

        fn buttons(&self, hide: bool) -> [THUMBBUTTON; 3] {
            let playing = self.playing.unwrap_or(false);
            let details = [
                (PREVIOUS_ID, 0, "上一首"),
                (
                    TOGGLE_ID,
                    if playing { 2 } else { 1 },
                    if playing { "暂停" } else { "播放" },
                ),
                (NEXT_ID, 3, "下一首"),
            ];
            details.map(|(id, icon, tip)| {
                let mut button = THUMBBUTTON {
                    dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
                    iId: id,
                    hIcon: self.button_icons.handles[icon],
                    dwFlags: if hide { THBF_HIDDEN } else { THBF_ENABLED },
                    ..Default::default()
                };
                wide_copy(&mut button.szTip, tip);
                button
            })
        }

        unsafe fn refresh_toolbar(&mut self) {
            let hwnd = self.shared.hwnd.load(Ordering::Relaxed);
            if hwnd == 0 {
                return;
            }
            if let Some(icons) = self.button_icons.for_changed_theme() {
                // The shell may still be using the original set during update.
                let previous = std::mem::replace(&mut self.button_icons, icons);
                if let Some(taskbar) = &self.taskbar {
                    if self.toolbar_installed
                        && taskbar
                            .ThumbBarUpdateButtons(window(hwnd), &self.buttons(false))
                            .is_err()
                    {
                        self.button_icons = previous;
                    }
                }
            }
            self.add_toolbar();
        }

        unsafe fn add_toolbar(&mut self) {
            let hwnd = self.shared.hwnd.load(Ordering::Relaxed);
            if !self.subclass_installed || hwnd == 0 || self.toolbar_installed {
                return;
            }
            if let Some(t) = &self.taskbar {
                self.toolbar_installed = t
                    .ThumbBarAddButtons(window(hwnd), &self.buttons(false))
                    .is_ok();
            }
        }
    }

    impl Drop for Desktop {
        fn drop(&mut self) {
            unsafe {
                if let Some(controls) = self.controls.take() {
                    if let Some(token) = self.controls_token.take() {
                        let _ = controls.RemoveButtonPressed(token);
                    }
                    let _ = controls.SetIsEnabled(false);
                }
                let hwnd = self.shared.hwnd.load(Ordering::Relaxed);
                if hwnd != 0 {
                    if let Some(t) = self.taskbar.take() {
                        let _ = t.SetProgressState(window(hwnd), TBPF_NOPROGRESS);
                        if self.toolbar_installed {
                            let _ = t.ThumbBarUpdateButtons(window(hwnd), &self.buttons(true));
                        }
                    }
                    let _ = Shell_NotifyIconW(NIM_DELETE, &self.tray_data());
                    if self.subclass_installed {
                        let _ = RemoveWindowSubclass(window(hwnd), Some(subclass), SUBCLASS_ID);
                    }
                }
                self.taskbar = None;
                if self.owns_tray_icon {
                    let _ = DestroyIcon(self.tray_icon);
                }
                if self.runtime_initialized {
                    RoUninitialize();
                }
            }
        }
    }

    #[derive(Default)]
    struct WindowCorners {
        square: Option<bool>,
        use_region: bool,
        region: Option<(i32, i32, i32)>,
    }

    impl WindowCorners {
        fn update(&mut self, hwnd: HWND, square: bool, compact: bool, scale: f32) {
            use windows::Win32::{
                Foundation::RECT,
                Graphics::{
                    Dwm::{
                        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
                        DWMWCP_ROUND,
                    },
                    Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn, HRGN},
                },
                UI::WindowsAndMessaging::{GetWindowRect, IsIconic},
            };
            // Prefer anti-aliased native corners and a system shadow. A window
            // region would disable this effect, so use it only on older systems.
            if !self.use_region {
                if self.square == Some(square) {
                    return;
                }
                let mode = if square {
                    DWMWCP_DONOTROUND
                } else {
                    DWMWCP_ROUND
                };
                let result = unsafe {
                    DwmSetWindowAttribute(
                        hwnd,
                        DWMWA_WINDOW_CORNER_PREFERENCE,
                        std::ptr::from_ref(&mode).cast(),
                        std::mem::size_of_val(&mode) as u32,
                    )
                };
                if result.is_ok() {
                    self.square = Some(square);
                    return;
                }
                self.use_region = true;
            }
            unsafe {
                if square {
                    if self.region.is_some() && SetWindowRgn(hwnd, HRGN::default(), true) != 0 {
                        self.region = None
                    }
                    return;
                }
                let mut bounds = RECT::default();
                if IsIconic(hwnd).as_bool() || GetWindowRect(hwnd, &mut bounds).is_err() {
                    return;
                }
                let (w, h) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
                let radius = ((if compact { 10. } else { 12. }) * scale).round() as i32;
                if w <= 0 || h <= 0 || self.region == Some((w, h, radius)) {
                    return;
                }
                let shape = CreateRoundRectRgn(0, 0, w + 1, h + 1, radius * 2, radius * 2);
                if !shape.is_invalid() {
                    if SetWindowRgn(hwnd, shape, true) != 0 {
                        // Windows now owns the HRGN.
                        self.region = Some((w, h, radius));
                    } else {
                        let _ = DeleteObject(shape);
                    }
                }
            }
        }
    }

    fn window(hwnd: isize) -> HWND {
        HWND(hwnd as *mut core::ffi::c_void)
    }

    fn wide_copy<const N: usize>(target: &mut [u16; N], text: &str) {
        target.fill(0);
        let mut index = 0;
        for character in text.chars().filter(|c| *c != '\0') {
            let mut pair = [0; 2];
            let units = character.encode_utf16(&mut pair);
            if index + units.len() >= N {
                break;
            }
            target[index..index + units.len()].copy_from_slice(units);
            index += units.len();
        }
    }

    fn thumbnail_action(wparam: WPARAM) -> Option<Action> {
        if (wparam.0 >> 16) & 0xffff != THBN_CLICKED {
            return None;
        }
        match (wparam.0 & 0xffff) as u32 {
            PREVIOUS_ID => Some(Action::Previous),
            TOGGLE_ID => Some(Action::Toggle),
            NEXT_ID => Some(Action::Next),
            _ => None,
        }
    }

    unsafe extern "system" fn subclass(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _: usize,
        reference: usize,
    ) -> LRESULT {
        let shared = &*(reference as *const Shared);
        if shared.taskbar_message != 0 && message == shared.taskbar_message {
            shared.taskbar_created.store(true, Ordering::Relaxed);
        } else if matches!(
            message,
            WM_SETTINGCHANGE
                | WM_THEMECHANGED
                | WM_SYSCOLORCHANGE
                | WM_DPICHANGED
                | WM_DISPLAYCHANGE
        ) {
            shared.shell_theme_changed.store(true, Ordering::Relaxed);
        } else if shared.explorer_message != 0 && message == shared.explorer_message {
            shared.tray_created.store(true, Ordering::Relaxed);
        } else if message == windows::Win32::UI::WindowsAndMessaging::WM_CLOSE
            || message == WAKE_MESSAGE
        {
            use windows::Win32::Graphics::Gdi::InvalidateRect;
            use windows::Win32::UI::WindowsAndMessaging::{
                IsIconic, ShowWindow, SW_RESTORE, SW_SHOW,
            };
            let action = if message == WAKE_MESSAGE {
                Action::Show
            } else {
                Action::Quit
            };
            shared.push(action);
            // This runs in our own window procedure. A hidden viewport can
            // stop receiving redraws, so restore it before waiting on egui.
            let _ = ShowWindow(
                hwnd,
                if IsIconic(hwnd).as_bool() {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
            if message == WAKE_MESSAGE {
                let _ = SetForegroundWindow(hwnd);
            }
            let _ = InvalidateRect(hwnd, None, false);
            return LRESULT(0);
        } else if message == TRAY_MESSAGE {
            match (lparam.0 as u32) & 0xffff {
                NIN_SELECT | NIN_KEYSELECT | WM_LBUTTONDBLCLK => shared.push(Action::Show),
                WM_CONTEXTMENU | WM_RBUTTONUP => tray_menu(hwnd, shared),
                _ => {}
            }
            return LRESULT(0);
        } else if message == WM_COMMAND {
            if let Some(action) = thumbnail_action(wparam) {
                shared.push(action);
                return LRESULT(0);
            }
        } else if message == WM_APPCOMMAND {
            let command = ((lparam.0 as usize >> 16) & 0x0fff) as u32;
            let playing = shared.playing.load(Ordering::Relaxed);
            let action = match command {
                11 => Some(Action::Next),
                12 => Some(Action::Previous),
                14 => Some(Action::Toggle),
                13 => Some(Action::Stop),
                47 if playing => Some(Action::Toggle),
                46 if !playing => Some(Action::Toggle),
                _ => None,
            };
            if let Some(action) = action {
                shared.push(action);
                return LRESULT(1);
            }
        } else if message == WM_NCDESTROY {
            let data = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: TRAY_ID,
                ..Default::default()
            };
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
            let _ = RemoveWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID);
            shared.hwnd.store(0, Ordering::Relaxed);
        }
        DefSubclassProc(hwnd, message, wparam, lparam)
    }

    unsafe fn tray_menu(hwnd: HWND, shared: &Shared) {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let _ = AppendMenuW(menu, MF_STRING, SHOW_ID, w!("打开声屿音乐"));
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            TOGGLE_ID as usize,
            if shared.playing.load(Ordering::Relaxed) {
                w!("暂停")
            } else {
                w!("播放")
            },
        );
        let _ = AppendMenuW(menu, MF_STRING, PREVIOUS_ID as usize, w!("上一首"));
        let _ = AppendMenuW(menu, MF_STRING, NEXT_ID as usize, w!("下一首"));
        let _ = AppendMenuW(menu, MF_STRING, MINI_ID, w!("迷你播放器"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, QUIT_ID, w!("退出"));
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        let _ = SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            None,
        )
        .0 as usize;
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        let action = match command {
            SHOW_ID => Some(Action::Show),
            QUIT_ID => Some(Action::Quit),
            MINI_ID => Some(Action::Mini),
            n if n == TOGGLE_ID as usize => Some(Action::Toggle),
            n if n == PREVIOUS_ID as usize => Some(Action::Previous),
            n if n == NEXT_ID as usize => Some(Action::Next),
            _ => None,
        };
        if let Some(action) = action {
            shared.push(action);
        }
    }

    unsafe fn media_controls(
        hwnd: isize,
        shared: &Arc<Shared>,
    ) -> (
        Option<SystemMediaTransportControls>,
        Option<EventRegistrationToken>,
    ) {
        if hwnd == 0 {
            return (None, None);
        }
        let result = windows::core::factory::<
            SystemMediaTransportControls,
            ISystemMediaTransportControlsInterop,
        >()
        .and_then(|factory| factory.GetForWindow::<_, SystemMediaTransportControls>(window(hwnd)));
        let Ok(controls) = result else {
            return (None, None);
        };
        let _ = controls.SetIsPlayEnabled(true);
        let _ = controls.SetIsPauseEnabled(true);
        let _ = controls.SetIsNextEnabled(true);
        let _ = controls.SetIsPreviousEnabled(true);
        let _ = controls.SetIsStopEnabled(true);
        let _ = controls.SetIsEnabled(true);
        let state = Arc::clone(shared);
        let token = controls
            .ButtonPressed(&TypedEventHandler::new(
                move |_, args: &Option<SystemMediaTransportControlsButtonPressedEventArgs>| {
                    if let Some(args) = args {
                        if let Ok(button) = args.Button() {
                            let playing = state.playing.load(Ordering::Relaxed);
                            let action = match button {
                                SystemMediaTransportControlsButton::Stop => Some(Action::Stop),
                                SystemMediaTransportControlsButton::Next => Some(Action::Next),
                                SystemMediaTransportControlsButton::Previous => {
                                    Some(Action::Previous)
                                }
                                SystemMediaTransportControlsButton::Play if !playing => {
                                    Some(Action::Toggle)
                                }
                                SystemMediaTransportControlsButton::Pause if playing => {
                                    Some(Action::Toggle)
                                }
                                _ => None,
                            };
                            if let Some(action) = action {
                                state.push(action);
                            }
                        }
                    }
                    Ok(())
                },
            ))
            .ok();
        (Some(controls), token)
    }

    unsafe fn app_icon() -> Option<HICON> {
        let bytes = include_bytes!("../resources/icon.ico");
        if bytes.len() < 22 || bytes[2..4] != [1, 0] {
            return None;
        }
        let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
        let mut best = None;
        for i in 0..count {
            let start = 6 + i * 16;
            let Some(entry) = bytes.get(start..start + 16) else {
                break;
            };
            let width = if entry[0] == 0 { 256 } else { entry[0] as i32 };
            let len = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
            let offset = u32::from_le_bytes(entry[12..16].try_into().ok()?) as usize;
            if let Some(data) = offset
                .checked_add(len)
                .and_then(|end| bytes.get(offset..end))
            {
                let score = (width - 32).abs();
                if best.as_ref().is_none_or(|(previous, _)| score < *previous) {
                    best = Some((score, data));
                }
            }
        }
        let (_, data) = best?;
        CreateIconFromResourceEx(data, true, 0x0003_0000, 32, 32, LR_DEFAULTCOLOR).ok()
    }

    #[test]
    fn toolbar_tracks_playback_and_accepts_only_thumbnail_commands() {
        // No application window or media session is attached to this instance.
        let mut desktop = Desktop::new(0);
        let icons = desktop.button_icons.handles;
        for playing in [false, true] {
            desktop.playing = Some(playing);
            let buttons = desktop.buttons(false);
            for (button, action, icon) in [
                (buttons[0], Action::Previous, icons[0]),
                (
                    buttons[1],
                    Action::Toggle,
                    icons[if playing { 2 } else { 1 }],
                ),
                (buttons[2], Action::Next, icons[3]),
            ] {
                let id = button.iId as usize;
                let handle = button.hIcon;
                assert!(!handle.0.is_null());
                assert_eq!(handle, icon);
                assert_eq!(thumbnail_action(WPARAM(0x1800_0000 | id)), Some(action));
                assert_eq!(thumbnail_action(WPARAM(id)), None);
            }
            let tip = buttons[1].szTip;
            let text = String::from_utf16_lossy(&tip);
            assert_eq!(
                text.trim_end_matches('\0'),
                if playing { "暂停" } else { "播放" }
            );
        }
        assert_eq!(thumbnail_action(WPARAM(0x1800_ffff)), None);
    }
}
