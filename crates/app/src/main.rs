#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
#[macro_use]
mod assets;
mod http;
#[cfg(all(windows, target_pointer_width = "64"))]
mod libraries;
mod logging;
mod single;
mod tray;
#[cfg(target_os = "linux")]
mod x11_icon;

use std::process::ExitCode;
use std::sync::Arc;

use gpui::{
    App, AppContext as _, Bounds, Pixels, QuitMode, Size, TitlebarOptions, WindowBounds,
    WindowOptions, px, size,
};
use router::Screen;
use state::Hub;
use ui::ActiveTheme as _;
use ui::ThemeKind;
use views::Root;

const LEAST_SIZE: Size<Pixels> = size(px(480.), px(400.));
const FIRST_SIZE: Size<Pixels> = size(px(920.), px(640.));

fn main() -> ExitCode {
    // This program starts itself once with more rights, for a rule of the firewall and nothing
    // else: not the log, the settings nor a window.
    if let Some(done) = teto_core::platform::firewall::errand(std::env::args().skip(1)) {
        return match done {
            true => ExitCode::SUCCESS,
            false => ExitCode::FAILURE,
        };
    }
    // Asked before the log, which each run turns over: the one that runs keeps writing to it.
    let (wake, mut woken) = tokio::sync::mpsc::unbounded_channel();
    let _claim = match single::claim(wake) {
        single::Instance::First(claim) => claim,
        single::Instance::Running => return ExitCode::SUCCESS,
    };
    logging::init();

    let io = match state::Io::new() {
        Ok(io) => io,
        Err(error) => {
            eprintln!("teto: cannot start runtime: {error:#}");
            return ExitCode::FAILURE;
        }
    };

    let app = gpui_platform::application()
        .with_assets(assets::Assets)
        .with_http_client(Arc::new(http::Client::new()));
    app.on_reopen(show_window);

    app.run(move |cx: &mut App| {
        if let Err(error) = assets::Assets.load_fonts(cx) {
            log::error!("teto: cannot load bundled fonts: {error:#}");
        }

        state::init(cx, io);
        #[cfg(target_os = "windows")]
        state::install_rounded_window_hook(set_corner_preference, cx);
        #[cfg(target_os = "macos")]
        state::install_rounded_window_hook(set_toolbar_style, cx);
        let startup = Hub::global(cx).settings.read(cx).startup().to_owned();
        let start = Screen::from_id(&startup)
            .unwrap_or(Screen::Home)
            .destination();
        router::init(start, cx);
        let (look, overrides, language, pack, stillness, pace, remembered) = {
            let settings = Hub::global(cx).settings.read(cx);
            (
                settings.look(),
                settings.theme_overrides(),
                settings.language().to_owned(),
                settings.icons().to_owned(),
                settings.stillness(),
                settings.pace(),
                settings.system_theme(),
            )
        };
        i18n::set(i18n::resolve(&language));
        icons::set(&pack);
        ui::motion::apply(stillness, pace, cx);
        ui::refresh_primary_paste(cx);
        // linux answers late
        let reported = match cfg!(any(target_os = "linux", target_os = "freebsd")) {
            true => None,
            false => Some(ThemeKind::reported(cx)),
        };
        ThemeKind::assume(reported.unwrap_or(remembered));
        if let Some(reported) = reported.filter(|reported| *reported != remembered) {
            Hub::global(cx)
                .settings
                .clone()
                .update(cx, |settings, cx| settings.set_system_theme(reported, cx));
        }
        ui::Theme::init(look, &overrides, cx);

        let lingers = tray::install(show_window, toggle_window, cx);
        if lingers {
            cx.set_quit_mode(QuitMode::Explicit);
        }
        actions::register(lingers, cx);
        if lingers {
            views::ask_before_closing(cx);
        }
        cx.spawn(async move |cx| {
            while woken.recv().await.is_some() {
                cx.update(show_window);
            }
        })
        .detach();

        open_window(cx);
        cx.activate(true);
    });
    teto_core::together::settle(std::time::Duration::from_secs(5));
    ExitCode::SUCCESS
}

fn show_window(cx: &mut App) {
    match cx.windows().first() {
        Some(window) => {
            window
                .update(cx, |_, window, _| window.activate_window())
                .ok();
        }
        None => {
            open_window(cx);
        }
    }
    cx.activate(true);
}

/// What a tray click does to the main window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WindowAction {
    Show,
    Hide,
}

/// Shows the window when it is hidden, minimized or closed, and hides it when it is visible.
fn toggle_window(cx: &mut App) {
    let visible = cx
        .windows()
        .first()
        .and_then(|window| window.update(cx, |_, window, _| window.is_visible()).ok());
    match window_action(visible) {
        WindowAction::Show => reveal_window(visible, cx),
        WindowAction::Hide => hide_window(cx),
    }
}

/// Brings the window back from the tray. Linux reopens a window that is there but hidden, since a
/// Wayland compositor raises a window only for an activation token the tray never hands over.
fn reveal_window(visible: Option<bool>, cx: &mut App) {
    if cfg!(target_os = "linux") && visible == Some(false) {
        hide_window(cx);
    }
    show_window(cx);
}

