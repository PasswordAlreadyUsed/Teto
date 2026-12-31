//! Reads browsers on Windows: Win32 for the windows, UI Automation for the address bar, the audio
//! mixer for the sound being emitted, and the system's media sessions for the video currently
//! playing.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, ScreenToClient,
};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2,
    IMMDeviceEnumerator, MMDeviceEnumerator, eRender,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_VALUE_TYPE, RegCloseKey,
    RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement,
    IUIAutomationInvokePattern, IUIAutomationSelectionItemPattern, IUIAutomationTreeWalker,
    IUIAutomationValuePattern, TreeScope_Descendants, UIA_ButtonControlTypeId, UIA_CONTROLTYPE_ID,
    UIA_ComboBoxControlTypeId, UIA_ControlTypePropertyId, UIA_DocumentControlTypeId,
    UIA_EditControlTypeId, UIA_InvokePatternId, UIA_ListItemControlTypeId,
    UIA_SelectionItemPatternId, UIA_TabItemControlTypeId, UIA_ValuePatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_STYLE, GetClassNameW, GetWindowLongW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_KEYDOWN, WM_KEYUP,
    WM_MBUTTONDOWN, WM_MBUTTONUP, WS_CAPTION,
};
use windows::core::{BOOL, BSTR, HSTRING, Interface as _, PCWSTR, PWSTR};

use super::{
    BrowserScan, BrowserWindow, MediaSession, MediaState, Order, OrderError, Reach, ScanError,
    leads_to, without_browser_name,
};
use crate::domain::site::{PageAddress, same_page};
use crate::platform::browser::keep_foreground;
use crate::platform::players::control::carry_out;
use crate::platform::players::system::sessions::{Sessions, is_of};
use crate::platform::players::system::start_com;

/// Time given to a window to answer UI Automation, in milliseconds.
const AUTOMATION_WAIT_MS: u32 = 500;
/// Further attempts to get UI Automation.
const AUTOMATION_TRIES: u32 = 5;
/// Maximum number of interface elements examined to find the address bar.
const MAX_ELEMENTS: usize = 400;
/// Maximum number of elements examined to find an address bar suggestion.
const MAX_ROWS: usize = 1500;
/// Time given to the browser to suggest the address typed in its bar.
const ROW_WAIT: Duration = Duration::from_millis(1200);
/// Time given to a bar that has just taken focus to let itself be typed in.
const WRITE_WAIT: Duration = Duration::from_millis(500);
/// Attempts, since another window passing in front closes the suggestions.
const ROW_TRIES: u32 = 3;
const ROW_PAUSE: Duration = Duration::from_millis(60);
/// Time given to the address bar to come back after full screen.
const BAR_WAIT: Duration = Duration::from_secs(2);
/// Time given to a window to leave full screen without passing in front.
const ESCAPE_WAIT: Duration = Duration::from_millis(500);
const ESCAPE_TRIES: u32 = 2;
/// Time given to a window that has passed in front to listen to the keyboard.
const FRONT_WAIT: Duration = Duration::from_millis(200);
/// Time given to the browser to show the tab it is asked to open.
const OPEN_WAIT: Duration = Duration::from_secs(5);
/// Time given to a window to show what its bar suggests, in milliseconds.
const PAGE_WAIT_MS: u32 = 3000;
/// Pause before rereading the list of declared browsers.
const BROWSERS_AGE: Duration = Duration::from_secs(300);
/// Time during which a browser that has just emitted sound still counts as sounding: a scene can be
/// silent for a while.
const QUIET: Duration = Duration::from_secs(30);
/// Where browsers declare themselves to Windows.
const CLIENTS: &str = r"SOFTWARE\Clients\StartMenuInternet";
/// Window classes of the two engine families, for an undeclared browser.
const ENGINE_CLASSES: [&str; 2] = ["Chrome_WidgetWin_1", "MozillaWindowClass"];

/// A declared browser: its name, under its executable.
type Browsers = HashMap<PathBuf, String>;

/// The Windows player. Its COM objects do not leave the thread that created them.
pub(super) struct Reader {
    automation: Option<(IUIAutomation, IUIAutomationTreeWalker)>,
    sessions: Sessions,
    browsers: Browsers,
    /// The identifier that some browsers give themselves, under their executable.
    numbers: Browsers,
    browsers_read: Option<Instant>,
    bars: HashMap<isize, Bar>,
    /// When each program was last heard from.
    heard: HashMap<PathBuf, Instant>,
}

/// What is kept of a window between two readings.
struct Bar {
    /// The address bar, so that it does not have to be searched for each time.
    element: Option<IUIAutomationElement>,
    /// The last address read and the title the window had at that time. A minimized browser may
    /// hide its bar: as long as the title has not changed, the page has not changed either.
    address: String,
    title: String,
}

impl Reader {
    pub(super) fn new() -> Self {
        start_com();
        let automation = automation()
            .inspect_err(|error| log::warn!("teto: UI Automation is unavailable ({error})"))
            .ok();
        Self {
            automation,
            sessions: Sessions::default(),
            browsers: Browsers::new(),
            numbers: Browsers::new(),
            browsers_read: None,
            bars: HashMap::new(),
            heard: HashMap::new(),
        }
    }

