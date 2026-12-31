//! The window's end of the talk with the app that asked for it (`wrfe_dialog::proto`): what happens in the window goes out one by one,
//! each answered before the next, on a thread of its own, so that an app that thinks about an answer never freezes WRFE.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs::File;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use futures::channel::mpsc::UnboundedSender;
use wrfe_dialog::proto::{Answer, Event, Msg, Reply, read_msg, write_msg};

/// What comes back.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// The app's answer to that event.
    Reply(Event, Reply),
    /// Nobody is there any more: the app ended, or gave up on this window.
    Gone,
}

pub struct Link {
    tx: RefCell<Option<Sender<Msg>>>,
    done: Receiver<()>,
}

/// How long closing the window may wait for the last word to be on its way.
const LAST_WORD: Duration = Duration::from_millis(400);
/// How long the line is held open after the end, for the window to go first (the app comes back to life when it closes).
const HOLD: Duration = Duration::from_secs(1);

impl Link {
    pub fn start(pipe: File, out: UnboundedSender<Heard>) -> Link {
        let (tx, rx) = channel();
        let (done_tx, done) = channel();
        let _ = std::thread::Builder::new().name("rf-picker-link".into()).spawn(move || {
            talk(pipe, rx, out);
            let _ = done_tx.send(());
        });
        Link { tx: RefCell::new(Some(tx)), done }
    }

    /// Tells the app something; the answer comes as [`Heard::Reply`]. False: the talk is over.
    pub fn say(&self, msg: Msg) -> bool {
        self.tx.borrow().as_ref().is_some_and(|tx| tx.send(msg).is_ok())
    }

    pub fn open(&self) -> bool {
        self.tx.borrow().is_some()
    }

    /// The last word (Cancel, or "use Windows' window"), and nothing after it. Whether this call said it.
    pub fn end(&self, msg: Msg) -> bool {
        let Some(tx) = self.tx.borrow_mut().take() else { return false };
        let said = tx.send(msg).is_ok();
        drop(tx);
        // (WRFE may end with this window: the word is on its way before that)
        let _ = self.done.recv_timeout(LAST_WORD);
        said
    }

    /// The window is off the screen and all is said: the app may go on.
    pub fn close(&self) {
        self.tx.borrow_mut().take();
    }
}

fn last_word(ev: &Event) -> bool {
    matches!(ev, Event::Cancel | Event::Windows)
}

/// What waits, without what is out of date: of several selections in a row only the last matters, a "nothing new?" goes without saying
/// before anything else, an edit box is told once, and nothing is said before a last word.
fn tidy(queue: &mut VecDeque<Msg>) {
    if let Some(at) = queue.iter().position(|m| last_word(&m.ev)) {
        queue.drain(..at);
        queue.truncate(1);
        return;
    }
    let mut kept: Vec<Msg> = Vec::with_capacity(queue.len());
    let mut later = queue.drain(..).rev();
    // (from the end: a message is kept unless the one after it makes it pointless)
    let Some(last) = later.next() else { return };
    kept.push(last);
    for m in later {
        let next = &kept.last().expect("not empty").ev;
        let stale = match (&m.ev, next) {
            (Event::Tick, _) => true,
            (Event::Selection { .. }, Event::Selection { .. }) => true,
            (Event::Text { id: a, .. }, Event::Text { id: b, .. }) => a == b,
            _ => false,
        };
        if !stale {
            kept.push(m);
        }
    }
    queue.extend(kept.into_iter().rev());
}

fn talk(mut pipe: File, rx: Receiver<Msg>, out: UnboundedSender<Heard>) {
    let mut queue: VecDeque<Msg> = VecDeque::new();
    loop {
        if queue.is_empty() {
            match rx.recv() {
                Ok(m) => queue.push_back(m),
                Err(_) => return,
            }
        }
        queue.extend(rx.try_iter());
        tidy(&mut queue);
        let Some(msg) = queue.pop_front() else { continue };
        if write_msg(&mut pipe, &msg).is_err() {
            let _ = out.unbounded_send(Heard::Gone);
            return;
        }
        if last_word(&msg.ev) {
            return;
        }
        match read_msg::<Reply>(&mut pipe) {
            Ok(reply) => {
                let over = reply.answer == Answer::Close || matches!(msg.ev, Event::Accept { .. }) && reply.answer == Answer::Go;
                let _ = out.unbounded_send(Heard::Reply(msg.ev, reply));
                if over {
                    // (the app waits for this end to close before it goes on: not before our window is gone)
                    while !matches!(rx.recv_timeout(HOLD), Err(RecvTimeoutError::Disconnected | RecvTimeoutError::Timeout)) {}
                    return;
                }
            }
            Err(e) => {
                log::warn!("picker: the app does not answer any more: {e}");
                let _ = out.unbounded_send(Heard::Gone);
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(ev: Event) -> Msg {
        Msg { ev, ..Default::default() }
    }

    fn after(evs: Vec<Event>) -> Vec<Event> {
        let mut q: VecDeque<Msg> = evs.into_iter().map(msg).collect();
        tidy(&mut q);
        q.into_iter().map(|m| m.ev).collect()
    }

    fn sel(p: &str) -> Event {
        Event::Selection { paths: vec![p.into()] }
    }

    #[test]
    fn only_what_still_matters_is_told() {
        assert_eq!(after(vec![]), []);
        assert_eq!(after(vec![sel("a"), sel("b"), sel("c")]), [sel("c")]);
        assert_eq!(after(vec![Event::Tick, sel("a"), Event::Tick, Event::Type]), [sel("a"), Event::Type]);
        assert_eq!(after(vec![Event::Tick, Event::Tick]), [Event::Tick]);
        assert_eq!(after(vec![sel("a"), Event::Button { id: 1 }, sel("b")]), [sel("a"), Event::Button { id: 1 }, sel("b")], "the app reads the selection when the button is pressed");
        let text = |id, t: &str| Event::Text { id, text: t.into() };
        assert_eq!(after(vec![text(1, "a"), text(1, "ab"), text(2, "x")]), [text(1, "ab"), text(2, "x")]);
        assert_eq!(after(vec![sel("a"), Event::Type, Event::Cancel, Event::Tick]), [Event::Cancel], "nothing before or after the last word");
    }
}
