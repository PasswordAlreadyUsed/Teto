//! A system whose players cannot be read or controlled.

use super::control::{Connections, Order, OrderError, Target};
use super::{OpenVideo, ScanError};

pub(super) struct Reader;

impl Reader {
    pub(super) fn new() -> Self {
        Self
    }

    pub(super) fn read(&mut self, _: &Connections) -> Result<Vec<OpenVideo>, ScanError> {
        Err(ScanError::Unsupported)
    }
}

pub(super) struct Controls;

impl Controls {
    pub(super) fn new() -> Self {
        Self
    }

    pub(super) fn order(
        &mut self,
        _: &Target,
        _: Order,
        _: &Connections,
    ) -> Result<(), OrderError> {
        Err(OrderError::Unsupported)
    }
}