    pub(super) fn read(&mut self) -> Result<BrowserScan, ScanError> {
        if self
            .browsers_read
            .is_none_or(|at| at.elapsed() >= BROWSERS_AGE)
        {
            self.browsers = declared_browsers();
            self.numbers = taskbar_numbers(&self.browsers);
            self.browsers_read = Some(Instant::now());
        }
        let listening = self
            .listen()
            .inspect_err(|error| log::debug!("teto: the audio mixer cannot be read ({error})"))
            .is_ok();
        let handles = top_windows();
        self.bars
            .retain(|handle, _| handles.iter().any(|window| window.0 as isize == *handle));
        let windows: Vec<BrowserWindow> = handles
            .into_iter()
            .filter_map(|window| self.window(window, listening))
            .collect();
        let media = self.media(&windows).unwrap_or_else(|error| {
            log::debug!("teto: the media sessions cannot be read ({error})");
            Vec::new()
        });
        Ok(BrowserScan {
            windows,
            media,
            reach: Reach::Addresses,
        })
    }

    /// Reads a window if it belongs to a browser.
    fn window(&mut self, window: HWND, listening: bool) -> Option<BrowserWindow> {
        let title = window_text(window).filter(|title| !title.trim().is_empty())?;
        if !is_for_the_test(window) {
            return None;
        }
        let path = window_program(window)?;
        let declared = self.browsers.get(&key(&path)).cloned();
        if declared.is_none() && !ENGINE_CLASSES.contains(&window_class(window).as_str()) {
            return None;
        }
        let address = self.address(window, &title);
        if declared.is_none() && address.is_none() {
            return None;
        }
        let browser = declared.unwrap_or_else(|| {
            path.file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default()
        });
        Some(BrowserWindow {
            title: without_browser_name(&title, &browser),
            address,
            browser,
            // Every process of a browser, the sound one included, has its executable.
            audible: listening.then(|| self.heard.contains_key(&key(&path))),
            handle: Some(window.0 as isize),
        })
    }

    /// The content of the address bar, if it looks like an address.
    fn address(&mut self, window: HWND, title: &str) -> Option<String> {
        let handle = window.0 as isize;
        let known = self.bars.get(&handle).and_then(|bar| bar.element.clone());
        if let Some(element) = known
            && let Some(text) = element_value(&element)
        {
            // A search being typed is not an address.
            PageAddress::parse(&text)?;
            self.remember(handle, element, &text, title);
            return Some(text);
        }
        if let Some((element, text)) = self.find_address(window) {
            self.remember(handle, element, &text, title);
            return Some(text);
        }
        let bar = self.bars.get_mut(&handle)?;
        bar.element = None;
        (bar.title == title).then(|| bar.address.clone())
    }

    fn remember(
        &mut self,
        handle: isize,
        element: IUIAutomationElement,
        address: &str,
        title: &str,
    ) {
        self.bars.insert(
            handle,
            Bar {
                element: Some(element),
                address: address.to_owned(),
                title: title.to_owned(),
            },
        );
    }

    fn find_address(&self, window: HWND) -> Option<(IUIAutomationElement, String)> {
        let (automation, walker) = self.automation.as_ref()?;
        // SAFETY: COM call on an object valid on this thread.
        let root = unsafe { automation.ElementFromHandle(window) }.ok()?;
        find_address(walker, root)
    }

    /// Records the programs that emit sound, and forgets those that have been silent since
    /// [`QUIET`].
    fn listen(&mut self) -> windows::core::Result<()> {
        for program in sounding_processes()?.into_iter().filter_map(process_path) {
            self.heard.insert(key(&program), Instant::now());
        }
        self.heard.retain(|_, at| at.elapsed() < QUIET);
        Ok(())
    }

    /// The media sessions that are playing or paused.
    fn media(&mut self, windows: &[BrowserWindow]) -> windows::core::Result<Vec<MediaSession>> {
        let sessions = self.sessions.list()?.into_iter();
        let found = sessions.filter_map(|published| {
            let reading = published.reading;
            let browser = publisher(&published.app, &self.browsers, &self.numbers, windows);
            Some(MediaSession {
                title: reading.title.unwrap_or_default(),
                address: None,
                state: reading.state?,
                position: reading.position,
                duration: reading.duration,
                told: published.told,
                browser,
                app: published.app,
                can: reading.can,
            })
        });
        Ok(found.collect())
    }
}

/// The browser a session comes from. Two browsers can have a program with the same name: then it is
/// the only one that has a window, and otherwise nothing says so.
fn publisher(
    app: &str,
    browsers: &Browsers,
    numbers: &Browsers,
    windows: &[BrowserWindow],
) -> Option<String> {
    let mut names: Vec<&String> = browsers
        .iter()
        .filter(|(program, _)| {
            publishes(app, program) || numbers.get(*program).is_some_and(|number| number == app)
        })
        .map(|(_, name)| name)
        .collect();
    names.sort();
    names.dedup();
    if names.len() > 1 {
        names.retain(|name| windows.iter().any(|window| window.browser == **name));
    }
    match names[..] {
        [name] => Some(name.clone()),
        _ => None,
    }
}

/// True for any window, except when a development version is launched with `TETO_BROWSER=<process
/// number>`: it then only sees the windows of that process, and a test cannot act on the user's
/// browser.
fn is_for_the_test(window: HWND) -> bool {
    if !cfg!(debug_assertions) {
        return true;
    }
    let only = std::env::var("TETO_BROWSER").ok();
    only.and_then(|only| only.parse::<u32>().ok())
        .is_none_or(|only| owner(window) == only)
}

/// The process a window belongs to.
fn owner(window: HWND) -> u32 {
    let mut process = 0;
    // SAFETY: `process` receives the identifier.
    unsafe { GetWindowThreadProcessId(window, Some(&raw mut process)) };
    process
}

/// True if an application's identifier is that of a browser: its program, or a brand name that
/// contains it (`Marque.Navigateur.Profil`).
fn publishes(app: &str, program: &std::path::Path) -> bool {
    let stem = program.file_stem().map(|stem| stem.to_string_lossy());
    is_of(app, program)
        || stem
            .is_some_and(|stem| stem.len() > 3 && app.to_lowercase().contains(&stem.to_lowercase()))
}