/// Linux closes the window into the tray, since a Wayland compositor may not minimize at all.
#[cfg(target_os = "linux")]
fn hide_window(cx: &mut App) {
    actions::hide_to_tray(cx);
}

#[cfg(not(target_os = "linux"))]
fn hide_window(cx: &mut App) {
    if let Some(window) = cx.windows().first() {
        window
            .update(cx, |_, window, _| window.minimize_window())
            .ok();
    }
}

/// Picks the action from whether the window is visible, `None` when there is no window.
fn window_action(visible: Option<bool>) -> WindowAction {
    match visible {
        Some(true) => WindowAction::Hide,
        Some(false) | None => WindowAction::Show,
    }
}

fn open_window(cx: &mut App) {
    let (placement, display_id) = state::window_placement(LEAST_SIZE, cx)
        .map(|(placement, display_id)| (placement, Some(display_id)))
        .unwrap_or_else(|| {
            (
                WindowBounds::Windowed(Bounds::centered(None, FIRST_SIZE, cx)),
                None,
            )
        });

    let settings = Hub::global(cx).settings.read(cx);
    let battery_saver = settings.battery_saver();
    let frame_cap = settings.frame_cap();
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    let decorations = settings.window_decorations();
    #[cfg(target_os = "macos")]
    let traffic_lights = {
        // AppKit places the buttons in screen points before the window takes its zoom.
        let zoom = settings.interface_scale();
        views::traffic_lights(settings, cx.theme().metrics.title_bar, zoom).map(|side| side * zoom)
    };
    #[cfg(not(target_os = "macos"))]
    let traffic_lights = gpui::point(px(9.), px(9.));
    let look = settings.look();
    // A background image covers the window, so it opens opaque to the desktop.
    let backed = settings.background_image().is_some();
    let background = ui::backdrop(look.blur_window, look.transparent && !backed);

    let opening = cx.open_window(
        WindowOptions {
            window_bounds: Some(placement),
            display_id,
            window_background: background,
            titlebar: Some(TitlebarOptions {
                title: Some("Teto".into()),
                appears_transparent: true,
                traffic_light_position: Some(traffic_lights),
            }),
            frame_interval: frame_cap,
            inactive_frame_interval: battery_saver,
            // Low Power Mode and power-saver profiles would otherwise cap every frame at 30 fps.
            low_power_frame_interval: None,
            is_movable: true,
            is_resizable: true,
            app_owns_titlebar_drag: true,
            app_id: Some(assets::app_id().into()),
            window_min_size: Some(LEAST_SIZE),
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            window_decorations: Some(decorations),
            ..Default::default()
        },
        |window, cx| {
            #[cfg(target_os = "linux")]
            x11_icon::install(window);
            window.set_rem_size(cx.theme().font_size);
            window.set_zoom(Hub::global(cx).settings.read(cx).interface_scale(), cx);
            #[cfg(target_os = "windows")]
            set_corner_preference(window, Hub::global(cx).settings.read(cx).window_rounding());
            let _handle = platform_handle(window);
            state::remember_window(window, cx);
            window.on_window_should_close(cx, ui::may_close);
            cx.new(|cx| Root::new(window, cx))
        },
    );
    // gpui opens the window on the app's next turn, and Teto cannot run without it.
    cx.spawn(async move |_| opening.await.expect("failed to open window"))
        .detach();
}

// DWM only offers two rounded presets (no arbitrary radius), so the four `Rounding` choices
// collapse onto them: `Square` turns rounding off, `Subtle` gets the small radius, and
// `Rounded`/`Round` both get the normal one, since DWM has nothing rounder than that.
#[cfg(target_os = "windows")]
fn set_corner_preference(window: &gpui::Window, rounding: ui::Rounding) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::{
        DWM_WINDOW_CORNER_PREFERENCE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
        DWMWCP_ROUND, DWMWCP_ROUNDSMALL, DwmSetWindowAttribute,
    };

    let Ok(RawWindowHandle::Win32(handle)) =
        HasWindowHandle::window_handle(window).map(|handle| handle.as_raw())
    else {
        return;
    };
    let handle = handle.hwnd.get() as *mut std::ffi::c_void;
    let preference: DWM_WINDOW_CORNER_PREFERENCE = match rounding {
        ui::Rounding::Square => DWMWCP_DONOTROUND,
        ui::Rounding::Subtle => DWMWCP_ROUNDSMALL,
        ui::Rounding::Rounded | ui::Rounding::Round => DWMWCP_ROUND,
    };
    unsafe {
        DwmSetWindowAttribute(
            handle,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &preference as *const _ as *const std::ffi::c_void,
            size_of_val(&preference) as u32,
        );
    }
}

