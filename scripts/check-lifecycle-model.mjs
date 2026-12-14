// Bounded abstract lifecycle model; not runtime refinement.
function lifecycleCheck(){
 const init={generation:[0,0],phase:[0,0],notices:[],stops:[],received:[]};
 const key=x=>JSON.stringify(x),clone=x=>JSON.parse(key(x));
 function inv(s){
  if(s.notices.length>2||s.phase.some(x=>x<0||x>2))return false;
  for(let a=0;a<2;a++){
   const g=s.generation[a],st=s.stops.filter(n=>n[0]===a),rc=s.received.filter(n=>n[0]===a),pend=s.notices.filter(n=>n[0]===a);
   if(g<0||g>2||pend.length!==Number(s.phase[a]===1))return false;
   if(st.length!==g+Number(s.phase[a]!==0)||rc.length!==g+Number(s.phase[a]===2))return false;
   if(st.some((n,i)=>n[1]!==i)||rc.some((n,i)=>n[1]!==i||key(n)!==key(st[i])))return false;
   if(pend.length&&key(pend[0])!==key(st[g]))return false;
  }
  return true;
 }
 function step(s,a){
  const t=clone(s);
  if(a.k==="pop"){if(t.notices.length){const n=t.notices.shift();t.phase[n[0]]=2;t.received.push(n);}return t;}
  const {i,g}=a;
  if(g!==s.generation[i])return t;
  if(a.k==="stop"&&s.phase[i]===0){const n=[i,g,a.kind];t.phase[i]=1;t.notices.push(n);t.stops.push(n);}
  if(a.k==="restart"&&s.phase[i]===2&&g<2){t.generation[i]++;t.phase[i]=0;}
  return t;
 }
 const seen=new Set([key(init)]),q=[init];let transitions=0;
 for(let j=0;j<q.length;j++){
  const s=q[j];if(!inv(s))throw Error("invariant");
  const actions=[{k:"pop"}];for(let i=0;i<2;i++)for(let g=0;g<3;g++)actions.push({k:"restart",i,g},{k:"stop",i,g,kind:0},{k:"stop",i,g,kind:1});
  for(const a of actions){let t=step(s,a);transitions++;if(!inv(t))throw Error("transition invariant");if(a.k!=="pop"&&a.g!==s.generation[a.i]&&key(t)!==key(s))throw Error("stale transition");if(!seen.has(key(t))){seen.add(key(t));q.push(t);}}
 }
 let s=step(init,{k:"stop",i:0,g:0,kind:1});
 const mutants=[];let t=clone(s);t.notices.push(t.notices[0]);mutants.push(["duplicate-notice",t]);
 t=clone(s);t.notices=[];mutants.push(["lost-notice",t]);
 t=clone(s);t.generation[0]++;t.phase[0]=0;mutants.push(["restart-before-receipt",t]);
 t=clone(s);t.notices[0][1]=2;mutants.push(["wrong-generation",t]);
 for(const [name,t] of mutants)if(inv(t))throw Error("surviving "+name);
 return {actors:2,maxGeneration:2,states:seen.size,transitions,negativeControls:mutants.map(x=>x[0])};
}
console.log(JSON.stringify(lifecycleCheck(),null,2));