/// What controls the pages, on a thread of its own.
pub(super) struct Controls {
    automation: Option<(IUIAutomation, IUIAutomationTreeWalker)>,
    sessions: Sessions,
}

impl Controls {
    pub(super) fn new() -> Self {
        start_com();
        Self {
            automation: automation()
                .inspect(|(automation, _)| {
                    // A whole page takes longer to read than an address bar.
                    if let Ok(bounded) = automation.cast::<IUIAutomation2>() {
                        // SAFETY: COM call on an object valid on this thread.
                        let _ = unsafe { bounded.SetTransactionTimeout(PAGE_WAIT_MS) };
                    }
                })
                .ok(),
            sessions: Sessions::default(),
        }
    }

    pub(super) fn order(&mut self, app: &str, title: &str, order: Order) -> Result<(), OrderError> {
        carry_out(&mut self.sessions.page(app, title)?, order)
    }

    /// Writes `to` into the address bar and picks the suggestion that leads to it, as a screen
    /// reader would, without a mouse. Some browsers suggest nothing until their bar has focus: it
    /// only takes focus if nothing came without it, and the window that was in front comes back to
    /// the front. When nothing is suggested even so, the address is submitted as if typed on the
    /// keyboard. The bar gets its text back if nothing works. Nothing in the page is touched.
    pub(super) fn go(&mut self, window: isize, from: &str, to: &str) -> Result<(), OrderError> {
        let front = keep_foreground::current();
        let gone = self.change(window, from, to);
        keep_foreground::give_back(front);
        gone
    }

    fn change(&self, window: isize, from: &str, to: &str) -> Result<(), OrderError> {
        let (automation, walker) = self.automation.as_ref().ok_or(OrderError::Unsupported)?;
        let window = HWND(window as *mut _);
        // SAFETY: COM call on an object valid on this thread; a closed window is refused.
        let root = unsafe { automation.ElementFromHandle(window) }.map_err(|_| OrderError::Gone)?;
        // In full screen, there is no bar.
        if is_fullscreen(window) && !leave_fullscreen(automation, &root, window) {
            return Err(OrderError::Refused);
        }
        let (bar, shown) =
            wait_for(BAR_WAIT, || find_address(walker, root.clone())).ok_or(OrderError::NotAble)?;
        // Another tab is in front, or the user is typing.
        if !same_page(&shown, from) {
            return Err(OrderError::Gone);
        }
        for turn in 0..ROW_TRIES {
            if turn > 0 {
                // A bar that already has focus without being typed in, as when a window opens, must
                // lose it to take it back.
                if let Some(page) = page_at(automation, &root, from) {
                    // SAFETY: COM call on an object valid on this thread.
                    let _ = unsafe { page.SetFocus() };
                    std::thread::sleep(FRONT_WAIT);
                }
                // SAFETY: as above.
                let _ = unsafe { bar.SetFocus() };
                let _ = wait_for(ESCAPE_WAIT, || has_keyboard(&bar, window).then_some(()));
            }
            // Some bars only accept typing when they have focus, and a moment after having it.
            let long = if turn > 0 { WRITE_WAIT } else { Duration::ZERO };
            if wait_for(long, || write(&bar, to).ok()).is_none() {
                log::debug!("teto: the address bar cannot be written");
                continue;
            }
            let row = wait_for(ROW_WAIT, || find_row(walker, root.clone(), to));
            if row.is_some_and(|row| invoke(&row)) || turn > 0 && enter(&bar, window, to) {
                return Ok(());
            }
        }
        log::debug!("teto: the address bar leads nowhere");
        let _ = write(&bar, &shown);
        Err(OrderError::Refused)
    }

    /// Asks the browser of this window to open `to`, like a link clicked elsewhere on the computer,
    /// then closes the tab of the `from` page, which the new one replaces.
    pub(super) fn open(&mut self, window: isize, from: &str, to: &str) -> Result<(), OrderError> {
        let (automation, walker) = self.automation.as_ref().ok_or(OrderError::Unsupported)?;
        let window = HWND(window as *mut _);
        // SAFETY: COM call on an object valid on this thread; a closed window is refused.
        let root = unsafe { automation.ElementFromHandle(window) }.map_err(|_| OrderError::Gone)?;
        let shows = |page: &str| {
            let (_, shown) = find_address(walker, root.clone())?;
            same_page(&shown, page).then_some(())
        };
        // Without a bar, as in full screen, nothing says which tab is in front.
        let left = shows(from).and_then(|()| front_tab(walker, &root));
        let program = window_program(window).ok_or(OrderError::Gone)?;
        let mut command = std::process::Command::new(program);
        // A test browser has its own profile, which only it knows.
        #[cfg(debug_assertions)]
        if let Ok(option) = std::env::var("TETO_BROWSER_OPTION") {
            command.arg(option);
        }
        command.arg(to).spawn().map_err(|_| OrderError::Refused)?;
        if wait_for(OPEN_WAIT, || shows(to)).is_none() {
            log::debug!("teto: the new page is in another window");
            return Ok(());
        }
        if !left.is_some_and(|left| close_tab(walker, &left, window)) {
            log::debug!("teto: the tab of the page before stays open");
        }
        Ok(())
    }
}

/// Tries until `find` succeeds, or until the time has passed.
fn wait_for<T>(long: Duration, find: impl Fn() -> Option<T>) -> Option<T> {
    let start = Instant::now();
    loop {
        if let Some(found) = find() {
            return Some(found);
        }
        if start.elapsed() >= long {
            return None;
        }
        std::thread::sleep(ROW_PAUSE);
    }
}

