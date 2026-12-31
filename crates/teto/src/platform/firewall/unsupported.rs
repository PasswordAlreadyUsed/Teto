//! Systems whose firewall is left to its owner.

pub(super) fn lets_in(_: u16, _: bool) -> Option<bool> {
    None
}

pub(super) fn ask(_: u16) -> bool {
    false
}

pub(super) fn allow(_: u16) -> bool {
    false
}
