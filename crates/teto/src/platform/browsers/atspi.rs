//! The accessibility interface of free desktops (AT-SPI, on its own D-Bus bus), under X11 as under
//! Wayland: [`Tree`] for Linux and FreeBSD.
//!
//! Programs only build it if the desktop says it serves: [`Desk::connect`] says so, as a screen
//! reader would. A browser already running may only see it at its next start.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash as _, Hasher as _};
use std::time::{Duration, Instant};

use zbus::blocking::{Connection, connection, fdo};
use zbus::names::BusName;
use zbus::zvariant::{DynamicType, OwnedObjectPath, OwnedValue, Type, Value};

use super::tree::{self, Kind, Shown, Tree};
use super::{BrowserWindow, OrderError};

/// What holds the interface, on the session bus.
const LAUNCHER: &str = "org.a11y.Bus";
const LAUNCHER_PATH: &str = "/org/a11y/bus";
const STATUS: &str = "org.a11y.Status";
/// What knows the programs, on the interface's bus.
const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const NULL: &str = "/org/a11y/atspi/null";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const ACTION: &str = "org.a11y.atspi.Action";
const COMPONENT: &str = "org.a11y.atspi.Component";
const DOCUMENT: &str = "org.a11y.atspi.Document";
const EDITABLE: &str = "org.a11y.atspi.EditableText";
const TEXT: &str = "org.a11y.atspi.Text";
/// Time given to a program to answer a question.
const ANSWER: Duration = Duration::from_millis(500);
/// Pause before asking a browser again to describe its pages.
const WAKE_EVERY: Duration = Duration::from_secs(15);
/// Children read per element, at most.
const MAX_CHILDREN: usize = 500;

/// The ranks of the states in the two numbers that name them.
const ACTIVE: u32 = 1;
const EDITS: u32 = 7;
const SHOWING: u32 = 25;

/// An element: the program it belongs to, and its path.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Node {
    program: String,
    path: OwnedObjectPath,
}

impl Node {
    /// The number that designates a window from one reading to the next, and from one thread to
    /// another.
    fn handle(&self) -> isize {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        (hasher.finish() >> 2) as isize | 1
    }
}

/// A connection to the interface's bus.
pub(super) struct Desk {
    bus: Connection,
}

impl Desk {
    /// `None` when the desktop does not have this interface.
    pub(super) fn connect(session: &Connection) -> Option<Self> {
        let failed = |error: &zbus::Error| log::debug!("teto: no accessibility bus ({error})");
        let on: Option<bool> = session
            .call_method(
                Some(LAUNCHER),
                LAUNCHER_PATH,
                Some(PROPERTIES),
                "Get",
                &(STATUS, "IsEnabled"),
            )
            .ok()
            .and_then(|answer| answer.body().deserialize::<OwnedValue>().ok())
            .and_then(|value| bool::try_from(value).ok());
        if on != Some(true) {
            log::info!("teto: accessibility is asked for, so that browsers say what they show");
            let _ = session
                .call_method(
                    Some(LAUNCHER),
                    LAUNCHER_PATH,
                    Some(PROPERTIES),
                    "Set",
                    &(STATUS, "IsEnabled", Value::from(true)),
                )
                .inspect_err(failed);
        }
        let address: String = session
            .call_method(
                Some(LAUNCHER),
                LAUNCHER_PATH,
                Some(LAUNCHER),
                "GetAddress",
                &(),
            )
            .inspect_err(failed)
            .ok()?
            .body()
            .deserialize()
            .ok()?;
        let bus = connection::Builder::address(address.as_str())
            .and_then(|builder| builder.method_timeout(ANSWER).build())
            .inspect_err(failed)
            .ok()?;
        Some(Self { bus })
    }

    fn ask<Body, Answer>(
        &self,
        node: &Node,
        interface: &str,
        method: &str,
        body: &Body,
    ) -> Option<Answer>
    where
        Body: serde::Serialize + DynamicType,
        Answer: for<'a> serde::Deserialize<'a> + Type,
    {
        let answer = self
            .bus
            .call_method(
                Some(node.program.as_str()),
                &node.path,
                Some(interface),
                method,
                body,
            )
            .ok()?;
        answer.body().deserialize().ok()
    }