/// Activates an element. False if it does not allow it, or if it no longer exists.
fn invoke(element: &IUIAutomationElement) -> bool {
    // SAFETY: COM calls on an object valid on this thread.
    unsafe {
        element
            .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
            .and_then(|element| element.Invoke())
    }
    .is_ok()
}

/// The elements of one kind, under `root`.
fn all_of(
    automation: &IUIAutomation,
    root: &IUIAutomationElement,
    kind: UIA_CONTROLTYPE_ID,
) -> Vec<IUIAutomationElement> {
    // SAFETY: COM calls on objects valid on this thread.
    unsafe {
        let found = automation
            .CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(kind.0))
            .and_then(|sort| root.FindAll(TreeScope_Descendants, &sort));
        let Ok(found) = found else {
            return Vec::new();
        };
        let count = found.Length().unwrap_or(0);
        (0..count)
            .filter_map(|at| found.GetElement(at).ok())
            .collect()
    }
}

fn name_of(element: &IUIAutomationElement) -> String {
    // SAFETY: COM call on an object valid on this thread.
    unsafe { element.CurrentName() }
        .map(|name| name.to_string())
        .unwrap_or_default()
}

/// The document of the page `address`. During a load, the bar already shows the new address while
/// the old page is still there.
fn page_at(
    automation: &IUIAutomation,
    root: &IUIAutomationElement,
    address: &str,
) -> Option<IUIAutomationElement> {
    all_of(automation, root, UIA_DocumentControlTypeId)
        .into_iter()
        .find(|page| element_value(page).is_some_and(|shown| same_page(&shown, address)))
}

/// The tab that is in front.
fn front_tab(
    walker: &IUIAutomationTreeWalker,
    root: &IUIAutomationElement,
) -> Option<IUIAutomationElement> {
    let is_front = |tab: &IUIAutomationElement| {
        // SAFETY: COM calls on an object valid on this thread.
        unsafe {
            tab.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
                .and_then(|tab| tab.CurrentIsSelected())
        }
        .is_ok_and(|selected| selected.as_bool())
    };
    find_outside_pages(walker, root.clone(), |element, kind| {
        kind == UIA_TabItemControlTypeId && is_front(element)
    })
}

/// Closes a tab. Without a close button, which some browsers only show to the mouse, a middle click
/// closes it.
fn close_tab(walker: &IUIAutomationTreeWalker, tab: &IUIAutomationElement, window: HWND) -> bool {
    let close = find_outside_pages(walker, tab.clone(), |_, kind| {
        kind == UIA_ButtonControlTypeId
    });
    close.is_some_and(|close| invoke(&close)) || click_with_the_wheel(tab, window)
}

/// Sends a middle-button click on an element to this window alone: the user's mouse does not move.
fn click_with_the_wheel(element: &IUIAutomationElement, window: HWND) -> bool {
    const PRESSED: usize = 0x10;

    // SAFETY: COM call on an object valid on this thread.
    let Ok(area) = (unsafe { element.CurrentBoundingRectangle() }) else {
        return false;
    };
    let mut at = POINT {
        x: i32::midpoint(area.left, area.right),
        y: i32::midpoint(area.top, area.bottom),
    };
    // SAFETY: `at` lives for the duration of the call, then messages go to a window; it may have
    // closed.
    unsafe {
        if area.right <= area.left || !ScreenToClient(window, &raw mut at).as_bool() {
            return false;
        }
        let place = LPARAM(((at.y as isize) << 16) | (at.x as isize & 0xFFFF));
        PostMessageW(Some(window), WM_MBUTTONDOWN, WPARAM(PRESSED), place).is_ok()
            && PostMessageW(Some(window), WM_MBUTTONUP, WPARAM(0), place).is_ok()
    }
}

/// True if a window covers its whole screen, without a title bar. Behind another window, a browser
/// sometimes leaves one pixel, so that Windows shows its taskbar.
fn is_fullscreen(window: HWND) -> bool {
    const EDGE: i32 = 2;

    let mut area = RECT::default();
    let mut screen = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    // SAFETY: the structures live longer than the calls.
    unsafe {
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        if GetWindowRect(window, &raw mut area).is_err()
            || !GetMonitorInfoW(monitor, &raw mut screen).as_bool()
            || GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0
        {
            return false;
        }
    }
    let whole = screen.rcMonitor;
    area.left <= whole.left + EDGE
        && area.top <= whole.top + EDGE
        && area.right >= whole.right - EDGE
        && area.bottom >= whole.bottom - EDGE
}

/// Sends Escape to this window alone, and waits for it to leave full screen. Some browsers only
/// listen to the keyboard when they are in front of the others: theirs then comes to the front, and
/// the caller gives its place back to the previous window.
fn leave_fullscreen(automation: &IUIAutomation, root: &IUIAutomationElement, window: HWND) -> bool {
    let escape = |long| {
        send_escape(window);
        let left = wait_for(long, || (!is_fullscreen(window)).then_some(())).is_some();
        log::debug!("teto: Escape was sent, full screen left {left}");
        left
    };
    if escape(ESCAPE_WAIT) {
        return true;
    }
    let page = all_of(automation, root, UIA_DocumentControlTypeId);
    for _ in 0..ESCAPE_TRIES {
        bring_to_front(page.first().unwrap_or(root), window);
        if escape(BAR_WAIT) {
            return true;
        }
    }
    log::debug!("teto: a browser does not leave full screen");
    false
}

/// Gives focus to an element, which brings its window to the front, and waits for it to listen to
/// the keyboard.
fn bring_to_front(element: &IUIAutomationElement, window: HWND) {
    // SAFETY: COM call on an object valid on this thread.
    let _ = unsafe { element.SetFocus() };
    let _ = wait_for(ESCAPE_WAIT, || {
        (keep_foreground::current() == window.0 as usize).then_some(())
    });
    std::thread::sleep(FRONT_WAIT);
}

