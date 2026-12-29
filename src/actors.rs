//! Serial integration of lifecycle fencing, bounded data mail and CONTROL priority.
use crate::{DecisionSource, Error, Session};
use crate::lifecycle::{ActorKey, Fault, Lifecycle, Notice, StopKind};
use crate::mailbox::{Admission, Envelope, Mailboxes, Rejected};

#[derive(Debug,PartialEq,Eq)]
pub enum Rejection { Lifecycle(Fault), Mailbox(Admission) }
#[derive(Debug,PartialEq,Eq)]
pub struct SendError<T> { pub reason: Rejection, pub payload: T }
#[derive(Debug,PartialEq,Eq)]
pub enum Event<T> { Control(Notice), Data { recipient: ActorKey, envelope: Envelope<T> } }

/// No user callback or OS thread runs inside a transition. Stopped incarnations
/// are purged before restart. Notice delivery is recorded as a singleton choice.
pub struct Actors<T> {
    life: Lifecycle,
    mail: Mailboxes<T>,
    keys: std::collections::BTreeMap<u64, ActorKey>,
}
impl<T> Actors<T> {
    pub fn new(actors:usize,per_actor:usize,total:usize)->Result<Self,Admission>{
        Ok(Self{life:Lifecycle::new(actors),mail:Mailboxes::new(actors,per_actor,total)?,keys:Default::default()})
    }
    pub fn register(&mut self,slot:u64,supervisor:u64)->Result<ActorKey,Fault>{
        let key=self.life.register(slot,supervisor)?;
        self.mail.register(slot).expect("same unique slot and capacity");
        self.keys.insert(slot,key);
        Ok(key)
    }
    pub fn send(&mut self,key:ActorKey,payload:T)->Result<u64,SendError<T>>{
        if let Err(e)=self.life.admit(key){return Err(SendError{reason:Rejection::Lifecycle(e),payload});}
        self.mail.send(key.slot,payload).map_err(|Rejected{reason,payload}|SendError{reason:Rejection::Mailbox(reason),payload})
    }
    /// Return ownership of all retired messages, so the caller can explicitly
    /// destroy or inspect them. No queued payload crosses a restart boundary.
    pub fn stop(&mut self,key:ActorKey,kind:StopKind)->Result<Vec<Envelope<T>>,Fault>{
        self.life.stop(key,kind)?;
        Ok(self.mail.retire(key.slot).expect("registered slot"))
    }
    pub fn restart(&mut self,key:ActorKey)->Result<ActorKey,Fault>{
        let next=self.life.restart(key)?;
        self.mail.reopen_retired(key.slot).expect("retired slot");
        self.keys.insert(key.slot,next);
        Ok(next)
    }
    pub fn pending_data(&self)->usize{self.mail.pending()}
    pub fn pending_control(&self)->usize{self.life.pending_control()}
    pub fn next<S:DecisionSource>(&mut self,s:&mut Session<S>)->Result<Option<Event<T>>,Error>{
        if let Some(n)=self.life.peek_control(){
            let site=format!("actor.control.v1/{}/{}/{}",n.child.slot,n.child.generation,match n.kind{StopKind::Cancelled=>"cancel",StopKind::Panicked=>"panic"});
            s.choose(&site,&[n.supervisor])?;
            return Ok(self.life.pop_control().map(Event::Control));
        }
        let Some(envelope)=self.mail.deliver(s)? else {return Ok(None);};
        let recipient=*self.keys.get(&envelope.actor).expect("registered slot");
        debug_assert!(self.life.admit(recipient).is_ok());
        Ok(Some(Event::Data{recipient,envelope}))
    }
}

impl Actors<(u64, u64)> {
    pub(crate) fn fork_scalar(&self) -> Self {
        Self {
            life: self.life.clone(),
            mail: self.mail.fork_scalar(),
            keys: self.keys.clone(),
        }
    }
}

impl<T> Actors<T> {
    pub(crate) fn is_live(&self, key: ActorKey) -> bool {
        self.life.admit(key).is_ok()
    }
}
