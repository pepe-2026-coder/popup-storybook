'use strict';
// The decoder computes the original motion, including IK, swaps and occlusion.
// Aliases disambiguate two instances that share one image without changing its bounds.
function rigIndex(data) {
  const shots=structuredClone(data.shots),ratios={...data.ratios},aliases=new Map(),cast=new Map();
  const indices=shots.map((s,i)=>{
    const items=new Map(), groups=new Map();
    for(const [j,l] of (s.layers||[]).entries()){
      const rig=l.rigName||'',nodes=l.skeleton?.nodes||[l],group=String(j);
      const ids=new Map(nodes.map((n,k)=>[n.name,group+'.'+k]));
      if(rig){
        groups.set(group,rig);
        if(!cast.has(rig))cast.set(rig,[]);
        cast.get(rig).push({i,group});
      }
      for(const [k,n] of nodes.entries()){
        const id=group+'.'+k,name=rig?n.name:String(n.asset||'图层').replace(/^@/,'');
        const item={id,group,rig,name,index:k,mirror:!!l.flip,h:n.h,asset:n.asset,source:j,actor:l.actor,stack:n.stack??l.stack??0,limits:n.limits,
          order:n.order??0,parent:rig&&n.parent?ids.get(n.parent)||'':'',pivot:n.pivot||[.5,0],
          hidden:!!n.hidden,flip:!!l.flip!==!!(rig&&n.flip),at:n.at,skinTo:n.skinTo,attach:l.attach};
        items.set(id,item);
        for(const prop of ['asset','open','closed']){
          const orig=n[prop];
          if(typeof orig!=='string'||!(orig in ratios))continue;
          let tag='~lab'+aliases.size;
          while(Object.hasOwn(ratios,tag))tag+='~';
          ratios[tag]=ratios[orig];aliases.set(tag,{item,orig});n[prop]=tag;
        }
      }
    }
    const owned=new Map(),props=new Map();
    for(const j of groups.keys()){
      const rig=s.layers[j],roles=new Set((rig.skeleton.ik||[]).map(k=>k.grip?.role).filter(Boolean));
      const extra=[],held=[];
      for(const [k,layer] of s.layers.entries()){
        if(!layer.skeleton&&layer.rigOwner&&layer.rigOwner===rig.role){
          extra.push(k);items.get(k+'.0').owner=j;
        }else if(roles.has(layer.role))held.push(k);
      }
      owned.set(j,extra);props.set(j,held);
    }
    return {items,groups,owned,props,changes:{},order:[],undo:[],frame:Math.floor((s._frames-1)*.5)};
  });
  return {shots,ratios,aliases,indices,cast};
}
const clamp=(x,a,b)=>Math.min(b,Math.max(a,x)),rad=Math.PI/180;
const identity=[1,0,0,0];
function applyPose([c,s,x,y],[u,v]){return [u*c-v*s+x,u*s+v*c+y]}
function joint(q,[u,v]){
  return [0,1].map(k=>(1-v)*((1-u)*q[3][k]+u*q[2][k])+v*((1-u)*q[0][k]+u*q[1][k]));
}
function follow(item,edits){return item.rig||item.driver?item.parent:(edits[item.id]?.parent??item.parent)}
// Separate authoring data from pose offsets. Bound parts never receive
// translations, scales or pivot corrections after the native solve.
function restOf(n,edits){
  const b=edits['bind:'+n.id]||{};
  return {at:[b.bx??n.at?.[0]??0,b.by??n.at?.[1]??0],pivot:[b.u??n.pivot[0],b.v??n.pivot[1]],h:n.h*(b.scale??100)/100};
}
function trialMoves(idx,d){
  const moves=[];
  for(const n of idx.items.values()){
    const e=d[n.id];
    if(n.driver&&e)moves.push([n.source,e,null]);
    if(!n.rig)continue;
    if(e?.angle)moves.push([n.source,{angle:e.angle},n.name]);
    if(d['bind:'+n.id])moves.push([n.source,restOf(n,d),n.name,n.index]);
  }
  for(const j of idx.groups.keys()){
    const e=d['actor:'+j];if(!e)continue;
    const shift={x:e.x,y:e.y,units:e.units};
    for(const k of [+j,...idx.owned.get(j),...(e.carry?idx.props.get(j):[])]){
      moves.push([k,shift,null]);
    }
  }
  return moves;
}
function trialShot(shot,moves,cam){
  const src=structuredClone(shot);
  const offset=(v,delta,base=0,scale=1)=>Array.isArray(v)?
    v.map(row=>[row[0],row[1]*scale+delta,...row.slice(2)]):(v??base)*scale+delta;
  for(const [j,e,name,index] of moves){
    const l=src.layers[j],px=e.units||cam/1080;
    if(index!=null){
      const node=l.skeleton.nodes[index];node.at=e.at;node.pivot=e.pivot;node.h=e.h;continue;
    }
    if(name!==null){
      const tracks=l.skeleton.tracks??={};
      tracks[name]=offset(tracks[name],e.angle||0);continue;
    }
    if(e.x)l.x=offset(l.x,e.x*px);
    if(e.y)l.y=offset(l.y,-e.y*px);
    if(e.angle)l.lean=offset(l.lean,e.angle);
    if(e.scale!=null)l.h=offset(l.h,0,1,e.scale/100);
  }
  return src;
}
function bindDelta(n,card,rest){
  const [tl,tr,,bl]=card.q,side=n.mirror?-1:1;
  const h=Math.max(.0001,Math.hypot(tl[0]-bl[0],tl[1]-bl[1]));
  const w=Math.max(.0001,Math.hypot(tr[0]-tl[0],tr[1]-tl[1]));
  const x=tl.map((v,i)=>(tr[i]-v)/w*(n.flip?-1:1)*side);
  const y=tl.map((v,i)=>(v-bl[i])/h);
  const det=x[0]*y[1]-x[1]*y[0],a=(n.local||0)*rad;
  return (dx,dy)=>{
    if(Math.abs(det)<.001)return rest.at;
    const u=(dx*y[1]-dy*y[0])*rest.h/h/det,v=(dy*x[0]-dx*x[1])*rest.h/h/det;
    return [rest.at[0]+u*Math.cos(a)+v*Math.sin(a),rest.at[1]-u*Math.sin(a)+v*Math.cos(a)];
  };
}
function canParent(item,parent,items,edits){
  const seen=new Set([item.id]);
  for(let next=parent;next;){
    if(seen.has(next)||!items.has(next))return false;
    seen.add(next);next=follow(items.get(next),edits);
  }
  return true;
}
function projectPose(cards,aliases,idx,original){
  const edits=original?{}:idx.changes,order=original?[]:idx.order;
  const raw=new Map(),matrices=new Map(),poses=new Map();
  for(const [rank,card] of cards.entries()){
    const entry=aliases.get(card.asset);
    if(!entry)continue;
    card.asset=entry.orig;card.item=entry.item;card.item.rank=rank;
    if(!raw.has(entry.item.id)||!card.front)raw.set(entry.item.id,card);
  }
  function resolve(id,seen=new Set()){
    if(!id||!idx.items.has(id)||seen.has(id))return identity;
    if(matrices.has(id))return matrices.get(id);
    seen.add(id);
    const n=idx.items.get(id),source=edits[id]||{},card=raw.get(id);
    const edit=n.driver||n.rig?{}:source;
    const parent=follow(n,edits),m=resolve(parent,seen);
    if(!card)return m;
    const pivot=joint(card.q,n.rig?restOf(n,edits).pivot:[edit.u??n.pivot[0],edit.v??n.pivot[1]]);
    if(n.rig||n.driver){
      poses.set(id,{p:pivot,angle:0,parent,card,item:n,edit});
      matrices.set(id,identity);return identity;
    }
    const p=applyPose(m,pivot),theta=(edit.angle||0)*rad,z=(edit.scale??100)/100;
    const c=z*Math.cos(theta),s=z*Math.sin(theta);
    const a=c*m[0]-s*m[1],b=c*m[1]+s*m[0];
    const x=p[0]+(edit.x||0),y=p[1]+(edit.y||0);
    const mat=[a,b,x-a*pivot[0]+b*pivot[1],y-b*pivot[0]-a*pivot[1]];
    poses.set(id,{p:[x,y],angle:Math.atan2(b,a),parent,card,item:n,edit});
    matrices.set(id,mat);return mat;
  }
  for(const id of raw.keys())resolve(id);
  for(const card of cards){
    if(!card.item)continue;
    const id=card.item.id,m=matrices.get(id),edit=edits[id]||{};
    if(m&&m.some((x,i)=>Math.abs(x-identity[i])>1e-8)){
      card.q=card.q.map(pt=>applyPose(m,pt));
      if(card.front)card.front=card.front.map(pt=>applyPose(m,pt));
      card.shadow=0;
    }
    card.a*=edit.hide?0:(edit.alpha??100)/100;
  }
  if(order.length){
    const rank=new Map(order.map((k,i)=>[k,i]));
    cards.sort((a,b)=>(rank.get(a.item?.id)??-1)-(rank.get(b.item?.id)??-1));
  }
  return poses;
}
async function openLab(){
  const $=id=>document.getElementById(id),put=(id,s)=>{$(id).textContent=s};
  const bytes=id=>Uint8Array.from(atob($(id).textContent),c=>c.charCodeAt(0));
  const data=await new Response(new Blob([bytes('storyBytes')]).stream().pipeThrough(new DecompressionStream('gzip'))).json();
  const wasm=(await WebAssembly.instantiate(bytes('moduleBytes'),{})).instance.exports;
  const decoder=new TextDecoder(),encoder=new TextEncoder();
  const read=p=>{
    const obj=JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer,p,wasm.len())));
    if(obj.error)throw Error(obj.error);return obj;
  };
  const {indices,shots,cast,aliases,ratios}=rigIndex(data),fps=data.fps;
  const screen=$('screen'),ctx=screen.getContext('2d'),stage=document.createElement('canvas');
  let scene=0,idx,sel='',group='',paint,poses=new Map(),raw=[],visible=[],list=[],art,report={},signature='',currentInit='';
  let tool='pose',original=false,depth=false,guides=true,drag=null,handle=null,zoom=1,pan=[0,0],rate=0;
  let width=0,height=0,dpr=1,unit=1,cam=3.6,timer=0,notice='',playing=false,t0=0,f0=0;
  const notes=[],buttons=new Map(),el=(type,name)=>{const e=document.createElement(type);e.textContent=name;return e};
  const label=n=>n?(n.rig?n.rig+' · '+n.name:n.name+' #'+(n.source+1)):'—';
  const snapshot=()=>structuredClone({changes:idx.changes,order:idx.order,sel,tool});
  const owner=n=>n?.rig?n.group:n?.owner;
  const editId=()=>tool==='actor'?'actor:'+owner(chosen()):tool==='bind'?'bind:'+sel:sel;
  const edited=()=>idx.changes[editId()]||{};
  const edit=()=>idx.changes[editId()]??={};
  const chosen=()=>idx.items.get(sel);
  const names=()=>Array.from(idx.items.values());
  function notify(s){notice=s;clearTimeout(timer);timer=setTimeout(()=>{notice='';status()},2100);status()}
  function status(){
    const warnings=[],held=[];
    for(const [j,r] of Object.entries(report)){
      const name=idx.groups.get(j)||'';
      const limited=Object.entries(r.joints).filter(([k,v])=>v.limited).map(([k])=>k);
      if(limited.length)warnings.push(name+' · '+limited.join('、')+' 已限位');
      for(const k of r.ik){
        if(k.clamped)warnings.push(k.end+' 够不到握点');
        else held.push(k.end+(k.weight<.999?' 过渡中':' 已跟随'));
      }
    }
    put('status',original?'原始姿势':notice||warnings.join(' · ')||held.join('　')||(idx.driver?'拖动碗试摆 · 当前已松手':''));
    $('status').style.color=warnings.length?'#ffd194':'#e2fff5';
  }
  function push(){
    idx.undo.push(snapshot());if(idx.undo.length>80)idx.undo.shift();
    $('undo').disabled=false;
  }
  function restore(s){
    idx.changes=structuredClone(s.changes);idx.order=s.order.slice();select(s.sel,s.tool);render();
  }
  // A prop placement is changed before decoding. The exact native solver drives the arms.
  function init(){
    const d=original?{}:idx.changes;
    const moves=trialMoves(idx,d);
    const sig=scene+JSON.stringify(moves);
    if(sig===currentInit)return;
    const src=trialShot(shots[scene],moves,cam);
    const b=encoder.encode(JSON.stringify({shots:[src],fps,ratios})),ptr=wasm.alloc(b.length);
    if(!ptr)throw Error('分镜超出解码器限制');
    new Uint8Array(wasm.memory.buffer,ptr,b.length).set(b);
    read(wasm.init(ptr,b.length));currentInit=sig;
  }
  const adapter={get memory(){return wasm.memory},len:()=>wasm.len(),scene(_,t){
    init();report=read(wasm.pose(0,t));return wasm.scene(0,t);
  }};
  function inspect(state,parts){
    art=parts;cam=state.cam.span;
    for(const n of idx.items.values()){
      const info=report[n.group]?.joints[n.name];
      if(info)n.local=info.local;
    }
    poses=projectPose(state.cards,aliases,idx,original);
    raw=state.cards;
    list=Array.from(new Set(raw.map(c=>c.item?.id).filter(Boolean)));
    const mode=$('mode').value;
    if(mode!=='stage'||shots[scene].study){
      state.backdrop='#465556';
      state.cards=state.cards.filter(c=>c.item&&(mode==='stage'||(mode==='part'?c.item.id===sel:c.item.group===group)));
      for(const c of state.cards)c.shadow=0;
    }
    visible=state.cards.filter(c=>c.item&&c.a>.005);
  }
  function pos([x,y]){return [(x-960)*unit+width/2+pan[0],(y-540)*unit+height/2+pan[1]]}
  function world([x,y]){return [(x-pan[0]-width/2)/unit+960,(y-pan[1]-height/2)/unit+540]}
  function draw(){
    unit=Math.min(width/1920,height/1080)*zoom;
    ctx.setTransform(dpr,0,0,dpr,0,0);
    ctx.fillStyle='#10191a';ctx.fillRect(0,0,width,height);
    ctx.drawImage(stage,...pos([0,0]),1920*unit,1080*unit);
    handle=null;
    if(!guides||original)return;
    const stroke=(points,col,w=1.6,dash=[])=>{
      ctx.beginPath();for(const [i,p] of points.entries())i?ctx.lineTo(...p):ctx.moveTo(...p);
      ctx.strokeStyle=col;ctx.lineWidth=w;ctx.setLineDash(dash);ctx.stroke();ctx.setLineDash([]);
    };
    function dot(pt,r,col){
      ctx.beginPath();ctx.arc(...pt,r,0,Math.PI*2);ctx.fillStyle=col;ctx.fill();ctx.strokeStyle='#123335';ctx.lineWidth=1.8;ctx.stroke();
    }
    const ids=new Set(visible.map(c=>c.item.id));
    const active=[...poses.values()].filter(p=>ids.has(p.item.id)&&(p.item.group===group||p.item.id===sel||(chosen()?.driver&&report[p.item.group]?.ik.length)));
    for(const v of active){
      const parent=poses.get(v.parent);
      if(!parent||!ids.has(v.parent))continue;
      const edge=[pos(parent.p),pos(v.p)];
      stroke(edge,'#19373bb0',4);stroke(edge,'#91efd4',1.7);
    }
    for(const v of active)dot(pos(v.p),4,'#abffe4');
    const target=poses.get(sel);
    if(!target||!ids.has(sel))return;
    const q=target.card.q.map(pos),center=pos(target.p);
    stroke([...q,q[0]],'#152b32c9',2.5,[6,4]);stroke([...q,q[0]],'#ffde91',1.4,[6,4]);
    dot(center,5.7,'#ffce76');
    if(tool!=='pose'||(target.item.limits&&target.item.limits[0]===target.item.limits[1]))return;
    const base=target.item.rig?Math.atan2(q[1][1]-q[0][1],q[1][0]-q[0][0]):target.item.driver?(edited().angle||0)*rad:target.angle;
    let a=base-Math.PI/2;
    if(center[1]<62)a+=Math.PI;
    handle=[center[0]+Math.cos(a)*49,center[1]+Math.sin(a)*49];
    stroke([center,handle],'#273b40',3.5);stroke([center,handle],'#ffd17a');
    dot(handle,8,'#ffcd72');dot(handle,3,'#183937');
  }
  function resize(){
    width=screen.clientWidth;height=screen.clientHeight;dpr=Math.min(2,window.devicePixelRatio||1);
    screen.width=Math.round(width*dpr);screen.height=Math.round(height*dpr);if(idx)draw();
  }
  function resetView(){zoom=1;pan=[0,0];put('zoom','100%');draw()}
  function zoomTo(z,where=[width/2,height/2]){
    const f=clamp(z,.35,6)/zoom;zoom*=f;
    pan=pan.map((v,k)=>v*f+(where[k]-[width/2,height/2][k])*(1-f));
    put('zoom',Math.round(zoom*100)+'%');draw();
  }
  function focus(whole){
    const pts=raw.filter(c=>c.item&&(whole?c.item.group===group:c.item.id===sel)).flatMap(c=>c.q);
    if(!pts.length)return;
    const [x,y]=[0,1].map(k=>pts.map(p=>p[k]));
    const l=Math.min(...x),t=Math.min(...y),r=Math.max(...x),b=Math.max(...y);
    const scale=Math.min(width/1920,height/1080);
    zoom=clamp(.78*Math.min(width/Math.max(r-l,1),height/Math.max(b-t,1))/scale,.35,6);
    pan=[(960-(l+r)/2)*scale*zoom,(540-(t+b)/2)*scale*zoom];put('zoom',Math.round(zoom*100)+'%');draw();
  }
  function layerList(){
    const key=[scene,depth,group,list.join(','),Object.keys(idx.changes).join(','),names().map(n=>idx.changes[n.id]?.hide?1:0).join('')].join('|');
    if(signature!==key){
      const box=$('layers'),scroll=box.scrollTop;box.replaceChildren();signature=key;
      function add(n){
        const b=el('button',''),e=idx.changes[n.id]||idx.changes['bind:'+n.id]||idx.changes['actor:'+owner(n)];
        b.dataset.id=n.id;
        b.className=(n.rig?'rig':'loose')+(e?' edited':'')+(!poses.has(n.id)||e?.hide?' off':'');
        const st=Array.isArray(n.stack)?'曲线':n.stack;
        b.append(el('span',depth?label(n):n.rig?n.name:n.name+' #'+(n.source+1)),
          el('small',e?.hide?'隐':!poses.has(n.id)?'—':(e?'* ':'')+st));
        b.title=label(n)+' · '+n.asset+(n.flip?' · 镜像':'');
        b.onclick=()=>{pause();select(n.id);render()};box.append(b);
      }
      const section=s=>{const h=el('div',s);h.className='section';box.append(h)};
      if(depth){
        section('画面最前方 ↓ 原始层级');
        [...list].reverse().forEach(id=>add(idx.items.get(id)));
      }else{
        for(const [j,name] of [...idx.groups].sort(([a],[b])=>Number(b===group)-Number(a===group))){
          section(name+' · '+names().filter(n=>n.group===j).length+' 个节点');names().filter(n=>n.group===j).forEach(add);
        }
        section('独立纸片与道具');
        names().filter(n=>!n.rig).sort((a,b)=>Number(!!b.driver)-Number(!!a.driver)||list.indexOf(b.id)-list.indexOf(a.id)).forEach(add);
      }
      box.scrollTop=scroll;
    }
    for(const b of $('layers').querySelectorAll('button'))b.classList.toggle('sel',b.dataset.id===sel);
    put('count',list.length+' 件');
  }
  const fields=[['bx','接点 X',-1,1,0,''],['by','接点 Y',-1,1,0,''],['angle','旋转',-180,180,0,'°'],['x','水平',-1000,1000,0,''],['y','垂直',-800,800,0,''],['scale','大小',25,240,100,'%'],['alpha','透明',0,100,100,'%'],['u','轴 X',0,100,50,'%'],['v','轴 Y',0,100,0,'%']];
  function setRest(x,y){
    const n=chosen(),zero=Math.hypot(...n.at)<1e-6;
    if(!zero&&Math.hypot(x,y)<.001){notify('连接点不能与父关节重合');return}
    const e=edit();e.bx=clamp(+x.toFixed(5),-12,12);e.by=clamp(+y.toFixed(5),-12,12);
  }
  function change(key,value){
    const n=chosen();
    if(n.rig&&tool==='pose'&&!['angle','hide','alpha'].includes(key))return;
    if(tool==='bind'&&(key==='bx'||key==='by')){
      const {at}=restOf(n,idx.changes);setRest(key==='bx'?value:at[0],key==='by'?value:at[1]);
    }else{
      const e=edit();
      if(n.driver||tool==='actor')e.units??=cam/1080;
      if(tool==='actor')e.carry=$('carry').checked;
      e[key]=value;
    }
    render();
  }
  for(const [key,caption,min,max] of fields){
    const label=el('label',caption),range=document.createElement('input'),out=el('output','');
    Object.assign(range,{type:'range',id:key,min,max,step:(key==='bx'||key==='by') ? 0.001 : 1});range.setAttribute('aria-label',caption);out.id=key+'V';
    label.append(range,out);$('sliders').append(label);
    let sliding=false;
    range.oninput=()=>{if(range.disabled)return;if(!sliding){pause();push();sliding=true}change(key,+range.value/(['u','v'].includes(key)?100:1))};
    range.onchange=range.onblur=()=>{sliding=false};
  }
  function select(id,requested='pose'){
    const next=idx.items.get(id);
    tool=(requested==='bind'&&next?.rig)||(requested==='actor'&&owner(next)!=null)?requested:'pose';
    sel=id;const n=chosen();group=n?.group||'';
    for(const [name,b] of buttons)b.classList.toggle('active',name===n?.rig);
    $('bindFlag').hidden=tool!=='bind';$('view').classList.toggle('binding',tool==='bind');
    $('props').hidden=!n;if(!n){put('selected','本幕没有分件');put('info','');return}
    const parents=$('parent');parents.replaceChildren(new Option('无 · 独立运动',''));
    for(const item of names()){
      if(canParent(n,item.id,idx.items,idx.changes))parents.add(new Option(label(item),item.id));
    }
    parents.value=follow(n,idx.changes);parents.disabled=!!n.rig||!!n.driver;
    $('rigTools').hidden=owner(n)==null;
    for(const m of ['bind','actor','pose']){
      const control=$(m+'Mode');control.hidden=m==='bind'&&!n.rig;
      control.classList.toggle('active',m===tool);control.setAttribute('aria-pressed',String(m===tool));
    }
    $('carryOptions').hidden=tool!=='actor'||!idx.props.get(owner(n))?.length;
    if(tool==='actor')$('carry').checked=edited().carry??true;
    $('parent').hidden=$('parentLabel').hidden=tool!=='pose';
    $('visible').hidden=$('depthTools').hidden=tool!=='pose';
    put('reset',tool==='pose'?'复位部件':tool==='bind'?'还原此接点':'还原整偶位置');
    put('selected',tool==='actor'?idx.groups.get(owner(n))+' · 整偶':label(n));
    put('reason',tool==='bind'?'仅调校本幕。接点坐标以纸偶高度为单位，右、上为正。调好后切回演出试摆。':
      tool==='actor'?'拖动纸偶或用方向键移动整组，偏移应用于本幕。场景和其他角色保持原位。':n.driver?'牵引道具 · 拖动会让引擎重新求解手臂。':n.rig?
      '拖动部件可绕接点转动，左右键微调。改变接点请用绑定调校。握持时手臂由道具牵引。':
      '独立纸片。临时跟随仅用于本页试摆，一体绘制的图案无法单独弯曲。');
  }
  for(const m of ['pose','actor','bind'])$(m+'Mode').onclick=()=>{
    pause();select(sel,m);render();
  };
  $('carry').onchange=()=>{if(tool==='actor'){push();edit().carry=$('carry').checked;render()}};
  function properties(){
    const n=chosen();if(!n)return;
    const e=edited(),pose=poses.get(sel);
    const span=n.limits?n.limits.join('° 至 ')+'°':'未设限位';
    const info=[pose?.card.asset||n.asset, n.rig?'局部角 '+(n.local??0).toFixed(1)+'° · '+span:
      n.driver?'握点 '+Object.keys(n.anchors).join(' / '):'独立图层'+(n.flip?' · 镜像':'')];
    const rest=restOf(n,original?{}:idx.changes);
    $('boneInfo').hidden=owner(n)==null;
    $('boneInfo').classList.toggle('binding',tool==='bind');
    if(tool==='actor'){
      const j=owner(n);
      info.splice(0,info.length,idx.groups.get(j)+' · '+names().filter(v=>v.group===j).length+' 个节点 · '+idx.owned.get(j).length+' 件随身纸片');
      put('boneInfo','整组平移 · 保持骨长');
    }else if(n.rig){
      const length=(Math.hypot(...rest.at)*100).toFixed(2)+'%';
      const fixed=n.limits&&n.limits[0]===n.limits[1];
      put('boneInfo',(tool==='bind'?'可改接点':fixed?'固定关节':'骨长锁定')+' · '+(n.parent?'距父骨 ':'距原点 ')+length+' 身高');
    }else if(n.owner!=null)put('boneInfo','随 '+idx.groups.get(n.owner)+' 整体移动');
    if(!pose)info.push(n.hidden?'辅助骨，无可见纸片':'此帧未出场');
    if(n.rig&&n.limits&&report[group]?.joints[n.name]?.limited)info.push('已由引擎限制角度');
    if(n.rig&&e.angle)info.push('旋转为增量请求，以上方实际局部角为准');
    put('info',info.join('\n'));
    put('visible',e.hide?'显示':'隐藏');
    const i=list.indexOf(sel);$('front').disabled=i<0||i===list.length-1;$('back').disabled=i<=0;
    for(const [key,caption,min,max,def,suffix] of fields){
      const pivot=key==='u'||key==='v';
      const value=pivot?Math.round((e[key]??n.pivot[key==='u'?0:1])*100):Math.round(e[key]??def);
      const binding=key==='bx'||key==='by',axis=key==='bx'?0:1;
      const enabled=tool==='actor'?['x','y'].includes(key):tool==='bind'?binding||pivot||key==='scale':
        n.rig?key==='alpha'||key==='angle':!binding&&!(pivot&&n.driver);
      const range=$(key);
      range.closest('label').hidden=!enabled;
      range.disabled=!enabled||(key==='angle'&&!!n.limits&&n.limits[0]===n.limits[1]);
      if(binding){
        const extent=Math.max(1,Math.ceil(Math.abs(rest.at[axis])));
        range.min=-extent;range.max=extent;
      }
      range.value=binding?rest.at[axis]:value;
      put(key+'V',binding?rest.at[axis].toFixed(3):value+suffix);
    }
  }
  function render(){
    const sh=data.shots[scene];idx.frame=clamp(Math.round(idx.frame),0,sh._frames-1);
    paint(sh._first+idx.frame,false);draw();layerList();properties();status();
    $('seek').value=idx.frame;
    put('time',(idx.frame/fps).toFixed(2)+' s · '+(idx.frame+1)+' / '+sh._frames+' 帧');
    $('undo').disabled=!idx.undo.length;
  }
  function activate(i,g){
    pause();scene=i;idx=indices[i];$('scene').value=i;$('seek').max=shots[i]._frames-1;
    $('mode').value='stage';notice='';signature='';
    group=g??idx.groups.keys().next().value;
    const n=names().find(n=>n.group===group&&n.name==='头')||names().find(n=>n.group===group)||names()[0];
    select((!g&&idx.driver)||n?.id||'');resetView();render();
    if(g)focus(true);
  }
  for(const [i,s] of shots.entries()){
    const rows=indices[i],drivers=new Set();
    for(const layer of s.layers||[])for(const k of layer.skeleton?.ik||[])if(k.grip)drivers.add(k.grip.role);
    for(const n of rows.items.values()){
      const layer=s.layers[n.source];
      if(!n.rig&&layer.anchors&&drivers.has(layer.role)){
        n.driver=true;n.anchors=layer.anchors;rows.driver??=n.id;
      }
    }
    $('scene').add(new Option(String(i+1).padStart(2,'0')+' · '+(s.label||s.sid||'分镜'),i));
  }
  for(const [name,hits] of cast){
    const b=el('button',name);buttons.set(name,b);$('cast').append(b);
    b.title=hits.length+' 次出场 · 点击聚焦';
    b.onclick=()=>{const h=hits.find(v=>v.i===scene)||hits[0];activate(h.i,h.group)};
  }
  function pause(){playing=false;put('play','播放');cancelAnimationFrame(rate)}
  function tick(t){
    if(!playing)return;
    const f=(f0+Math.floor((t-t0)*fps*Number($('rate').value)/1000))%shots[scene]._frames;
    if(f!==idx.frame){idx.frame=f;render()}rate=requestAnimationFrame(tick);
  }
  function play(){if(playing){pause();return}playing=true;put('play','暂停');t0=performance.now();f0=idx.frame;rate=requestAnimationFrame(tick)}
  $('rate').onchange=()=>{t0=performance.now();f0=idx.frame};
  $('play').onclick=play;
  $('scene').onchange=()=>activate(Number($('scene').value));
  $('seek').oninput=()=>{pause();idx.frame=Number($('seek').value);render()};
  $('prev').onclick=()=>{pause();idx.frame--;render()};
  $('next').onclick=()=>{pause();idx.frame++;render()};
  $('undo').onclick=()=>{pause();if(idx.undo.length)restore(idx.undo.pop())};
  $('clear').onclick=()=>{pause();push();idx.changes={};idx.order=[];select(sel);render();resetView()};
  $('reset').onclick=()=>{pause();push();delete idx.changes[editId()];if(tool==='pose'&&idx.order.includes(sel)){idx.order=idx.order.filter(id=>id!==sel);idx.order.splice(chosen().rank,0,sel)}select(sel,tool);render()};
  $('visible').onclick=()=>{pause();push();change('hide',!edited().hide)};
  $('parent').onchange=()=>{push();change('parent',$('parent').value);select(sel)};
  function reorder(delta){
    const i=list.indexOf(sel);if(i<0||!list[i+delta])return;
    pause();push();idx.order=list.slice();
    [idx.order[i],idx.order[i+delta]]=[idx.order[i+delta],idx.order[i]];
    depthMode(true);render();
  }
  $('front').onclick=()=>reorder(1);$('back').onclick=()=>reorder(-1);
  function depthMode(on){depth=on;$('byRig').classList.toggle('active',!depth);$('byDepth').classList.toggle('active',depth);layerList()}
  $('byRig').onclick=()=>depthMode(false);$('byDepth').onclick=()=>depthMode(true);
  $('guides').onclick=()=>{guides=!guides;$('guides').classList.toggle('active',guides);draw()};
  $('mode').onchange=()=>{render();if($('mode').value!=='stage')focus($('mode').value==='rig');else resetView()};
  $('in').onclick=()=>zoomTo(zoom*1.25);$('out').onclick=()=>zoomTo(zoom/1.25);
  $('fit').onclick=resetView;$('focus').onclick=()=>focus(false);
  const compare=on=>{original=on;$('original').classList.toggle('active',on);render()};
  $('original').onpointerdown=e=>{$('original').setPointerCapture(e.pointerId);compare(true)};
  $('original').onlostpointercapture=()=>compare(false);
  $('original').onkeydown=e=>{if(e.key===' ')compare(true)};
  $('original').onkeyup=()=>compare(false);
  function hit(pt){
    for(const c of [...visible].reverse()){
      const q=c.q;
      let u=.5,v=.5;
      for(let k=0;k<4;k++){
        const at=joint(q,[u,v]),delta=[pt[0]-at[0],pt[1]-at[1]];
        const [a,b]=joint(q,[u+1,v]).map((x,i)=>x-at[i]),[x,y]=joint(q,[u,v+1]).map((x,i)=>x-at[i]);
        const det=a*y-b*x;if(Math.abs(det)<.01){u=-1;break}
        u+=(delta[0]*y-delta[1]*x)/det;v+=(delta[1]*a-delta[0]*b)/det;
      }
      if(!(u>=0&&v>=0&&u<1&&v<=1))continue;
      const tex=art.get(c.asset)();
      if(tex.getContext('2d').getImageData(Math.floor(tex.width*u),Math.floor(tex.height*(1-v)),1,1).data[3]>28)return c.item.id;
    }
  }
  const point=e=>{const r=screen.getBoundingClientRect();return [e.clientX-r.left,e.clientY-r.top]};
  const distance=(a,b)=>Math.hypot(a[0]-b[0],a[1]-b[1]);
  screen.onwheel=e=>{e.preventDefault();zoomTo(zoom*Math.exp(-.001*e.deltaY),point(e))};
  screen.onpointerdown=e=>{
    if(drag||original)return;
    pause();screen.focus({preventScroll:true});
    const start=point(e);let type='pan',id;
    if(!e.shiftKey&&e.button===0){
      if(handle&&distance(start,handle)<14){id=sel;type='rotate'}
      else{
        id=guides&&poses.has(sel)&&distance(pos(poses.get(sel).p),start)<9?sel:null;
        if(!id&&guides)id=[...poses.values()].find(v=>v.item.group===group&&distance(pos(v.p),start)<8)?.item.id;
        if(!id)id=hit(world(start));
        if(id)type='move';
      }
    }
    if(id&&id!==sel){
      const next=idx.items.get(id);
      if(tool==='actor'&&owner(next)===owner(chosen()))id=sel;
      else {select(id,owner(next)===owner(chosen())?tool:'pose');render()}
    }
    const n=chosen(),v=poses.get(sel);
    if(id&&n?.rig&&tool==='pose'){
      if(n.limits&&n.limits[0]===n.limits[1]){
        notify('固定关节 · 移动整个角色请选「移动整偶」');return;
      }
      type='rotate';
    }
    if(id&&tool==='bind')type='bind';
    drag={pointer:e.pointerId,start,type,pan,base:{...edited()},p:poses.get(sel)?.p,moved:false};
    if(type==='bind')drag.delta=bindDelta(n,v.card,restOf(n,idx.changes));
    screen.setPointerCapture(e.pointerId);
  };
  screen.onpointermove=e=>{
    if(!drag||drag.pointer!==e.pointerId)return;
    const {type,start,base,p}=drag,here=point(e),dx=here[0]-start[0],dy=here[1]-start[1];
    if(!drag.moved&&distance(here,start)<2)return;
    if(type==='pan'){pan=[drag.pan[0]+dx,drag.pan[1]+dy];draw();return}
    if(!drag.moved)push();drag.moved=true;
    if(type==='rotate'){
      const center=pos(p),[x,y]=center;
      const da=distance(start,center)<12?dx*.5:
        (Math.atan2(here[1]-y,here[0]-x)-Math.atan2(start[1]-y,start[0]-x))/rad;
      const sign=chosen().rig&&chosen().mirror?-1:1;
      const angle=(base.angle||0)+sign*((da+540)%360-180);
      change('angle',Math.round(clamp(angle,-180,180)));
    }else if(type==='bind'){
      setRest(...drag.delta(dx/unit,dy/unit));render();
    }else if(!chosen().rig||tool==='actor'){
      const a=edit();if(chosen().driver||tool==='actor')a.units??=cam/1080;
      if(tool==='actor')a.carry=$('carry').checked;
      a.x=Math.round((base.x||0)+dx/unit);a.y=Math.round((base.y||0)+dy/unit);render();
    }
  };
  screen.onlostpointercapture=()=>{drag=null};
  document.addEventListener('keydown',e=>{
    if(/INPUT|SELECT|TEXTAREA/.test(e.target.tagName)||!idx)return;
    if(e.key===' '&&e.target.tagName!=='BUTTON'){e.preventDefault();play()}
    if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='z'){e.preventDefault();$('undo').click()}
    if(!e.key.startsWith('Arrow')||!sel)return;
    e.preventDefault();pause();
    const key=['ArrowLeft','ArrowRight'].includes(e.key)?'x':'y';
    const step=(e.shiftKey?10:1)*(['ArrowLeft','ArrowUp'].includes(e.key)?-1:1);
    if(tool==='pose'&&chosen().rig){
      if($('angle').disabled){notify('固定关节');return}
      push();change('angle',clamp((edited().angle||0)+step,-180,180));
    }else if(tool==='bind'){
      const {at}=restOf(chosen(),idx.changes);push();
      change(key==='x'?'bx':'by',key==='x'?at[0]+step*.001:at[1]-step*.001);
    }else {push();change(key,(edited()[key]||0)+step)}
  });
  function entry(){
    const n=chosen(),s=shots[scene];
    return {scene:s.sid,index:scene,frame:idx.frame,seconds:idx.frame/fps,object:label(n),asset:n?.asset,pose:snapshot(),issues:$('status').textContent};
  }
  $('record').onclick=()=>{
    pause();const row={...entry(),comment:$('memo').value.trim()};
    notes.push(row);$('memo').value='';
    const b=el('button',row.scene+' · '+(row.frame+1)+' 帧 / '+row.object+' '+row.comment);
    b.onclick=()=>{activate(row.index);push();idx.frame=row.frame;restore(row.pose)};
    $('notes').prepend(b);put('noteCount',notes.length+' 条');notify('已记录 · 点击记录可回看');
  };
  function download(blob,ext){
    const a=el('a','');a.href=URL.createObjectURL(blob);a.download=data.title+'-骨骼审查-'+shots[scene].sid+'-'+(idx.frame+1)+ext;
    a.click();setTimeout(()=>URL.revokeObjectURL(a.href),30000);
  }
  $('capture').onclick=()=>{pause();screen.toBlob(blob=>download(blob,'.png'))};
  $('save').onclick=()=>{
    const doc={project:data.project,title:data.title,fps,frameBase:0,notes,current:{...entry(),comment:$('memo').value},
      trials:indices.map((x,i)=>({scene:shots[i].sid,changes:x.changes,order:x.order,labels:Object.fromEntries([...x.items].map(([k,v])=>[k,label(v)]))})).filter(v=>v.order.length||Object.keys(v.changes).length)};
    download(new Blob([JSON.stringify(doc,null,2)],{type:'application/json'}),'.json');
  };
  put('book',data.title);document.title=data.title+' · 骨骼审查';
  const unbound=new Set(indices.flatMap(x=>[...x.items.values()].filter(n=>n.rig&&!n.limits).map(label)));
  put('summary',cast.size+' 个角色 · '+shots.length+' 幕 · '+fps+' 帧/秒 · '+unbound.size+' 个关节未设限位');
  paint=await window.createRenderer(stage,data,adapter,inspect);
  resize();new ResizeObserver(resize).observe(screen);
  activate(indices.findIndex(x=>x.driver)>=0?indices.findIndex(x=>x.driver):Math.max(0,indices.findIndex(x=>x.groups.size)));
}
openLab().catch(e=>{document.getElementById('status').textContent='载入失败 · '+e.message;console.error(e)});