fn send_escape(window: HWND) {
    const ESCAPE: usize = 0x1B;

    // SAFETY: messages to a window; it may have closed.
    unsafe {
        let down = LPARAM(0x0001_0001);
        let _ = PostMessageW(Some(window), WM_KEYDOWN, WPARAM(ESCAPE), down);
        let _ = PostMessageW(Some(window), WM_KEYUP, WPARAM(ESCAPE), LPARAM(0xC001_0001));
    }
}

/// True if what is typed goes to this element of this window.
fn has_keyboard(element: &IUIAutomationElement, window: HWND) -> bool {
    // SAFETY: COM call on an object valid on this thread.
    let focused = unsafe { element.CurrentHasKeyboardFocus() };
    keep_foreground::current() == window.0 as usize && focused.is_ok_and(|it| it.as_bool())
}

/// Validates the address `to` typed into the bar, only if the bar has the keyboard and says nothing
/// else. True if it then gave the keyboard back to the page.
fn enter(bar: &IUIAutomationElement, window: HWND, to: &str) -> bool {
    const RETURN: usize = 0x0D;

    if !has_keyboard(bar, window) || element_value(bar).as_deref() != Some(to) {
        return false;
    }
    // SAFETY: messages to a window; it may have closed.
    unsafe {
        let down = LPARAM(0x001C_0001);
        let _ = PostMessageW(Some(window), WM_KEYDOWN, WPARAM(RETURN), down);
        let _ = PostMessageW(Some(window), WM_KEYUP, WPARAM(RETURN), LPARAM(0xC01C_0001));
    }
    wait_for(BAR_WAIT, || (!has_keyboard(bar, window)).then_some(())).is_some()
}

/// Replaces the text of the address bar.
fn write(bar: &IUIAutomationElement, text: &str) -> Result<(), OrderError> {
    // SAFETY: COM calls on an object valid on this thread.
    unsafe {
        bar.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .and_then(|bar| bar.SetValue(&BSTR::from(text)))
    }
    .map_err(|_| OrderError::Refused)
}

/// Looks for the suggestion of the address bar that leads to `to`. Those of a search engine cannot
/// be selected, and are left alone.
fn find_row(
    walker: &IUIAutomationTreeWalker,
    root: IUIAutomationElement,
    to: &str,
) -> Option<IUIAutomationElement> {
    find_outside_pages(walker, root, |element, kind| {
        let can = |pattern| {
            // SAFETY: COM call on an object valid on this thread.
            unsafe { element.GetCurrentPattern(pattern) }.is_ok()
        };
        kind == UIA_ListItemControlTypeId
            && leads_to(&name_of(element), to)
            && can(UIA_InvokePatternId)
            && can(UIA_SelectionItemPatternId)
    })
}

/// Searches breadth-first for an element of the browser itself, never in the page of a site.
fn find_outside_pages(
    walker: &IUIAutomationTreeWalker,
    root: IUIAutomationElement,
    fits: impl Fn(&IUIAutomationElement, UIA_CONTROLTYPE_ID) -> bool,
) -> Option<IUIAutomationElement> {
    let mut queue = VecDeque::from([root]);
    let mut seen = 0;
    while let Some(parent) = queue.pop_front() {
        // SAFETY: COM calls on objects valid on this thread.
        let mut child = unsafe { walker.GetFirstChildElement(&parent) }.ok();
        while let Some(element) = child {
            seen += 1;
            if seen > MAX_ROWS {
                return None;
            }
            // SAFETY: as above.
            let kind = unsafe { element.CurrentControlType() }.unwrap_or_default();
            if fits(&element, kind) {
                return Some(element);
            }
            // SAFETY: as above.
            child = unsafe { walker.GetNextSiblingElement(&element) }.ok();
            if kind != UIA_DocumentControlTypeId || is_browsers_own(&element) {
                queue.push_back(element);
            }
        }
    }
    None
}

/// True for a document that is part of the browser: some draw their suggestions as an internal
/// page, whose address is not that of a site.
fn is_browsers_own(document: &IUIAutomationElement) -> bool {
    element_value(document)
        .is_some_and(|address| address.contains("://") && PageAddress::parse(&address).is_none())
}

/// The processes emitting sound on one of the audio outputs. The thread must have initialized COM.
pub(in crate::platform) fn sounding_processes() -> windows::core::Result<Vec<u32>> {
    let mut sounding = Vec::new();
    // SAFETY: COM calls on objects created and used on this thread.
    unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
        let outputs = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for output in (0..outputs.GetCount()?).filter_map(|at| outputs.Item(at).ok()) {
            // An output unplugged in the meantime does not hide the others.
            let mixer = output
                .Activate::<IAudioSessionManager2>(CLSCTX_INPROC_SERVER, None)
                .and_then(|mixer| mixer.GetSessionEnumerator());
            let Ok(mixer) = mixer else {
                continue;
            };
            for at in 0..mixer.GetCount().unwrap_or(0) {
                let process = mixer
                    .GetSession(at)
                    .ok()
                    .filter(|session| session.GetState() == Ok(AudioSessionStateActive))
                    .filter(|session| {
                        session
                            .cast::<IAudioMeterInformation>()
                            .and_then(|meter| meter.GetPeakValue())
                            .is_ok_and(|peak| peak > 0.)
                    })
                    .and_then(|session| session.cast::<IAudioSessionControl2>().ok())
                    .and_then(|session| session.GetProcessId().ok());
                sounding.extend(process);
            }
        }
    }
    Ok(sounding)
}

