// Finite serial composition; not real runtime refinement.
function compositionCheck(){
 const initial={generation:[0,0],phase:[0,0],data:[],control:[],accepted:[],delivered:[],retired:[]};
 const key=s=>JSON.stringify(s),clone=s=>JSON.parse(key(s));
 const N=3,cap=2;
 function inv(s){
  if(s.data.length>cap||s.control.length>2||s.accepted.length>N)return false;
  const ids=[...s.data,...s.delivered,...s.retired].map(x=>x.id).sort((a,b)=>a-b);
  if(ids.length!==s.accepted.length||ids.some((x,i)=>x!==i))return false;
  if([...s.data,...s.delivered,...s.retired].some(e=>key(e)!==key(s.accepted[e.id])))return false;
  for(let a=0;a<2;a++){
   if(s.control.filter(e=>e.a===a).length!==Number(s.phase[a]===1))return false;
   if(s.data.some(e=>e.a===a&&(s.phase[a]!==0||e.g!==s.generation[a])))return false;
   if(s.control.some(e=>e.a===a&&e.g!==s.generation[a]))return false;
   for(let g=0;g<=s.generation[a];g++){
    const seen=[...s.delivered.filter(e=>e.a===a&&e.g===g),...s.retired.filter(e=>e.a===a&&e.g===g),...s.data.filter(e=>e.a===a&&e.g===g)].map(e=>e.id);
    const orig=s.accepted.filter(e=>e.a===a&&e.g===g).map(e=>e.id);
    if(key(seen)!==key(orig))return false;
   }
  }return true;
 }
 const actions=[{k:"next",last:false},{k:"next",last:true},{k:"budget"}];
 for(let a=0;a<2;a++)for(let g=0;g<=1;g++)for(const k of ["send","stop","restart"])actions.push({k,a,g});
 function step(s,x){
  const t=clone(s);
  if(x.k==="budget")return t;
  if(x.k==="next"){
   if(t.control.length){const n=t.control.shift();t.phase[n.a]=2;}
   else if(t.data.length){
    const ready=t.data.map((e,i)=>({e,i})).filter(({e,i})=>!t.data.slice(0,i).some(p=>p.a===e.a));
    const i=ready[x.last?ready.length-1:0].i;t.delivered.push(t.data.splice(i,1)[0]);
   }return t;
  }
  const {a,g}=x;if(g!==s.generation[a])return t;
  if(x.k==="send"&&s.phase[a]===0&&s.data.length<cap&&s.accepted.length<N){
   const e={id:t.accepted.length,a,g};t.accepted.push(e);t.data.push(e);
  }else if(x.k==="stop"&&s.phase[a]===0){
   t.phase[a]=1;t.control.push({a,g});t.retired.push(...t.data.filter(e=>e.a===a));t.data=t.data.filter(e=>e.a!==a);
  }else if(x.k==="restart"&&s.phase[a]===2&&g<1){t.generation[a]++;t.phase[a]=0;}
  return t;
 }
 function valid(s,x,t){
  if(!inv(t))return false;
  if(x.k==="budget"||("g" in x&&x.g!==s.generation[x.a]))return key(s)===key(t);
  if(x.k==="next"&&s.control.length)return key(t.data)===key(s.data)&&key(t.delivered)===key(s.delivered)&&key(t.control)===key(s.control.slice(1))&&t.phase[s.control[0].a]===2;
  return key(step(s,x))===key(t);
 }
 const seen=new Set([key(initial)]),q=[initial];let edges=0;
 for(let i=0;i<q.length;i++){const s=q[i];if(!inv(s))throw Error("state");for(const x of actions){const t=step(s,x);edges++;if(!valid(s,x,t))throw Error("transition");if(!seen.has(key(t))){seen.add(key(t));q.push(t);}}}
 let s=step(step(initial,{k:"send",a:0,g:0}),{k:"send",a:1,g:0});s=step(s,{k:"stop",a:0,g:0});
 const bad=[];
 let t=clone(s);t.delivered.push(t.data.shift());bad.push(["data-before-control",s,{k:"next",last:false},t]);
 t=clone(s);t.control.shift();bad.push(["lost-control",s,{k:"next",last:false},t]);
 t=clone(s);t.data=[];bad.push(["lost-data-on-budget",s,{k:"budget"},t]);
 t=clone(s);t.generation[0]=1;t.phase[0]=0;bad.push(["premature-restart",s,{k:"restart",a:0,g:0},t]);
 t=clone(s);t.data.push(t.retired[0]);bad.push(["retired-data-redelivery",s,{k:"next",last:false},t]);
 for(const [name,a,x,b] of bad)if(valid(a,x,b))throw Error("surviving mutant "+name);
 return {actors:2,generations:2,maxAdmissions:N,capacity:cap,states:seen.size,transitions:edges,negativeControls:bad.map(x=>x[0])};
}
console.log(JSON.stringify(compositionCheck(),null,2));
