//! Scalar-valued, actor-local directed graphs at cooperative turn boundaries.
//! Indices are arena-local. No addresses, external handles or user clone hooks.
use crate::{checkpoint::{Checkpoint, ScalarWorld}, lifecycle::ActorKey};
use std::collections::BTreeSet;

pub const MAX_NODES: usize = 4096;
pub const MAX_EDGES: usize = 16384;
const HEADER: usize = 36;

#[derive(Debug, PartialEq, Eq)]
pub enum Invalid {
    Format, Limit, Reference, Unreachable, Identity, Duplicate,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Node {
    pub value: i64,
    pub edges: Vec<u32>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Graph {
    pub owner: ActorKey,
    pub cursor: u64,
    pub root: u32,
    pub nodes: Vec<Node>,
}

impl Graph {
    fn validate(&self) -> Result<usize, Invalid> {
        let n = self.nodes.len();
        if n == 0 || n > MAX_NODES { return Err(Invalid::Limit); }
        if self.root as usize >= n { return Err(Invalid::Reference); }
        let mut count = 0;
        for node in &self.nodes {
            if node.edges.len() > MAX_EDGES - count { return Err(Invalid::Limit); }
            count += node.edges.len();
            if node.edges.iter().any(|&id| id as usize >= n) {
                return Err(Invalid::Reference);
            }
        }
        let mut seen = vec![false; n];
        let mut pending = vec![self.root];
        seen[self.root as usize] = true;
        while let Some(id) = pending.pop() {
            for &edge in &self.nodes[id as usize].edges {
                if !std::mem::replace(&mut seen[edge as usize], true) {
                    pending.push(edge);
                }
            }
        }
        if seen.contains(&false) { return Err(Invalid::Unreachable); }
        Ok(count)
    }

    pub fn encode(&self) -> Result<Vec<u8>, Invalid> {
        let edges = self.validate()?;
        let mut out = Vec::with_capacity(HEADER + self.nodes.len()*12 + edges*4);
        out.extend(b"AG01");
        for x in [self.owner.slot, self.owner.generation, self.cursor] {
            out.extend(x.to_le_bytes());
        }
        out.extend(self.root.to_le_bytes());
        out.extend((self.nodes.len() as u32).to_le_bytes());
        for node in &self.nodes {
            out.extend(node.value.to_le_bytes());
            out.extend((node.edges.len() as u32).to_le_bytes());
            for id in &node.edges { out.extend(id.to_le_bytes()); }
        }
        Ok(out)
    }

    /// The caller supplies the expected identity and inbox position separately.
    pub fn decode(mut bytes: &[u8], owner: ActorKey, cursor: u64) -> Result<Self, Invalid> {
        fn take<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], Invalid> {
            if input.len() < N { return Err(Invalid::Format); }
            let (head, tail) = input.split_at(N);
            *input = tail;
            Ok(head.try_into().unwrap())
        }
        if bytes.len() > HEADER + MAX_NODES*12 + MAX_EDGES*4 { return Err(Invalid::Limit); }
        if &take::<4>(&mut bytes)? != b"AG01" { return Err(Invalid::Format); }
        for expected in [owner.slot, owner.generation, cursor] {
            if u64::from_le_bytes(take(&mut bytes)?) != expected {
                return Err(Invalid::Identity);
            }
        }
        let root = u32::from_le_bytes(take(&mut bytes)?);
        let count = u32::from_le_bytes(take(&mut bytes)?) as usize;
        if count == 0 || count > MAX_NODES { return Err(Invalid::Limit); }
        if bytes.len() < count*12 { return Err(Invalid::Format); }
        let mut nodes = Vec::with_capacity(count);
        let mut remaining = MAX_EDGES;
        for _ in 0..count {
            let value = i64::from_le_bytes(take(&mut bytes)?);
            let degree = u32::from_le_bytes(take(&mut bytes)?) as usize;
            if degree > remaining { return Err(Invalid::Limit); }
            remaining -= degree;
            if bytes.len() < degree*4 { return Err(Invalid::Format); }
            let mut edges = Vec::with_capacity(degree);
            for _ in 0..degree { edges.push(u32::from_le_bytes(take(&mut bytes)?)); }
            nodes.push(Node { value, edges });
        }
        if !bytes.is_empty() { return Err(Invalid::Format); }
        let graph = Self { owner, cursor, root, nodes };
        graph.validate()?;
        Ok(graph)
    }
}

/// Bundle explicitly supplied live graphs with the same scheduler cut.
/// Other actors may use only ScalarWorld state. Capture after a completed turn.
pub struct GraphCut<const N: usize> {
    scheduler: Checkpoint<N>,
    images: Vec<(ActorKey, u64, Vec<u8>)>,
}

impl<const N: usize> GraphCut<N> {
    pub fn capture(world: &ScalarWorld<N>, expected: &[(ActorKey, u64)], graphs: &[Graph]) -> Result<Self, Invalid> {
        if expected.is_empty() || expected.len() != graphs.len() {
            return Err(Invalid::Identity);
        }
        let mut owners = BTreeSet::new();
        let mut images = Vec::new();
        let mut remaining = 4 * 1024 * 1024;
        for (graph, &identity) in graphs.iter().zip(expected) {
            if (graph.owner, graph.cursor) != identity { return Err(Invalid::Identity); }
            if !world.actors.is_live(graph.owner) { return Err(Invalid::Identity); }
            if !owners.insert(graph.owner) { return Err(Invalid::Duplicate); }
            let bytes = graph.encode()?;
            if bytes.len() > remaining { return Err(Invalid::Limit); }
            remaining -= bytes.len();
            images.push((graph.owner, graph.cursor, bytes));
        }
        Ok(Self { scheduler: world.checkpoint_if(|_| true).unwrap(), images })
    }

    pub fn restore(&self) -> Result<(ScalarWorld<N>, Vec<Graph>), Invalid> {
        let graphs = self.images.iter().map(|(owner,cursor,bytes)|
            Graph::decode(bytes,*owner,*cursor)).collect::<Result<Vec<_>,_>>()?;
        Ok((self.scheduler.restore(), graphs))
    }
}