pub(in crate::platform) type Timeline = (Option<Duration>, Option<Duration>);

/// Position and duration of a session. The position is only published from time to time: while
/// playing, the time elapsed since then is added.
pub(in crate::platform) fn timeline(
    session: &windows::Media::Control::GlobalSystemMediaTransportControlsSession,
    state: MediaState,
) -> windows::core::Result<Timeline> {
    let line = session.GetTimelineProperties()?;
    let start = line.StartTime()?.Duration;
    let ticks = line.EndTime()?.Duration - start;
    if ticks <= 0 {
        return Ok((None, None));
    }
    let mut position = line.Position()?.Duration - start;
    if state == MediaState::Playing {
        position += ticks_since_told(&line).unwrap_or(0);
    }
    let span = |ticks: i64| Duration::from_nanos(ticks.max(0) as u64 * 100);
    Ok((Some(span(position.min(ticks))), Some(span(ticks))))
}

/// The time elapsed since the page said where it was, in steps of 100 ns. A missing or future date
/// says nothing.
pub(in crate::platform) fn ticks_since_told(
    line: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionTimelineProperties,
) -> Option<i64> {
    /// Gap between the Windows epoch (1601) and the Unix epoch, in steps of 100 ns.
    const UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;

    let updated = line.LastUpdatedTime().ok()?.UniversalTime;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| (since.as_nanos() / 100) as i64);
    let since = now + UNIX_EPOCH_TICKS - updated;
    (updated > UNIX_EPOCH_TICKS && since > 0).then_some(since)
}

/// Windows sometimes refuses the object when two threads ask for it at the same moment: one at a
/// time, and more than once.
fn automation() -> windows::core::Result<(IUIAutomation, IUIAutomationTreeWalker)> {
    static STARTING: Mutex<()> = Mutex::new(());
    let _alone = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut tries = 0;
    loop {
        match new_automation() {
            Err(_) if tries < AUTOMATION_TRIES => tries += 1,
            made => return made,
        }
        std::thread::sleep(ROW_PAUSE);
    }
}

fn new_automation() -> windows::core::Result<(IUIAutomation, IUIAutomationTreeWalker)> {
    // SAFETY: creation of a COM object on an initialized thread.
    unsafe {
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        if let Ok(bounded) = automation.cast::<IUIAutomation2>() {
            bounded.SetConnectionTimeout(AUTOMATION_WAIT_MS)?;
            bounded.SetTransactionTimeout(AUTOMATION_WAIT_MS)?;
        }
        let walker = automation.ControlViewWalker()?;
        Ok((automation, walker))
    }
}

/// Searches breadth-first for the address bar: the first field (an input, or an editable list
/// depending on the browser) whose text is an address. The content of the page is never traversed.
fn find_address(
    walker: &IUIAutomationTreeWalker,
    root: IUIAutomationElement,
) -> Option<(IUIAutomationElement, String)> {
    let mut queue = VecDeque::from([root]);
    let mut seen = 0;
    while let Some(parent) = queue.pop_front() {
        // SAFETY: COM calls on valid objects on this thread.
        let mut child = unsafe { walker.GetFirstChildElement(&parent) }.ok();
        while let Some(element) = child {
            seen += 1;
            if seen > MAX_ELEMENTS {
                return None;
            }
            // SAFETY: as above.
            let kind = unsafe { element.CurrentControlType() }.unwrap_or_default();
            if [UIA_EditControlTypeId, UIA_ComboBoxControlTypeId].contains(&kind)
                && let Some(text) = element_value(&element)
                && PageAddress::parse(&text).is_some()
            {
                return Some((element, text));
            }
            // SAFETY: as above.
            child = unsafe { walker.GetNextSiblingElement(&element) }.ok();
            if kind != UIA_DocumentControlTypeId {
                queue.push_back(element);
            }
        }
    }
    None
}

/// Text of a field; `None` if the element no longer exists or has none.
fn element_value(element: &IUIAutomationElement) -> Option<String> {
    // SAFETY: COM calls on an object valid on this thread.
    unsafe {
        let pattern: IUIAutomationValuePattern =
            element.GetCurrentPatternAs(UIA_ValuePatternId).ok()?;
        Some(pattern.CurrentValue().ok()?.to_string())
    }
}

/// The visible windows of the desktop, foreground first. A window minimized to the taskbar is among
/// them.
pub(in crate::platform) fn top_windows() -> Vec<HWND> {
    unsafe extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector passed to `EnumWindows`, which is synchronous.
        unsafe {
            if IsWindowVisible(window).as_bool() {
                (*(list.0 as *mut Vec<HWND>)).push(window);
            }
        }
        true.into()
    }
    let mut windows: Vec<HWND> = Vec::new();
    // SAFETY: the vector lives longer than the call.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut windows as isize)) };
    windows
}

pub(in crate::platform) fn window_text(window: HWND) -> Option<String> {
    // SAFETY: the buffer size is passed along with it.
    unsafe {
        let length = GetWindowTextLengthW(window);
        let mut buffer = vec![0u16; usize::try_from(length).ok()? + 1];
        let read = GetWindowTextW(window, &mut buffer);
        Some(String::from_utf16_lossy(
            &buffer[..usize::try_from(read).ok()?],
        ))
    }
}

pub(in crate::platform) fn window_class(window: HWND) -> String {
    let mut buffer = [0u16; 256];
    // SAFETY: the buffer size is passed along with it.
    let read = unsafe { GetClassNameW(window, &mut buffer) };
    String::from_utf16_lossy(&buffer[..usize::try_from(read).unwrap_or(0)])
}

/// The executable of the program a window belongs to.
fn window_program(window: HWND) -> Option<PathBuf> {
    process_path(owner(window))
}