    fn property(&self, node: &Node, interface: &str, name: &str) -> Option<OwnedValue> {
        self.ask(node, PROPERTIES, "Get", &(interface, name))
    }

    fn state(&self, node: &Node) -> u64 {
        let words: Vec<u32> = self
            .ask(node, ACCESSIBLE, "GetState", &())
            .unwrap_or_default();
        let word = |at: usize| u64::from(words.get(at).copied().unwrap_or(0));
        word(0) | word(1) << 32
    }

    fn is(&self, node: &Node, state: u32) -> bool {
        self.state(node) >> state & 1 == 1
    }

    /// The programs that describe themselves, with their process when the bus says it.
    fn programs(&self) -> Option<Vec<(Node, Option<u32>)>> {
        let registry = Node {
            program: REGISTRY.to_owned(),
            path: OwnedObjectPath::try_from(ROOT).ok()?,
        };
        let found: Vec<(String, OwnedObjectPath)> =
            self.ask(&registry, ACCESSIBLE, "GetChildren", &())?;
        let bus = fdo::DBusProxy::new(&self.bus).ok()?;
        let found = found.into_iter().map(|(program, path)| {
            let process = BusName::try_from(program.as_str())
                .ok()
                .and_then(|name| bus.get_connection_unix_process_id(name).ok());
            (Node { program, path }, process)
        });
        Some(found.collect())
    }

    fn windows(&self, program: &Node) -> Vec<Node> {
        let mut windows = self.children(program);
        windows.retain(|node| self.kind(node) == Kind::Window);
        windows
    }

    /// The window designated by a number given by [`Windows::read`].
    fn window(&self, handle: isize) -> Result<Node, OrderError> {
        let programs = self.programs().ok_or(OrderError::NotConnected)?;
        programs
            .iter()
            .flat_map(|(program, _)| self.children(program))
            .find(|window| window.handle() == handle)
            .ok_or(OrderError::Gone)
    }

    /// Requests the attributes of what a window contains: some browsers only describe their pages
    /// to whoever asks for it.
    fn wake(&self, window: &Node) {
        let mut nodes = vec![window.clone()];
        for _ in 0..6 {
            nodes = nodes
                .iter()
                .flat_map(|node| self.children(node))
                .take(60)
                .collect();
            for node in &nodes {
                let _: Option<HashMap<String, String>> =
                    self.ask(node, ACCESSIBLE, "GetAttributes", &());
            }
        }
    }

    pub(super) fn go(&self, window: isize, from: &str, to: &str) -> Result<(), OrderError> {
        tree::go(self, &self.window(window)?, from, to)
    }
}

impl Tree for Desk {
    type Node = Node;

    fn children(&self, node: &Node) -> Vec<Node> {
        let found: Vec<(String, OwnedObjectPath)> = self
            .ask(node, ACCESSIBLE, "GetChildren", &())
            .unwrap_or_default();
        found
            .into_iter()
            .filter(|(_, path)| path.as_str() != NULL)
            .take(MAX_CHILDREN)
            .map(|(program, path)| Node { program, path })
            .collect()
    }

    /// The numbers are those of `AtspiRole`.
    fn kind(&self, node: &Node) -> Kind {
        let role: u32 = self.ask(node, ACCESSIBLE, "GetRole", &()).unwrap_or(0);
        match role {
            // Dialog, frame and window.
            16 | 23 | 69 => Kind::Window,
            82 | 95 => Kind::Document,
            // An address bar is sometimes a list where one writes.
            11 if self.is(node, EDITS) => Kind::Field,
            79 => Kind::Field,
            61 if self.is(node, EDITS) => Kind::Field,
            // A list row, a menu row.
            32 | 35 => Kind::Row,
            _ => Kind::Other,
        }
    }

    fn name(&self, node: &Node) -> String {
        self.property(node, ACCESSIBLE, "Name")
            .and_then(|name| String::try_from(name).ok())
            .unwrap_or_default()
    }

    fn text(&self, node: &Node) -> Option<String> {
        self.ask(node, TEXT, "GetText", &(0i32, -1i32))
            .filter(|text: &String| !text.is_empty())
    }

