//! PotPlayer's window messages: `WM_USER` with a command and a value.
//!
//! Its makers publish no page for them. The numbers are those its users collected, the same in
//! every source (`docs/players.md`).

use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowThreadProcessId, SMTO_ABORTIFHUNG, SMTO_BLOCK, SendMessageTimeoutW, WM_USER,
};

use crate::platform::browsers::MediaState;
use crate::platform::players::control::{Abilities, Order, OrderError, Reading, Remote};

const WAIT_MS: u32 = 500;

/// Times are in milliseconds.
const GET_TOTAL: usize = 0x5002;
const GET_CURRENT: usize = 0x5004;
const SET_CURRENT: usize = 0x5005;
/// -1 stopped, 1 paused, 2 playing.
const GET_STATUS: usize = 0x5006;
const SET_STATUS: usize = 0x5007;
/// 0 the previous file, 1 the next one.
const SET_ORDER: usize = 0x5008;
const PAUSED: isize = 1;
const PLAYING: isize = 2;

pub(in crate::platform::players) struct PotPlayer {
    window: HWND,
}

impl PotPlayer {
    /// The window must still be one of the process it was found in.
    pub(in crate::platform::players) fn new(
        window: isize,
        process: u32,
    ) -> Result<Self, OrderError> {
        let window = HWND(window as *mut _);
        let mut owner = 0;
        // SAFETY: a window that closed gives no owner.
        unsafe { GetWindowThreadProcessId(window, Some(&raw mut owner)) };
        match owner == process && process != 0 {
            true => Ok(Self { window }),
            false => Err(OrderError::Gone),
        }
    }

    fn ask(&self, command: usize, value: isize) -> Result<isize, OrderError> {
        let mut answer = 0usize;
        // SAFETY: the values are numbers, and `answer` outlives the call.
        let sent = unsafe {
            SendMessageTimeoutW(
                self.window,
                WM_USER,
                WPARAM(command),
                LPARAM(value),
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                WAIT_MS,
                Some(&raw mut answer),
            )
        };
        match sent.0 {
            0 => Err(OrderError::NoAnswer),
            // The player answers with 32 bits, where -1 has to stay negative.
            _ => Ok(answer as u32 as i32 as isize),
        }
    }

    fn time(&self, command: usize) -> Result<Option<Duration>, OrderError> {
        let millis = self.ask(command, 0)?;
        Ok(u64::try_from(millis).ok().map(Duration::from_millis))
    }
}

impl Remote for PotPlayer {
    fn reading(&mut self) -> Result<Option<Reading>, OrderError> {
        let state = match self.ask(GET_STATUS, 0)? {
            PAUSED => MediaState::Paused,
            PLAYING => MediaState::Playing,
            // 0 is what a window that knows nothing of this answers.
            0 => return Err(OrderError::NotConnected),
            _ => return Ok(None),
        };
        let duration = self.time(GET_TOTAL)?.filter(|duration| !duration.is_zero());
        Ok(Some(Reading {
            // Its window and its open files say what it plays.
            path: None,
            streamed: None,
            web: None,
            title: None,
            state: Some(state),
            position: self.time(GET_CURRENT)?,
            duration,
            language: None,
            can: Abilities {
                pause: true,
                resume: true,
                seek: duration.is_some(),
                next: true,
                previous: true,
            },
        }))
    }

    fn send(&mut self, order: Order) -> Result<(), OrderError> {
        let (command, value) = match order {
            Order::Pause => (SET_STATUS, PAUSED),
            Order::Resume => (SET_STATUS, PLAYING),
            Order::Seek(to) => (
                SET_CURRENT,
                isize::try_from(to.as_millis()).map_err(|_| OrderError::NotAble)?,
            ),
            Order::Next => (SET_ORDER, 1),
            Order::Previous => (SET_ORDER, 0),
        };
        self.ask(command, value).map(|_| ())
    }
}