pub(in crate::platform) fn process_path(process: u32) -> Option<PathBuf> {
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    // SAFETY: the handle is closed before returning and the buffer is bounded.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let read = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &raw mut length,
        );
        let _ = CloseHandle(handle);
        read.ok()?;
    }
    Some(PathBuf::from(String::from_utf16_lossy(
        &buffer[..length as usize],
    )))
}

/// Windows paths are not case-sensitive.
fn key(path: &std::path::Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase())
}

/// The identifiers that installed browsers have registered for the taskbar, under their folder: a
/// number, which does not say whose it is.
fn taskbar_numbers(browsers: &Browsers) -> Browsers {
    let mut numbers = Browsers::new();
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let Some(vendors) = Key::open(hive, "SOFTWARE") else {
            continue;
        };
        for vendor in vendors.children() {
            let Some(vendor) = Key::open(vendors.0, &vendor) else {
                continue;
            };
            for product in vendor.children() {
                let ids = format!(r"{product}\TaskBarIDs");
                let Some(ids) = Key::open(vendor.0, &ids) else {
                    continue;
                };
                for program in browsers.keys() {
                    let folder = program.parent().map(|folder| folder.to_string_lossy());
                    if let Some(id) = folder.and_then(|folder| ids.named(&folder)) {
                        numbers.insert(program.clone(), id);
                    }
                }
            }
        }
    }
    numbers
}

/// The installed browsers, as they declared themselves to Windows, for the user or for the machine.
fn declared_browsers() -> Browsers {
    let mut browsers = Browsers::new();
    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        let Some(clients) = Key::open(hive, CLIENTS) else {
            continue;
        };
        for client in clients.children() {
            let name = Key::open(clients.0, &client).and_then(|key| key.value());
            let command = Key::open(clients.0, &format!(r"{client}\shell\open\command"))
                .and_then(|key| key.value());
            if let (Some(name), Some(command)) = (name, command) {
                let path = executable(&command);
                browsers.insert(key(std::path::Path::new(path)), name);
            }
        }
    }
    browsers
}

/// The executable of the browser that declares itself under this name, if it is there.
pub(super) fn program_of(browser: &str) -> Option<PathBuf> {
    declared_browsers()
        .into_iter()
        .find(|(_, name)| name == browser)
        .map(|(program, _)| program)
        .filter(|program| program.is_file())
}

/// The executable of a command line, in quotes or not.
fn executable(command: &str) -> &str {
    let command = command.trim();
    match command.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next().unwrap_or(quoted),
        None => command,
    }
}

/// A registry key opened for reading, closed together with the object.
struct Key(HKEY);

impl Key {
    fn open(parent: HKEY, path: &str) -> Option<Self> {
        let mut key = HKEY::default();
        // SAFETY: `path` lives for the duration of the call and `key` receives the handle.
        unsafe { RegOpenKeyExW(parent, &HSTRING::from(path), None, KEY_READ, &raw mut key).ok() }
            .ok()?;
        Some(Self(key))
    }

