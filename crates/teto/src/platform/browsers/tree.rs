//! A browser seen through its accessibility interface, the one used by screen readers: its windows,
//! the page each one shows, and how to change it.
//!
//! Nothing here talks to the system: [`Tree`] is what it can tell, and the rules can therefore be
//! tested on any computer. `atspi` is the Linux version of it.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::{OrderError, leads_to};
use crate::domain::site::{PageAddress, same_page};

/// Elements examined at most in a window, and the time that may take.
const MAX_NODES: usize = 1500;
const MAX_TIME: Duration = Duration::from_millis(1500);
/// Time left to the browser to propose the typed address.
const ROW_WAIT: Duration = Duration::from_millis(1500);
const ROW_TRIES: u32 = 3;
const PAUSE: Duration = Duration::from_millis(80);
/// What an element is, for what is used here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Window,
    Document,
    /// An input field.
    Field,
    /// A suggestion from the address bar.
    Row,
    Other,
}

/// What an accessibility interface says and does about a browser's elements.
pub(super) trait Tree {
    type Node: Clone + PartialEq;

    fn children(&self, node: &Self::Node) -> Vec<Self::Node>;
    fn kind(&self, node: &Self::Node) -> Kind;
    fn name(&self, node: &Self::Node) -> String;
    /// The text of a field.
    fn text(&self, node: &Self::Node) -> Option<String>;
    /// The address of a document.
    fn address(&self, node: &Self::Node) -> Option<String>;
    /// True if the element is shown on screen, and not in a hidden tab.
    fn is_showing(&self, node: &Self::Node) -> bool;
    fn write(&self, node: &Self::Node, text: &str) -> bool;
    fn press(&self, node: &Self::Node) -> bool;
    fn focus(&self, node: &Self::Node);
    /// This window, then the others of the same program: what a browser proposes sometimes opens in
    /// a separate window.
    fn around(&self, window: &Self::Node) -> Vec<Self::Node>;
    fn wait(&self, long: Duration) {
        std::thread::sleep(long);
    }
}

/// What a window shows.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Shown<Node> {
    pub title: String,
    pub address: String,
    pub page: Option<Node>,
    pub bar: Option<Node>,
}

/// Walks breadth-first what is under `root`, without entering what `enters` refuses. Stops at the
/// first one that `fits` matches.
fn find<T: Tree>(
    tree: &T,
    root: &T::Node,
    enters: impl Fn(&T::Node, Kind) -> bool,
    mut fits: impl FnMut(&T::Node, Kind) -> bool,
) -> Option<T::Node> {
    let start = Instant::now();
    let mut queue = VecDeque::from([root.clone()]);
    let mut seen = 0;
    while let Some(parent) = queue.pop_front() {
        for node in tree.children(&parent) {
            seen += 1;
            if seen > MAX_NODES || start.elapsed() > MAX_TIME {
                return None;
            }
            let kind = tree.kind(&node);
            if fits(&node, kind) {
                return Some(node);
            }
            if enters(&node, kind) {
                queue.push_back(node);
            }
        }
    }
    None
}

/// True if we are still outside the site pages when entering this element. Some browsers draw their
/// suggestions as an internal page, which belongs to them.
fn is_outside<T: Tree>(tree: &T, node: &T::Node, kind: Kind) -> bool {
    kind != Kind::Document
        || tree.address(node).is_some_and(|address| {
            address.contains("://") && PageAddress::parse(&address).is_none()
        })
}

/// The page of a window and its address bar. The address is that of the page; that of the bar is
/// used only if the page says nothing about it.
pub(super) fn shown<T: Tree>(tree: &T, window: &T::Node) -> Option<Shown<T::Node>> {
    let (mut page, mut bar) = (None, None);
    let web = |address: &str| address.contains("://") && PageAddress::parse(address).is_some();
    let not_documents = |_: &T::Node, kind| kind != Kind::Document;
    find(tree, window, not_documents, |node, kind| {
        match kind {
            Kind::Document if page.is_none() && tree.is_showing(node) => {
                let address = tree.address(node).filter(|address| web(address));
                page = address.map(|address| (node.clone(), address));
            }
            Kind::Field if bar.is_none() => {
                let text = tree.text(node);
                let text = text.filter(|text| PageAddress::parse(text).is_some());
                bar = text.map(|text| (node.clone(), text));
            }
            _ => {}
        }
        page.is_some() && bar.is_some()
    });
    let address = page.as_ref().or(bar.as_ref())?.1.clone();
    let page = page.map(|(page, _)| page);
    let title = page.as_ref().map(|page| tree.name(page));
    Some(Shown {
        title: title
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| tree.name(window)),
        address,
        page,
        bar: bar.map(|(bar, _)| bar),
    })
}

/// Tries until `find` finds, or the time has passed.
fn wait_for<T: Tree, Found>(
    tree: &T,
    long: Duration,
    find: impl Fn() -> Option<Found>,
) -> Option<Found> {
    let mut left = long;
    loop {
        if let Some(found) = find() {
            return Some(found);
        }
        left = left.checked_sub(PAUSE)?;
        tree.wait(PAUSE);
    }
}

