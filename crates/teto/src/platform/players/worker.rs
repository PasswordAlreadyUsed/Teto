//! A thread that answers one question at a time, so that a frozen window or a mute player never
//! holds the one who asks. Built like the thread of `platform::browsers::BrowserScanner`.

use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::Duration;

/// Why nothing was answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::platform) enum Silence {
    /// The previous question is still being worked on.
    Busy,
    /// The time ran out, or the thread is gone.
    NoAnswer,
}

pub(in crate::platform) struct Worker<Ask, Answer> {
    line: Mutex<Line<Ask, Answer>>,
    wait: Duration,
}

struct Line<Ask, Answer> {
    ask: Sender<Ask>,
    answers: Receiver<Answer>,
    waiting: bool,
}

impl<Ask: Send + 'static, Answer: Send + 'static> Worker<Ask, Answer> {
    /// Starts the thread, which ends with this object. What it works with is made on it, and
    /// never leaves it: the COM objects of Windows have to stay where they were created.
    pub(in crate::platform) fn start<State: 'static>(
        name: &str,
        wait: Duration,
        state: impl FnOnce() -> State + Send + 'static,
        work: impl Fn(&mut State, Ask) -> Answer + Send + 'static,
    ) -> Self {
        let (ask, asked) = channel::<Ask>();
        let (answer, answers) = channel::<Answer>();
        let started = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                let mut state = state();
                while let Ok(ask) = asked.recv() {
                    if answer.send(work(&mut state, ask)).is_err() {
                        break;
                    }
                }
            });
        if let Err(error) = started {
            log::warn!("players: cannot start the {name} thread ({error})");
        }
        Self {
            line: Mutex::new(Line {
                ask,
                answers,
                waiting: false,
            }),
            wait,
        }
    }

    /// Blocks until the answer or the time limit.
    pub(in crate::platform) fn ask(&self, ask: Ask) -> Result<Answer, Silence> {
        let mut line = self.line.lock().map_err(|_| Silence::NoAnswer)?;
        if line.waiting {
            // A late answer is about a moment that is over: it is thrown away.
            match line.answers.try_recv() {
                Ok(_) => line.waiting = false,
                Err(TryRecvError::Empty) => return Err(Silence::Busy),
                Err(TryRecvError::Disconnected) => return Err(Silence::NoAnswer),
            }
        }
        line.ask.send(ask).map_err(|_| Silence::NoAnswer)?;
        line.answers.recv_timeout(self.wait).map_err(|_| {
            line.waiting = true;
            Silence::NoAnswer
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stuck_question_neither_blocks_nor_answers_the_next_one() {
        let (release, held) = channel::<()>();
        let worker = Worker::start(
            "test",
            Duration::from_millis(50),
            move || held,
            |held, ask: u32| {
                if ask == 1 {
                    let _ = held.recv();
                }
                ask
            },
        );
        assert_eq!(worker.ask(1), Err(Silence::NoAnswer));
        assert_eq!(worker.ask(2), Err(Silence::Busy));
        release.send(()).expect("release");
        let answer = std::iter::repeat_with(|| {
            std::thread::sleep(Duration::from_millis(5));
            worker.ask(3)
        })
        .take(200)
        .find(|answer| *answer != Err(Silence::Busy));
        assert_eq!(answer, Some(Ok(3)), "the late answer is thrown away");
    }
}