    fn address(&self, node: &Node) -> Option<String> {
        // Each browser family has its own word.
        ["DocURL", "URI"].iter().find_map(|name| {
            self.ask(node, DOCUMENT, "GetAttributeValue", name)
                .filter(|address: &String| !address.is_empty())
        })
    }

    fn is_showing(&self, node: &Node) -> bool {
        self.is(node, SHOWING)
    }

    fn write(&self, node: &Node, text: &str) -> bool {
        self.ask(node, EDITABLE, "SetTextContents", &text)
            .unwrap_or(false)
    }

    fn press(&self, node: &Node) -> bool {
        self.ask(node, ACTION, "DoAction", &0i32).unwrap_or(false)
    }

    fn focus(&self, node: &Node) {
        let _: Option<bool> = self.ask(node, COMPONENT, "GrabFocus", &());
    }

    fn around(&self, window: &Node) -> Vec<Node> {
        let program = OwnedObjectPath::try_from(ROOT).map(|path| Node {
            program: window.program.clone(),
            path,
        });
        let others = program.map(|program| self.children(&program));
        let others = others.unwrap_or_default().into_iter();
        std::iter::once(window.clone())
            .chain(others.filter(|other| other != window))
            .collect()
    }
}

/// The browser windows, from one reading to the next.
pub(super) struct Windows {
    desk: Desk,
    /// What each window showed: searching for everything each time would be slow.
    known: HashMap<Node, Shown<Node>>,
    woken: HashMap<Node, Instant>,
    /// The browser of each process.
    pub processes: HashMap<u32, String>,
}

impl Windows {
    pub(super) fn new(desk: Desk) -> Self {
        Self {
            desk,
            known: HashMap::new(),
            woken: HashMap::new(),
            processes: HashMap::new(),
        }
    }

    /// The windows of the programs that `browser` recognizes, from their process and their name,
    /// the front one first. `None` when the bus has gone.
    pub(super) fn read(
        &mut self,
        browser: impl Fn(Option<u32>, &str) -> Option<String>,
    ) -> Option<Vec<BrowserWindow>> {
        let programs = self.desk.programs()?;
        let mut found = Vec::new();
        let mut alive = HashSet::new();
        self.processes.clear();
        for (program, process) in programs {
            let Some(browser) = browser(process, &self.desk.name(&program)) else {
                continue;
            };
            if let Some(process) = process {
                self.processes.insert(process, browser.clone());
            }
            for window in self.desk.windows(&program) {
                alive.insert(window.clone());
                let Some(shown) = self.look(&window) else {
                    continue;
                };
                let front = self.desk.is(&window, ACTIVE);
                let window = BrowserWindow {
                    title: super::without_browser_name(&shown.title, &browser),
                    address: Some(shown.address),
                    browser: browser.clone(),
                    audible: None,
                    handle: Some(window.handle()),
                };
                found.push((!front, window));
            }
        }
        self.known.retain(|window, _| alive.contains(window));
        self.woken.retain(|window, _| alive.contains(window));
        found.sort_by_key(|(behind, _)| *behind);
        Some(found.into_iter().map(|(_, window)| window).collect())
    }

    fn look(&mut self, window: &Node) -> Option<Shown<Node>> {
        let desk = &self.desk;
        if let Some(known) = self.known.get_mut(window)
            && let Some(page) = known.page.clone().filter(|page| desk.is_showing(page))
            && let Some(address) = desk.address(&page)
        {
            known.address = address;
            known.title = desk.name(&page);
            return Some(known.clone());
        }
        let shown = tree::shown(desk, window);
        let silent = shown.as_ref().is_none_or(|shown| shown.page.is_none());
        let woken = self.woken.get(window);
        if silent && woken.is_none_or(|at| at.elapsed() >= WAKE_EVERY) {
            log::debug!("teto: a browser window says nothing of its page yet");
            self.desk.wake(window);
            self.woken.insert(window.clone(), Instant::now());
        }
        match &shown {
            Some(shown) => self.known.insert(window.clone(), shown.clone()),
            None => self.known.remove(window),
        };
        shown
    }
}