/// Replaces the `from` page with the `to` page, in the same tab: the address is typed into the bar,
/// then the suggestion leading to it is chosen.
pub(super) fn go<T: Tree>(
    tree: &T,
    window: &T::Node,
    from: &str,
    to: &str,
) -> Result<(), OrderError> {
    let page = shown(tree, window).ok_or(OrderError::Gone)?;
    if !same_page(&page.address, from) {
        return Err(OrderError::Gone);
    }
    let bar = page.bar.ok_or(OrderError::Unsupported)?;
    let before = tree.text(&bar).unwrap_or_default();
    let outside = |node: &T::Node, kind| is_outside(tree, node, kind);
    for turn in 0..ROW_TRIES {
        if turn > 0 {
            tree.focus(&bar);
        }
        if !tree.write(&bar, to) {
            log::debug!("teto: the address bar cannot be written");
            return Err(OrderError::Unsupported);
        }
        let row = wait_for(tree, ROW_WAIT, || {
            tree.around(window).iter().find_map(|window| {
                find(tree, window, outside, |node, kind| {
                    kind == Kind::Row && leads_to(&tree.name(node), to)
                })
            })
        });
        if row.is_some_and(|row| tree.press(&row)) {
            return Ok(());
        }
    }
    tree.write(&bar, &before);
    log::debug!("teto: the browser suggests no way to the new address");
    Err(OrderError::Unsupported)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    const THREE: &str = "https://example.com/show/show-03/";
    const FOUR: &str = "https://example.com/show/show-04/";

    /// A fake browser: two tabs, and a bar that proposes nothing without focus.
    struct Fake(RefCell<State>);

    struct State {
        address: String,
        typed: Option<String>,
        focused: bool,
        writable: bool,
        pressed: Vec<String>,
    }

    type Node = &'static str;

    impl Fake {
        fn new(writable: bool) -> Self {
            Self(RefCell::new(State {
                address: THREE.to_owned(),
                typed: None,
                focused: false,
                writable,
                pressed: Vec::new(),
            }))
        }
    }

    impl Tree for Fake {
        type Node = Node;

        fn children(&self, node: &Node) -> Vec<Node> {
            let state = self.0.borrow();
            match *node {
                "window" => vec!["toolbar", "hidden page", "front"],
                "popup" if state.typed.is_some() && state.focused => vec!["own page"],
                "own page" => vec!["other row", "row"],
                "toolbar" => vec!["search", "bar"],
                "front" => vec!["page"],
                _ => vec![],
            }
        }

        fn kind(&self, node: &Node) -> Kind {
            match *node {
                "window" => Kind::Window,
                "hidden page" | "page" | "own page" => Kind::Document,
                "search" | "bar" => Kind::Field,
                "row" | "other row" => Kind::Row,
                _ => Kind::Other,
            }
        }

        fn name(&self, node: &Node) -> String {
            let typed = self.0.borrow().typed.clone().unwrap_or_default();
            match *node {
                "page" => "Show - 03 VF".to_owned(),
                "window" => "Show - 03 VF - Browser".to_owned(),
                "row" => format!("{typed} — Visit"),
                "other row" => format!("{typed}comments"),
                other => other.to_owned(),
            }
        }

        fn text(&self, node: &Node) -> Option<String> {
            let state = self.0.borrow();
            match *node {
                "bar" => Some(state.typed.clone().unwrap_or_else(|| state.address.clone())),
                "search" => Some("find in page".to_owned()),
                _ => None,
            }
        }

        fn address(&self, node: &Node) -> Option<String> {
            match *node {
                "page" => Some(self.0.borrow().address.clone()),
                "hidden page" => Some("https://example.com/other/".to_owned()),
                "own page" => Some("chrome://suggestions/".to_owned()),
                _ => None,
            }
        }

        fn is_showing(&self, node: &Node) -> bool {
            *node != "hidden page"
        }

        fn write(&self, _: &Node, text: &str) -> bool {
            let mut state = self.0.borrow_mut();
            state.typed = Some(text.to_owned());
            state.writable
        }

        fn press(&self, node: &Node) -> bool {
            let mut state = self.0.borrow_mut();
            state.pressed.push((*node).to_owned());
            if *node == "row" {
                state.address = state.typed.take().expect("an address");
            }
            true
        }

        fn focus(&self, _: &Node) {
            self.0.borrow_mut().focused = true;
        }

        fn around(&self, window: &Node) -> Vec<Node> {
            vec![*window, "popup"]
        }

        fn wait(&self, _: Duration) {}
    }

    #[test]
    fn the_page_in_front_is_read_and_not_the_ones_in_hidden_tabs() {
        let read = shown(&Fake::new(true), &"window").expect("a page");
        assert_eq!(read.title, "Show - 03 VF");
        assert_eq!(read.address, THREE);
        assert_eq!((read.page, read.bar), (Some("page"), Some("bar")));
    }

    #[test]
    fn the_episode_changes_in_the_same_tab_by_the_row_that_leads_there() {
        let browser = Fake::new(true);
        assert_eq!(go(&browser, &"window", FOUR, THREE), Err(OrderError::Gone));
        assert_eq!(go(&browser, &"window", THREE, FOUR), Ok(()));
        assert_eq!(browser.0.borrow().pressed, ["row"], "nothing in the page");
        assert_eq!(browser.0.borrow().address, FOUR);

        let refused = go(&Fake::new(false), &"window", THREE, FOUR);
        assert_eq!(refused, Err(OrderError::Unsupported));
    }
}
