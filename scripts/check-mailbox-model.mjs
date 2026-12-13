// Finite abstract model; independent of the Rust implementation.
function checkMailboxModel(){
 const max=4, cap=2,total=3;
 const initial={next:0,closed:[false,false],q:[[],[]],accepted:[],delivered:[]};
 const key=s=>JSON.stringify(s);
 const invariant=s=>{
  const pending=s.q.flat();
  const ids=[...pending,...s.delivered].map(e=>e.id).sort((a,b)=>a-b);
  if(s.next<0||s.next>max||s.accepted.length!==s.next||ids.length!==s.next||pending.length>total||s.q.some(q=>q.length>cap))return false;
  if(!ids.every((id,i)=>id===i)||!s.accepted.every((e,i)=>e.id===i))return false;
  if([...pending,...s.delivered].some(e=>s.accepted[e.id]?.actor!==e.actor))return false;
  for(let a=0;a<2;a++){
   const actual=[...s.delivered.filter(e=>e.actor===a),...s.q[a]].map(e=>e.id);
   const expected=s.accepted.filter(e=>e.actor===a).map(e=>e.id);
   if(s.q[a].some(e=>e.actor!==a)||JSON.stringify(actual)!==JSON.stringify(expected))return false;
  }
  return true;
 };
 const valid=(s,a,t)=>{
  if(!invariant(t)||s.closed.some((v,i)=>v&&!t.closed[i]))return false;
  const expected=step(s,a);
  return key(t)===key(expected);
 };
 function step(s,a){
  const t=JSON.parse(key(s));
  if(a.kind==="close"){t.closed[a.actor]=true;return t;}
  if(a.kind==="send"){
   if(s.closed[a.actor]||s.q[a.actor].length>=cap||s.q.flat().length>=total||s.next>=max)return t;
   const e={id:t.next++,actor:a.actor};t.accepted.push(e);t.q[a.actor].push(e);return t;
  }
  if(a.kind==="deliver"){
   if(t.q[a.actor].length)t.delivered.push(t.q[a.actor].shift());
   return t;
  }
  throw Error("bad action");
 }
 const seen=new Set([key(initial)]),queue=[initial];let transitions=0,rejections=0;
 for(let i=0;i<queue.length;i++){
  const s=queue[i];if(!invariant(s))throw Error("state invariant");
  for(const actor of [0,1])for(const kind of ["send","close","deliver"]){
   const a={kind,actor},t=step(s,a);transitions++;
   if(kind==="send"&&t.next===s.next)rejections++;
   if(!valid(s,a,t))throw Error("transition invariant");
   if(!seen.has(key(t))){seen.add(key(t));queue.push(t);}
  }
 }
 let s=initial;for(const actor of [0,0,1])s=step(s,{kind:"send",actor});
 const clone=x=>JSON.parse(key(x));
 const cases=[];
 let t=clone(s);t.delivered.push(t.q[0].pop());cases.push(["fifo-bypass",s,{kind:"deliver",actor:0},t]);
 t=clone(s);t.q[0].shift();cases.push(["lost-message",s,{kind:"deliver",actor:0},t]);
 t=clone(s);t.delivered.push(t.q[0][0]);cases.push(["duplicate-delivery",s,{kind:"deliver",actor:0},t]);
 t=clone(s);const e={id:t.next++,actor:0};t.accepted.push(e);t.q[0].push(e);cases.push(["over-capacity-admission",s,{kind:"send",actor:0},t]);
 const closed=step(s,{kind:"close",actor:0});t=clone(closed);t.closed[0]=false;cases.push(["reopen",closed,{kind:"close",actor:0},t]);
 t=clone(closed);t.q[0]=[];cases.push(["discard-on-close",closed,{kind:"close",actor:0},t]);
 for(const [name,from,a,to] of cases)if(valid(from,a,to))throw Error("surviving mutant "+name);
 return {actors:2,maxAdmissions:max,perActorCapacity:cap,aggregateCapacity:total,states:seen.size,transitions,rejectedSends:rejections,negativeControls:cases.map(x=>x[0])};
}
console.log(JSON.stringify(checkMailboxModel(),null,2));
