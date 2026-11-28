//! Background preview computation where only the newest request counts.
//!
//! Every [`Latest::spawn`] takes a new generation number. The work runs on the background
//! executor with a [`Ticket`] it can poll to stop early once a newer request exists, and its
//! result reaches the view only while its generation is still the newest. Stale results are
//! dropped, so a fast typist never sees an older preview overwrite a newer one.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use gpui::{AppContext, Context, Task};

/// The newest generation and the task computing it.
#[derive(Default)]
pub struct Latest {
    newest: Arc<AtomicU64>,
    task: Option<Task<()>>,
}

/// Handed to background work so it can tell when a newer request made it pointless.
#[derive(Clone)]
pub struct Ticket {
    generation: u64,
    newest: Arc<AtomicU64>,
}

impl Ticket {
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Whether a newer request has started since this one.
    pub fn is_stale(&self) -> bool {
        self.newest.load(Ordering::Relaxed) != self.generation
    }
}

impl Latest {
    /// Starts `work` on the background executor and hands its result to `apply` on the main
    /// thread, unless a newer request started meanwhile. `work` returns `None` when it noticed
    /// it was stale and stopped. Replacing the task drops the previous one.
    pub fn spawn<V, R>(
        &mut self,
        cx: &mut Context<V>,
        work: impl FnOnce(&Ticket) -> Option<R> + Send + 'static,
        apply: impl FnOnce(&mut V, R, &mut Context<V>) + 'static,
    ) where
        V: 'static,
        R: Send + 'static,
    {
        let generation = self.newest.fetch_add(1, Ordering::Relaxed) + 1;
        let ticket = Ticket {
            generation,
            newest: self.newest.clone(),
        };
        self.task = Some(cx.spawn(async move |this, cx| {
            let check = ticket.clone();
            let result = cx.background_spawn(async move { work(&ticket) }).await;
            if let Some(result) = result.filter(|_| !check.is_stale()) {
                // The view may be gone by now, then there is nothing to show the result in.
                let _ = this.update(cx, |view, cx| apply(view, result, cx));
            }
        }));
    }
}
