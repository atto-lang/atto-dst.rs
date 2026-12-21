//! In-memory forks at completed cooperative turns. Keep all model state in
//! this world. A dequeued event held by the caller is outside the snapshot.
//! Scalar payloads exclude shared pointers and user-defined Clone code.
use crate::{lifecycle::ActorKey, mailbox::Admission, Actors, Seeded, Session, TimerQueue};

pub struct ScalarWorld<const N: usize> {
    pub actors: Actors<(u64, u64)>,
    pub timers: TimerQueue<(ActorKey, u64, u64)>,
    pub state: [u64; N],
    pub session: Session<Seeded>,
}

/// Frozen image. Each restore allocates independent collections.
pub struct Checkpoint<const N: usize>(ScalarWorld<N>);

impl<const N: usize> ScalarWorld<N> {
    pub fn new(actor_limit: usize, per_actor: usize, total: usize,
               seed: u64, decisions: usize) -> Result<Self, Admission> {
        Ok(Self {
            actors: Actors::new(actor_limit, per_actor, total)?,
            timers: TimerQueue::default(),
            state: [0; N],
            session: Session::new(Seeded::new(seed), decisions),
        })
    }

    /// A missed predicate produces no checkpoint. The model must report
    /// an unreached target when its exploration budget ends.
    pub fn checkpoint_if(&self, ready: impl FnOnce(&Self) -> bool) -> Option<Checkpoint<N>> {
        ready(self).then(|| Checkpoint(self.fork()))
    }

    fn fork(&self) -> Self {
        Self {
            actors: self.actors.fork_scalar(),
            timers: TimerQueue {
                now: self.timers.now,
                next_id: self.timers.next_id,
                pending: self.timers.pending.clone(),
            },
            state: self.state,
            session: Session {
                source: Seeded::new(self.session.source.state),
                limit: self.session.limit,
                encoded_bytes: self.session.encoded_bytes,
                trace: self.session.trace.clone(),
            },
        }
    }
}

impl<const N: usize> Checkpoint<N> {
    pub fn restore(&self) -> ScalarWorld<N> {
        self.0.fork()
    }
}
