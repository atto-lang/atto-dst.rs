//! Cooperative actor generation and supervisor CONTROL model, not a runtime.
use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ActorKey { pub slot: u64, pub generation: u64 }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault { Unknown, Stale, NotRunning, NoticePending, Full, Duplicate, Exhausted }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopKind { Cancelled, Panicked }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Notice { pub child: ActorKey, pub supervisor: u64, pub kind: StopKind }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State { Running, AwaitingNotice, Stopped }
#[derive(Clone)]
struct Entry { generation: u64, supervisor: u64, state: State }

/// One reserved notice slot per registered child. A terminal event cannot
/// be blocked by ordinary mail. Restart requires supervisor receipt first.
#[derive(Clone)]
pub struct Lifecycle {
    entries: BTreeMap<u64, Entry>,
    notices: VecDeque<Notice>,
    capacity: usize,
}
impl Lifecycle {
    pub fn new(capacity: usize) -> Self {
        Self { entries: BTreeMap::new(), notices: VecDeque::new(), capacity }
    }
    pub fn register(&mut self, slot: u64, supervisor: u64) -> Result<ActorKey, Fault> {
        if self.entries.contains_key(&slot) { return Err(Fault::Duplicate); }
        if self.entries.len() >= self.capacity { return Err(Fault::Full); }
        self.entries.insert(slot, Entry { generation:0, supervisor, state:State::Running });
        Ok(ActorKey { slot, generation:0 })
    }
    fn entry(&self, key: ActorKey) -> Result<&Entry, Fault> {
        let e=self.entries.get(&key.slot).ok_or(Fault::Unknown)?;
        if e.generation!=key.generation { return Err(Fault::Stale); }
        Ok(e)
    }
    pub fn admit(&self, key: ActorKey) -> Result<(), Fault> {
        if self.entry(key)?.state!=State::Running { return Err(Fault::NotRunning); }
        Ok(())
    }
    pub fn stop(&mut self, key: ActorKey, kind: StopKind) -> Result<(), Fault> {
        self.admit(key)?;
        let e=self.entries.get_mut(&key.slot).ok_or(Fault::Unknown)?;
        let n=Notice { child:key, supervisor:e.supervisor, kind };
        self.notices.push_back(n);
        e.state=State::AwaitingNotice;
        Ok(())
    }
    /// The harness calls this before delivering data work. No child receives
    /// its own terminal notice. The supervisor ID is routing metadata.
    pub fn pop_control(&mut self) -> Option<Notice> {
        let n=self.notices.pop_front()?;
        let e=self.entries.get_mut(&n.child.slot).expect("reserved child");
        debug_assert_eq!(e.generation,n.child.generation);
        debug_assert_eq!(e.state,State::AwaitingNotice);
        e.state=State::Stopped;
        Some(n)
    }
    pub fn restart(&mut self,key:ActorKey)->Result<ActorKey,Fault>{
        let e=self.entry(key)?;
        match e.state {
            State::AwaitingNotice=>return Err(Fault::NoticePending),
            State::Running=>return Err(Fault::NotRunning),
            State::Stopped=>{}
        }
        let generation=e.generation.checked_add(1).ok_or(Fault::Exhausted)?;
        let e=self.entries.get_mut(&key.slot).ok_or(Fault::Unknown)?;
        e.generation=generation;
        e.state=State::Running;
        Ok(ActorKey { slot:key.slot,generation })
    }
    pub(crate) fn peek_control(&self)->Option<Notice>{self.notices.front().copied()}
    pub fn pending_control(&self)->usize { self.notices.len() }
}