    fn children(&self) -> Vec<String> {
        let mut names = Vec::new();
        loop {
            let mut buffer = [0u16; 256];
            let mut length = buffer.len() as u32;
            // SAFETY: the buffer is passed with its size.
            let read = unsafe {
                RegEnumKeyExW(
                    self.0,
                    names.len() as u32,
                    Some(PWSTR(buffer.as_mut_ptr())),
                    &raw mut length,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if read.is_err() {
                return names;
            }
            names.push(String::from_utf16_lossy(&buffer[..length as usize]));
        }
    }

    /// The default value, if it is a text.
    fn value(&self) -> Option<String> {
        self.text(PCWSTR::null())
    }

    /// The value of this name, if it is a text.
    fn named(&self, name: &str) -> Option<String> {
        let name = HSTRING::from(name);
        self.text(PCWSTR(name.as_ptr()))
    }

    fn text(&self, name: PCWSTR) -> Option<String> {
        let mut buffer = [0u16; 2048];
        let mut bytes = size_of_val(&buffer) as u32;
        let mut kind = REG_VALUE_TYPE::default();
        // SAFETY: the buffer is passed with its size in bytes.
        unsafe {
            RegQueryValueExW(
                self.0,
                name,
                None,
                Some(&raw mut kind),
                Some(buffer.as_mut_ptr().cast()),
                Some(&raw mut bytes),
            )
            .ok()
        }
        .ok()?;
        let units = &buffer[..(bytes as usize / 2).min(buffer.len())];
        let end = units
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(units.len());
        Some(String::from_utf16_lossy(&units[..end])).filter(|text| !text.is_empty())
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by `open` and is closed only here.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_suggestion_leads_to_that_page_and_no_other() {
        let to = "https://example.com/watch/some-show-03/";
        for name in [
            "https://example.com/watch/some-show-03/",
            "example.com/watch/some-show-03",
            "http://www.example.com/watch/some-show-03/ — Consulter",
            "Some Show 3 — https://example.com/watch/some-show-03/",
            "Some Show 3 example.com/watch/some-show-03, 2 of 5",
        ] {
            assert!(leads_to(name, to), "{name}");
        }
        for name in [
            "https://example.com/watch/some-show-031",
            "https://example.com/watch/some-show-03/comments",
            "https://example.com/watch/some-show-03?page=2",
            "Some Show 3",
            "",
        ] {
            assert!(!leads_to(name, to), "{name}");
        }
        assert!(same_page("example.com/a/", "https://www.example.com/a"));
        assert!(!same_page("example.com/a", "https://example.com/b"));
    }

    #[test]
    fn a_session_is_given_to_the_browser_that_names_it() {
        let program = std::path::Path::new(r"C:\Programs\browser\Browser.exe");
        for app in [
            "Browser",
            "browser.exe",
            "Company.BrowserStable.x7",
            "Browser.Profile1",
        ] {
            assert!(publishes(app, program), "{app}");
        }
        for app in ["", "308046B0AF4A39CB", "Other"] {
            assert!(!publishes(app, program), "{app}");
        }
    }

    #[test]
    fn automation_starts_on_several_threads_at_once() {
        for _ in 0..20 {
            let start = || {
                std::thread::spawn(|| {
                    start_com();
                    automation().map(|_| ())
                })
            };
            let started: Vec<_> = (0..4).map(|_| start()).collect();
            for started in started {
                assert_eq!(started.join().expect("no panic"), Ok(()));
            }
        }
    }

    #[test]
    fn two_browsers_with_one_program_name_are_told_apart_by_their_windows() {
        let browsers = Browsers::from([
            (PathBuf::from(r"c:\one\chrome.exe"), "One".to_owned()),
            (PathBuf::from(r"c:\two\chrome.exe"), "Two".to_owned()),
            (PathBuf::from(r"c:\fox\fox.exe"), "Fox".to_owned()),
        ]);
        let numbers = Browsers::from([(PathBuf::from(r"c:\fox\fox.exe"), "30804".to_owned())]);
        let open = |names: &[&str]| -> Vec<BrowserWindow> {
            let window = |name: &&str| BrowserWindow {
                browser: (*name).to_owned(),
                ..BrowserWindow::default()
            };
            names.iter().map(window).collect()
        };
        let of = |app: &str, names: &[&str]| publisher(app, &browsers, &numbers, &open(names));
        for _ in 0..20 {
            assert_eq!(of("Chrome", &["One"]).as_deref(), Some("One"));
            assert_eq!(
                of("Chrome.Profile2", &["Two", "Fox"]).as_deref(),
                Some("Two")
            );
            assert_eq!(of("Chrome", &["One", "Two"]), None, "nothing says which");
        }
        assert_eq!(of("30804", &[]).as_deref(), Some("Fox"));
        assert_eq!(of("Player", &["One"]), None);
    }

    /// To be run by hand with a page of `TETO_TEST_TITLE` open in a browser. It commands that page
    /// alone, then replaces it with `TETO_TEST_NEXT`.
    #[test]
    #[ignore = "controls a page of the real desktop"]
    fn a_page_of_a_real_browser_obeys_and_is_replaced() {
        use crate::platform::browsers::BrowserScanner;

        let wanted = std::env::var("TETO_TEST_TITLE").expect("TETO_TEST_TITLE");
        let next = std::env::var("TETO_TEST_NEXT").expect("TETO_TEST_NEXT");
        let browser = std::env::var("TETO_TEST_BROWSER").expect("TETO_TEST_BROWSER");
        let scanner = BrowserScanner::new();
        let page = || {
            let scan = scanner.scan().expect("a scan");
            let window = scan
                .windows
                .into_iter()
                .find(|window| window.title.contains(&wanted) && window.browser.contains(&browser))
                .expect("the page");
            // A browser that does not name itself comes after the one that does.
            let own = |media: &&MediaSession| {
                let named = media.browser.as_ref();
                media.title.contains(&wanted) && named.is_none_or(|name| *name == window.browser)
            };
            let media = scan.media.iter().filter(own);
            let media = media.max_by_key(|media| media.browser.is_some()).cloned();
            (window, media)
        };
        let video = || page().1.expect("its video");
        let until = |what: &str, done: &dyn Fn(&MediaSession) -> bool| {
            let start = Instant::now();
            while !done(&video()) {
                assert!(
                    start.elapsed() < Duration::from_secs(8),
                    "{what}: {:?}",
                    video()
                );
                std::thread::sleep(Duration::from_millis(100));
            }
            println!("{what} after {:?}", start.elapsed());
        };
        let at = |to: u64| {
            move |video: &MediaSession| {
                let place = video.position.unwrap_or_default();
                place.abs_diff(Duration::from_secs(to)) < Duration::from_secs(3)
            }
        };
        let start = video();
        println!("{:?} {:?}", start.browser, start.can);
        scanner.order(&start, Order::Pause).expect("pause");
        until("paused", &|video| video.state == MediaState::Paused);
        let to = Order::Seek(Duration::from_secs(300));
        scanner.order(&start, to).expect("seek");
        until("jumped", &at(300));
        scanner.order(&start, Order::Resume).expect("resume");
        until("plays", &|video| video.state == MediaState::Playing);
        let to = Order::Seek(Duration::from_secs(700));
        scanner.order(&start, to).expect("seek");
        until("jumped while it plays", &at(700));

        let other = BrowserWindow {
            address: Some("https://example.com/elsewhere".to_owned()),
            ..page().0
        };
        assert_eq!(scanner.go(&other, &next), Err(OrderError::Gone));
        // What a page of a site is told once it is loaded: see `state::pages`.
        let before = page().0;
        println!("{before:?}");
        let start = Instant::now();
        scanner.go(&before, &next).expect("the next page");
        println!("told in {:?}", start.elapsed());
        while !page()
            .0
            .address
            .is_some_and(|shown| same_page(&shown, &next))
            || page().0.title == before.title
        {
            assert!(start.elapsed() < Duration::from_secs(8), "never came");
            std::thread::sleep(Duration::from_millis(100));
        }
        println!("there after {:?}", start.elapsed());
    }

    #[test]
    fn a_command_line_gives_its_executable() {
        assert_eq!(executable(r#""C:\A b\c.exe" --flag"#), r"C:\A b\c.exe");
        assert_eq!(executable(r"C:\A b\c.exe"), r"C:\A b\c.exe");
    }
}
