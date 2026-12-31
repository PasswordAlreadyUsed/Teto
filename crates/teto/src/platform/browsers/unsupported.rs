//! Reader for systems without browser detection: it says so at each scan.

use super::{BrowserScan, Order, OrderError, ScanError};

pub(super) struct Reader;

impl Reader {
    pub(super) fn new() -> Self {
        Self
    }

    pub(super) fn read(&mut self) -> Result<BrowserScan, ScanError> {
        Err(ScanError::Unsupported)
    }
}

pub(super) struct Controls;

impl Controls {
    pub(super) fn new() -> Self {
        Self
    }

    pub(super) fn order(&mut self, _: &str, _: &str, _: Order) -> Result<(), OrderError> {
        Err(OrderError::Unsupported)
    }

    pub(super) fn go(&mut self, _: isize, _: &str, _: &str) -> Result<(), OrderError> {
        Err(OrderError::Unsupported)
    }
}
