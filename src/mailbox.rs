//! Cooperative FIFO actor mailboxes. No OS-thread scheduling is controlled.
use crate::{DecisionSource, Error, Session, MAX_OPTIONS};
use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    UnknownActor,
    Closed,
    Full,
    ActorLimit,
    DuplicateActor,
    InvalidLimits,
    IdExhausted,
}

/// A rejected send returns the original payload, preserving model ownership.
#[derive(Debug, PartialEq, Eq)]
pub struct Rejected<T> {
    pub reason: Admission,
    pub payload: T,
}

#[derive(Debug, PartialEq, Eq)]
#[derive(Clone)]
pub struct Envelope<T> {
    pub id: u64,
    pub actor: u64,
    pub payload: T,
}

#[derive(Clone)]
struct Mailbox<T> {
    closed: bool,
    queue: VecDeque<Envelope<T>>,
}

/// Models graceful close: reject new sends and drain already admitted messages.
/// Stable actor IDs are never recycled within a model. Message IDs are global
/// admission ordinals, not memory addresses or thread IDs.
pub struct Mailboxes<T> {
    actors: BTreeMap<u64, Mailbox<T>>,
    next_id: u64,
    pending: usize,
    actor_limit: usize,
    per_actor_limit: usize,
    total_limit: usize,
}

impl<T> Mailboxes<T> {
    pub fn new(actor_limit: usize, per_actor_limit: usize, total_limit: usize)
        -> Result<Self, Admission>
    {
        if actor_limit == 0 || actor_limit > MAX_OPTIONS
            || per_actor_limit == 0 || total_limit == 0
            || per_actor_limit > total_limit
        {
            return Err(Admission::InvalidLimits);
        }
        Ok(Self { actors: BTreeMap::new(), next_id: 0, pending: 0,
            actor_limit, per_actor_limit, total_limit })
    }

    pub fn register(&mut self, actor: u64) -> Result<(), Admission> {
        if self.actors.contains_key(&actor) {
            return Err(Admission::DuplicateActor);
        }
        if self.actors.len() >= self.actor_limit {
            return Err(Admission::ActorLimit);
        }
        self.actors.insert(actor, Mailbox { closed: false, queue: VecDeque::new() });
        Ok(())
    }

    pub fn close(&mut self, actor: u64) -> Result<(), Admission> {
        let mailbox = self.actors.get_mut(&actor).ok_or(Admission::UnknownActor)?;
        mailbox.closed = true;
        Ok(())
    }

    // Internal integration only: retire data and keep the registered slot.
    pub(crate) fn retire(&mut self,actor:u64)->Result<Vec<Envelope<T>>,Admission>{
        let m=self.actors.get_mut(&actor).ok_or(Admission::UnknownActor)?;
        m.closed=true;
        self.pending-=m.queue.len();
        Ok(m.queue.drain(..).collect())
    }
    pub(crate) fn reopen_retired(&mut self,actor:u64)->Result<(),Admission>{
        let m=self.actors.get_mut(&actor).ok_or(Admission::UnknownActor)?;
        debug_assert!(m.closed&&m.queue.is_empty());
        m.closed=false;
        Ok(())
    }

    pub fn pending(&self) -> usize { self.pending }

    pub fn send(&mut self, actor: u64, payload: T) -> Result<u64, Rejected<T>> {
        let Some(mailbox) = self.actors.get_mut(&actor) else {
            return Err(Rejected { reason: Admission::UnknownActor, payload });
        };
        if mailbox.closed {
            return Err(Rejected { reason: Admission::Closed, payload });
        }
        if self.pending >= self.total_limit || mailbox.queue.len() >= self.per_actor_limit {
            return Err(Rejected { reason: Admission::Full, payload });
        }
        let id = self.next_id;
        let Some(next) = id.checked_add(1) else {
            return Err(Rejected { reason: Admission::IdExhausted, payload });
        };
        mailbox.queue.push_back(Envelope { id, actor, payload });
        self.next_id = next;
        self.pending += 1;
        Ok(id)
    }

    /// Only the FIFO head of each nonempty mailbox is eligible. Use global
    /// message IDs to detect changes in the set of eligible admissions on replay.
    /// An empty queue consumes no decision; a rejected choice changes no queue.
    pub fn deliver<S: DecisionSource>(&mut self, session: &mut Session<S>)
        -> Result<Option<Envelope<T>>, Error>
    {
        let ready: BTreeMap<u64, u64> = self.actors.iter()
            .filter_map(|(&actor, m)| m.queue.front().map(|e| (e.id, actor)))
            .collect();
        if ready.is_empty() { return Ok(None); }
        let options: Vec<u64> = ready.keys().copied().collect();
        let id = session.choose("mailbox.delivery.v1", &options)?;
        let actor = *ready.get(&id).ok_or(Error::InvalidChoice)?;
        let envelope = self.actors.get_mut(&actor)
            .and_then(|m| m.queue.pop_front()).ok_or(Error::InvalidChoice)?;
        self.pending -= 1;
        Ok(Some(envelope))
    }
}

impl Mailboxes<(u64, u64)> {
    pub(crate) fn fork_scalar(&self) -> Self {
        Self {
            actors: self.actors.clone(),
            next_id: self.next_id,
            pending: self.pending,
            actor_limit: self.actor_limit,
            per_actor_limit: self.per_actor_limit,
            total_limit: self.total_limit,
        }
    }
}