/// Sizes the window's corners through the toolbar style, the one control AppKit offers over them.
#[cfg(target_os = "macos")]
fn set_toolbar_style(window: &gpui::Window, rounding: ui::Rounding) {
    use objc2::{MainThreadMarker, MainThreadOnly as _};
    use objc2_app_kit::{NSToolbar, NSView, NSWindowToolbarStyle};
    use objc2_foundation::NSString;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Some(mtm) = MainThreadMarker::new() else {
        return log::warn!("window: toolbar style changed off the main thread");
    };
    let Ok(RawWindowHandle::AppKit(handle)) =
        HasWindowHandle::window_handle(window).map(|handle| handle.as_raw())
    else {
        return;
    };
    // SAFETY: GPUI hands out its live `NSView` for the window, and this runs on the main thread.
    let view: &NSView = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    let Some(native) = view.window() else {
        return;
    };

    let style = match rounding {
        ui::Rounding::Square | ui::Rounding::Subtle => None,
        ui::Rounding::Rounded => Some(NSWindowToolbarStyle::UnifiedCompact),
        ui::Rounding::Round => Some(NSWindowToolbarStyle::Unified),
    };
    match style {
        None => native.setToolbar(None),
        Some(style) => {
            if native.toolbar().is_none() {
                let toolbar = NSToolbar::initWithIdentifier(
                    NSToolbar::alloc(mtm),
                    &NSString::from_str("teto.corners"),
                );
                native.setToolbar(Some(&toolbar));
            }
            native.setToolbarStyle(style);
        }
    }
}

#[cfg(target_os = "windows")]
fn platform_handle(window: &gpui::Window) -> Option<*mut std::ffi::c_void> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(window).ok()?.as_raw()
    else {
        return None;
    };
    let handle = handle.hwnd.get() as *mut std::ffi::c_void;
    hide_system_caption(handle);
    clamp_maximize(handle);
    Some(handle)
}

// DWM draws the caption buttons behind the client area, where an opaque window hides them
// and a transparent or blurred one shows them beside Teto's own.
#[cfg(target_os = "windows")]
fn hide_system_caption(handle: *mut std::ffi::c_void) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetWindowLongPtrW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, WS_SYSMENU,
    };

    unsafe {
        let style = GetWindowLongPtrW(handle, GWL_STYLE);
        if style & WS_SYSMENU as isize == 0 {
            return;
        }
        SetWindowLongPtrW(handle, GWL_STYLE, style & !(WS_SYSMENU as isize));
        SetWindowPos(
            handle,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

#[cfg(target_os = "windows")]
const MAXIMIZE_SUBCLASS: usize = 1;

/// Keeps a maximized window off the taskbar once the system caption is hidden.
#[cfg(target_os = "windows")]
fn clamp_maximize(handle: *mut std::ffi::c_void) {
    use windows_sys::Win32::UI::Shell::SetWindowSubclass;

    unsafe { SetWindowSubclass(handle, Some(work_area), MAXIMIZE_SUBCLASS, 0) };
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn work_area(
    handle: *mut std::ffi::c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
    _subclass: usize,
    _data: usize,
) -> isize {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect,
    };
    use windows_sys::Win32::UI::Shell::DefSubclassProc;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetWindowLongPtrW, IsZoomed, SWP_NOMOVE, SWP_NOSIZE, WINDOWPOS,
        WM_WINDOWPOSCHANGING, WS_CAPTION,
    };

    unsafe {
        if message == WM_WINDOWPOSCHANGING
            && IsZoomed(handle) != 0
            && GetWindowLongPtrW(handle, GWL_STYLE) & WS_CAPTION as isize == WS_CAPTION as isize
        {
            let position = &mut *(lparam as *mut WINDOWPOS);
            let rect = RECT {
                left: position.x,
                top: position.y,
                right: position.x + position.cx,
                bottom: position.y + position.cy,
            };
            let monitor = MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST);
            let mut monitor_info: MONITORINFO = std::mem::zeroed();
            monitor_info.cbSize = size_of::<MONITORINFO>() as u32;
            if position.flags & (SWP_NOMOVE | SWP_NOSIZE) == 0
                && GetMonitorInfoW(monitor, &mut monitor_info) != 0
            {
                let (screen, work) = (monitor_info.rcMonitor, monitor_info.rcWork);
                let covers = rect.left <= screen.left
                    && rect.top <= screen.top
                    && rect.right >= screen.right
                    && rect.bottom >= screen.bottom;
                if covers {
                    position.x += work.left - screen.left;
                    position.y += work.top - screen.top;
                    position.cx -= (screen.right - screen.left) - (work.right - work.left);
                    position.cy -= (screen.bottom - screen.top) - (work.bottom - work.top);
                }
            }
        }
        DefSubclassProc(handle, message, wparam, lparam)
    }
}

#[cfg(not(target_os = "windows"))]
fn platform_handle(_window: &gpui::Window) -> Option<*mut std::ffi::c_void> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_visible_window_is_hidden() {
        assert_eq!(window_action(Some(true)), WindowAction::Hide);
    }

    #[test]
    fn a_minimized_or_closed_window_is_shown() {
        assert_eq!(window_action(Some(false)), WindowAction::Show);
        assert_eq!(window_action(None), WindowAction::Show);
    }
}
