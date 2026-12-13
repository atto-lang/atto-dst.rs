// Bounded abstract model; no claim of implementation refinement.
function checkTimerModel() {
  const bound = {maxIds:3, maxTime:3};
  const initial = {now:0,next:0,pending:[],delivered:[]};
  const key = s => JSON.stringify(s);
  function invariant(s) {
    if(s.now<0||s.now>bound.maxTime||s.next<0||s.next>bound.maxIds) return false;
    const ids=[...s.pending,...s.delivered].map(e=>e.id).sort((a,b)=>a-b);
    return ids.length===s.next && ids.every((id,i)=>id===i) &&
      s.pending.every(e=>e.at>=s.now&&e.at<=bound.maxTime) &&
      s.delivered.every((e,i)=>e.at<=s.now&&(!i||s.delivered[i-1].at<=e.at));
  }
  function transition(s,a,t) {
    if(!invariant(t)||t.now<s.now) return false;
    if(a.kind==="reject") return key(s)===key(t);
    if(a.kind==="schedule") {
      return t.now===s.now&&t.next===s.next+1&&
        key(t.pending)===key([...s.pending,{id:s.next,at:a.at}])&&
        key(t.delivered)===key(s.delivered);
    }
    const selected=s.pending.find(e=>e.id===a.id);
    return !!selected&&selected.at===Math.min(...s.pending.map(e=>e.at))&&
      t.now===selected.at&&t.next===s.next&&
      key(t.pending)===key(s.pending.filter(e=>e.id!==a.id))&&
      key(t.delivered)===key([...s.delivered,selected]);
  }
  function successors(s) {
    const out=[[{kind:"reject"},s]];
    if(s.next<bound.maxIds) for(let at=s.now;at<=bound.maxTime;at++)
      out.push([{kind:"schedule",at},{...s,next:s.next+1,pending:[...s.pending,{id:s.next,at}]}]);
    const earliest=Math.min(...s.pending.map(e=>e.at));
    for(const e of s.pending) if(e.at===earliest)
      out.push([{kind:"deliver",id:e.id},{...s,now:e.at,pending:s.pending.filter(x=>x.id!==e.id),delivered:[...s.delivered,e]}]);
    return out;
  }
  const queue=[initial],seen=new Set([key(initial)]);
  let transitions=0;
  for(let i=0;i<queue.length;i++){
    const s=queue[i];
    if(!invariant(s)) throw Error("state invariant");
    for(const [a,t] of successors(s)){
      transitions++;
      if(!transition(s,a,t)) throw Error("transition invariant: "+JSON.stringify({s,a,t}));
      if(!seen.has(key(t))){seen.add(key(t));queue.push(t);}
    }
  }
  const sample={now:0,next:2,pending:[{id:0,at:1},{id:1,at:2}],delivered:[]};
  const [early,late]=sample.pending;
  const mutants=[
    ["skip-earliest",{kind:"deliver",id:1},{...sample,now:2,pending:[early],delivered:[late]}],
    ["drop-on-rejection",{kind:"reject"},{...sample,pending:[late]}],
    ["duplicate-delivery",{kind:"deliver",id:0},{...sample,now:1,pending:[early,late],delivered:[early]}],
    ["lost-delivery",{kind:"deliver",id:0},{...sample,now:1,pending:[late],delivered:[]}],
    ["clock-jump-on-rejection",{kind:"reject"},{...sample,now:1}],
  ];
  for(const [name,a,t] of mutants) if(transition(sample,a,t)) throw Error("surviving mutant "+name);
  return {bound,reachableStates:seen.size,transitions,rejectedMutants:mutants.map(x=>x[0])};
}
console.log(JSON.stringify(checkTimerModel(), null, 2));
