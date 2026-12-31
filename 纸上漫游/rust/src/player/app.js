'use strict';
const $=id=>document.getElementById(id);
const paths={
 crop:'M6 2v14a2 2 0 0 0 2 2h14M2 6h14a2 2 0 0 1 2 2v14',
 assets:'M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z',
 books:'M3 4h4v16H3z M10 4v16 M14 5l4-1 4 15-4 1z',
 export:'M12 3v12m-5-5 5 5 5-5 M4 15v5h16v-5',
 folder:'M3 18V5h7l2 2h8v3 M3 19l3-8h16l-3 8z',
 wide:'M3 5h18v14H3z',tall:'M6 2h12v20H6z',both:'M3 6h11v13H3z M17 3h4v17h-4z',
 play:'M6 3l14 9-14 9z',pause:'M6 4h3v16H6z M15 4h3v16h-3z',
 prev:'M6 4v16 M19 5 8 12l11 7z',next:'M18 4v16 M5 5l11 7-11 7z',
 sound:'M3 9h4l5-4v14l-5-4H3z M16 8a6 6 0 0 1 0 8 M19 5a10 10 0 0 1 0 14',
 mute:'M3 9h4l5-4v14l-5-4H3z M16 9l6 6m0-6-6 6',
 cc:'M2 5h20v14H2z M10 10a3 3 0 1 0 0 4m8-4a3 3 0 1 0 0 4',
 full:'M3 9V3h6m6 0h6v6m0 6v6h-6m-6 0H3v-6',
 mic:'M9 5a3 3 0 1 1 6 0v6a3 3 0 1 1-6 0zM5 10v1a7 7 0 1 0 14 0v-1m-7 8v4m-4 0h8',
 close:'M5 5l14 14M5 19 19 5',add:'M12 4v16M4 12h16'
};
const icon=k=>'<svg aria-hidden="true" viewBox="0 0 24 24" fill="'+(['play','pause','prev','next'].includes(k)?'currentColor':'none')+'" stroke="currentColor"><path d="'+paths[k]+'"/></svg>';
document.querySelectorAll('[data-icon]').forEach(el=>{el.insertAdjacentHTML('afterbegin',icon(el.dataset.icon));if(el.title)el.setAttribute('aria-label',el.title)});
document.querySelectorAll('[data-close]').forEach(b=>b.onclick=()=>b.closest('dialog').close());
document.querySelectorAll('dialog').forEach(d=>d.onclick=e=>{if(e.target===d&&e.offsetX<0)d.close()});
const audio=$('audio'),canvas=$('canvas'),ctx=canvas.getContext('2d',{alpha:false}),q=new URLSearchParams(location.search);
let books=[],key='',mode=q.get('mode')==='tall'?'tall':'wide',info=null,cc=true,shot=-1,seq=0,toastTimer,drag=false;
const time=t=>[Math.floor(t/60),Math.floor(t%60)].map(n=>('0'+n).slice(-2)).join(':');
const url=(p,o)=>p+'?'+new URLSearchParams({k:key,mode,...o});
function node(tag,text,cls){const n=document.createElement(tag);if(text!=null)n.textContent=text;if(cls)n.className=cls;return n}
function msg(t){clearTimeout(toastTimer);$('toast').textContent=t;$('toast').hidden=false;toastTimer=setTimeout(()=>$('toast').hidden=true,5200)}
async function api(path,data){
 const r=await fetch(path,data?{method:'POST',headers:{'X-PBook':'1'},body:data instanceof File?data:JSON.stringify(data)}:{});
 const json=await r.json();if(!r.ok)throw Error(json.error||'请求失败');return json
}
function progress(el){el.style.setProperty('--pct',(100*el.value/Math.max(.01,+el.max))+'%')}
function draw(bitmap){
 if(canvas.width!==bitmap.width||canvas.height!==bitmap.height){canvas.width=bitmap.width;canvas.height=bitmap.height}
 ctx.drawImage(bitmap,0,0);bitmap.close()
}
// Audio is the clock. Keep a bounded, ordered window of decoded frames ahead of it.
const ready=new Map(),pending=new Map();
const quality=$('quality');
let short=1080,presented=-1,target=0,missed=0,measured=0,sample=-1,dragAt=0,starting=false;
function resetFrames(){
 seq++;
 for(const req of pending.values())req.abort();
 pending.clear();
 for(const b of ready.values())b.close();
 ready.clear();presented=-1;sample=-1;missed=measured=0;
}
function setShort(value,keepFrames=false){
 short=value;
 quality.options[0].text='自动 '+value+'p';
 // Automatic downshifts only affect future requests. The buffered frames
 // still have the right book, time, orientation and subtitle settings.
 if(!keepFrames)resetFrames()
}
quality.onchange=()=>{setShort(Number(quality.value)||1080);quality.blur()};
async function requestFrame(f){
 const id=seq,ctrl=new AbortController();
 pending.set(f,ctrl);
 try{
  const res=await fetch(url('frame',{cc:+cc,f,short}),{signal:ctrl.signal});
  if(!res.ok)throw Error((await res.json()).error);
  const b=await createImageBitmap(await res.blob());
  if(id!==seq||f<=presented||f<target-10){b.close();return}
  ready.set(f,b);
 }catch(e){
  if(id===seq&&e.name!=='AbortError'){
   audio.pause();msg(e.message);resetFrames();info=null;loading(false)
  }
 }finally{
  if(pending.get(f)===ctrl)pending.delete(f);
  if(id===seq&&info&&!drag&&!document.hidden)fill()
 }
}
function fill(){
 const head=short>1080?10:14;
 const end=Math.min(info.frames,target+(drag?1:head));
 let start=target;
 if(!audio.paused&&presented>=0&&target-presented>2&&pending.size)start=Math.min(info.frames-1,start+Math.min(3,Math.ceil(info.fps/10)));
 for(let n=start;n<end&&pending.size<(drag?1:5);n++){
  if(n<=presented||pending.has(n)||ready.has(n))continue;
  requestFrame(n)
 }
}
function showFrame(f){
 if(drag&&f!==target){
  if(performance.now()<dragAt+85)return;
  dragAt=performance.now();resetFrames();
 }
 if(f<target-1||f>target+24)resetFrames();
 target=f;
 let best=-1;
 for(const [n,b] of ready){
  if(n<=f&&n>presented&&n>best&&n>=f-10)best=n;
  if(n<=presented||n<f-10){ready.delete(n);b.close()}
 }
 if(ready.has(best)){
  draw(ready.get(best));ready.delete(best);presented=best
 }
 if(!audio.paused&&!drag&&!audio.seeking&&sample!==f&&presented>=0){
  sample=f;measured++;if(f-presented>=2)missed++;
  if(measured>=36){
   if(!Number(quality.value)&&missed>6&&short>720)setShort(short>900?900:720,true);
   measured=missed=0
  }
 }
 fill()
}
let hideTimer;
function reveal(){
 $('deck').classList.remove('quiet');
 clearTimeout(hideTimer);
 if(!audio.paused&&document.fullscreenElement)hideTimer=setTimeout(()=>{
  if(!drag&&!document.querySelector('.controls:hover')&&document.activeElement!==quality)$('deck').classList.add('quiet')
 },1900)
}
$('deck').addEventListener('pointermove',reveal);
$('deck').addEventListener('pointerdown',reveal);
document.addEventListener('fullscreenchange',reveal);
document.addEventListener('keydown',reveal);
document.addEventListener('visibilitychange',()=>{if(document.hidden)audio.pause()});
function chapterName(s){
 const label=s.label?.replace(/^\d+\s+/,'')||'';
 if(!/^s\d+$/i.test(label)||!s.text)return label;
 const line=s.text.split(/[。！？]/)[0].replace(/[“”]/g,'');
 return line.length>11?line.slice(0,11)+'…':line||label
}
function pick(t){
 if(!info)return;
 const i=Math.max(0,info.chapters.findLastIndex(s=>s.start<=t+.0001));
 if(shot===i)return;
 shot=i;
 const list=$('list'),el=list.children[i];
 if(!el)return;
 for(const n of list.children)n.classList.toggle('active',el===n);
 $('sceneLabel').textContent=String(i+1).padStart(2,'0')+'  /  '+chapterName(info.chapters[i]);
 const r=el.getBoundingClientRect(),b=list.getBoundingClientRect();
 if(r.top<b.top-1||r.bottom>b.bottom+1)list.scrollTop+=r.top-b.top-(b.height-r.height)*.5;
 if(r.left<b.left||r.right>b.right)list.scrollLeft+=r.left-b.left-(b.width-r.width)*.5
}
function refresh(){
 if(info){
  const t=drag?+$('bar').value:audio.currentTime||0;
  $('deck').classList.toggle('posterMode',audio.paused&&t<1/info.fps);
  if(!drag)$('bar').value=t;progress($('bar'));$('cur').textContent=time(t);pick(t);
  const f=Math.min(info.frames-1,Math.floor(t*info.fps));
  showFrame(f)
 }
 requestAnimationFrame(refresh)
}
function seek(t){if(!info)return;audio.currentTime=Math.min(info.seconds,Math.max(0,t));resetFrames();target=Math.min(info.frames-1,Math.floor(audio.currentTime*info.fps));pick(t)}
function bufferedStart(){
 // Decoders finish out of order. A later frame cannot fill an earlier gap.
 const count=Math.min(9,Math.ceil(info.fps*audio.playbackRate/3));
 const end=Math.min(info.frames,target+1+count);
 for(let f=Math.max(target,presented+1);f<end;f++)if(!ready.has(f))return false;
 return true
}
async function toggle(){
 if(!info)return;
 if(audio.paused){reveal();
  if(starting)return;
  if(audio.ended)seek(0);
  const id=seq,until=performance.now()+550;
  starting=true;
  try{
   fill();
   while(seq===id&&info&&performance.now()<until&&!bufferedStart())await new Promise(r=>setTimeout(r,12));
   if(seq===id&&info&&!document.hidden&&!document.querySelector('dialog[open]'))await audio.play()
  }catch(e){msg(e.message)}finally{starting=false}
 }
 else audio.pause()
}
function playing(){
 reveal();
 $('deck').classList.toggle('playing',!audio.paused);
 $('play').innerHTML=icon(audio.paused?'play':'pause')
}
audio.onplay=audio.onpause=playing;
audio.onended=()=>{playing();seek(0)};
$('play').onclick=$('screen').onclick=toggle;
$('prev').onclick=()=>seek(info?.chapters[Math.max(0,shot-1)]?.start||0);
$('next').onclick=()=>seek(info?.chapters[shot+1]?.start??(info?.seconds||0));
$('bar').oninput=()=>{drag=true};
$('bar').onchange=()=>{drag=false;seek(+$('bar').value)};
$('bar').onpointercancel=()=>{drag=false};
function volume(){const silent=audio.muted||!audio.volume;$('sound').innerHTML=icon(silent?'mute':'sound');$('volume').value=silent?0:audio.volume;progress($('volume'))}
$('sound').onclick=()=>{if(!audio.volume){audio.volume=.8;audio.muted=false}else audio.muted=!audio.muted;volume()};
$('volume').oninput=()=>{audio.volume=+$('volume').value;audio.muted=false;volume()};
$('cc').onclick=()=>{cc=!cc;$('cc').classList.toggle('on',cc);resetFrames()};
$('speed').onclick=()=>{const rates=[1,1.25,1.5,.75],rate=rates[(rates.indexOf(audio.playbackRate)+1)%rates.length];audio.playbackRate=rate;$('speed').textContent=rate===1?'1.0×':rate+'×'};
$('full').onclick=async()=>{try{if(document.fullscreenElement)await document.exitFullscreen();else await $('deck').requestFullscreen()}catch{msg('当前窗口不支持全屏，请打开本机播放链接')}};
function chapters(){
 const list=$('list'),marks=$('marks');list.replaceChildren();marks.replaceChildren();
 info.chapters.forEach((s,i)=>{
    const b=node('button',null,'shot'),img=node('img'),label=node('div');
    img.src=url('thumb',{n:i});img.alt='';
    label.append(node('strong',chapterName(s)),node('small',time(s.start)));
    b.title=s.text||s.note||s.label;b.append(img,label);b.onclick=()=>seek(s.start);list.append(b);
    if(i){const n=node('i');n.style.left=100*s.start/info.seconds+'%';marks.append(n)}
 })
}
let opening=0;
function loading(v,t='正在展开绘本…'){$('loading').hidden=!v;$('loadText').textContent=t}
async function openBook(k,format=mode,keep=false){
 const stamp=++opening,position=keep?audio.currentTime:0,was=keep&&!audio.paused,rate=audio.playbackRate;
 resetFrames();audio.pause();info=null;key=k;mode=format;shot=-1;drag=false;
 if(!Number(quality.value))setShort(1080);
 $('shelf').close();$('posters').disabled=true;$('export').disabled=true;loading(true);
 $('display').classList.toggle('tall',mode==='tall');
 for(const name of ['wide','tall'])$(name).classList.toggle('active',mode===name);
 const cover=url('cover',{});$('screen').style.setProperty('--cover','url("'+cover+'")');
 try {
   const data=await api(url('detail',{}));
   if(stamp!==opening)return;
   $('tall').disabled=$('pTall').disabled=!!data.wideOnly;
   if(data.wideOnly&&mode==='tall'){
     mode='wide';$('display').classList.remove('tall');
     $('wide').classList.add('active');$('tall').classList.remove('active');
   }
   const seekTo=Math.min(position,data.seconds-.05);
   audio.src=url('audio',{});audio.playbackRate=rate;
   const loaded=new Promise((res,rej)=>{audio.onloadedmetadata=res;audio.onerror=()=>rej(Error('音轨载入失败'))});
   const f=Math.floor(seekTo*data.fps);
   const img=await fetch(url('frame',{cc:+cc,f,short}));
   if(!img.ok)throw Error('载入画面失败');
   const bitmap=await createImageBitmap(await img.blob());
   await loaded;if(stamp!==opening){bitmap.close();return}
   draw(bitmap);
   info=data;presented=target=f;audio.currentTime=seekTo;fill();chapters();pick(seekTo);
   $('title').textContent=info.title;document.title=info.title+' · 绘本播放器';
   $('voice').innerHTML=icon('mic');$('voice').append(document.createTextNode(info.voice?info.voice+' 讲述':'绘本原声'));
   $('length').textContent=time(info.seconds);$('total').textContent='共 '+info.chapters.length+' 幕';
   $('end').textContent=time(info.seconds);$('bar').max=info.seconds;
   $('posters').disabled=false;$('export').disabled=false;loading(false);
   history.replaceState(null,'',url('',{}));
   if(was)await toggle()
 }catch(e){if(stamp===opening){loading(false);msg('打开失败 · '+e.message);$('title').textContent='请选择绘本'}}
}
for(const m of ['wide','tall'])$(m).onclick=()=>{if(key&&mode!==m)openBook(key,m,true)};
// The guides mark the intersection of the two centered crops, inset by 5%
// on each side. Render both previews from one decoded frame, never a later still.
(()=>{
 const pair=$('posterPair'),panel=$('posterDialog'),note=$('posterNote');
 let request=0;
 const guideText=()=>{note.textContent=$('guides').checked?'虚线框内的标题可同时保留在两种居中裁切里，四边已留出 5% 的余量。':'两张封面均取自第 0 帧。右下角的时长仅用于预览。'};
 $('guides').onchange=()=>{pair.classList.toggle('guides',$('guides').checked);guideText()};
 async function show(m){
   const n=++request;
   for(const id of ['pTall','pWide']){
     const active=m===(id==='pTall'?'tall':'wide');
     $(id).classList.toggle('active',active);$(id).setAttribute('aria-pressed',String(active))
   }
   note.textContent='读取首帧…';pair.style.visibility='hidden';
   const img=new Image();img.src=url('frame',{mode:m,f:0,cc:1});
   try{await img.decode()}catch{if(n===request)note.textContent='读取首帧失败，请重新打开封面预览。';return}
   if(n!==request)return;
   const W=img.naturalWidth,H=img.naturalHeight;
   const sw=.9*Math.min(W,H*3/4),sh=.9*Math.min(H,W*3/4);
   for(const [id,r] of [['sample34',.75],['sample43',4/3]]){
     const box=$(id);
     box.querySelector('img').src=img.src;
     box.querySelector('time').textContent=time(Math.ceil(info.seconds));
     box.querySelector('span').style.inset=((1-sh/Math.min(H,W/r))*50)+'% '+((1-sw/Math.min(W,H*r))*50)+'%'
   }
   pair.style.visibility='';guideText()
 }
 $('pTall').onclick=()=>show('tall');$('pWide').onclick=()=>show('wide');
 $('posters').onclick=()=>{if(info){audio.pause();panel.showModal();show(mode)}};
 panel.onclose=()=>{request++}
})();
// Exports are explicit, local and independent from frame fetching and playback.
(()=>{
 const button=$('export'),panel=$('exportDialog'),form=$('exportForm'),views=[...form.querySelectorAll('[name=view]')];
 let format='mp4',task=null,pollTimer,inFlight=false;
 const running=()=>task?.state==='running';
 const error=message=>{$('exportError').textContent=message;$('exportError').hidden=!message};
 const specs=()=>{
  const short=+$('exportSize').value,long=short*16/9,view=form.elements.view.value;
  const wide=long+' × '+short,tall=short+' × '+long;
  const note=$('exportEncoder').value==='hevc'?'。播放设备需支持 H.265。':'';
  $('exportSpec').textContent=(view==='both'?wide+' 和 '+tall:view==='tall'?tall:wide)+' · '+info.fps+' 帧/秒 · 含原声'+note
 };
 function choose(value){
  format=value;
  for(const name of ['asVideo','asBook']){
   const active=(name==='asVideo')===(value==='mp4');
   $(name).classList.toggle('active',active);$(name).setAttribute('aria-pressed',String(active))
  }
  $('videoOptions').hidden=value!=='mp4';$('bookHint').hidden=value==='mp4';
  $('startExport').textContent=value==='mp4'?'开始导出':'另存书包';
  error('');specs()
 }
 $('asVideo').onclick=()=>choose('mp4');$('asBook').onclick=()=>choose('pbook');
 form.onchange=specs;
 function settings(){
  if(!info)return;
  form.hidden=false;$('job').hidden=true;
  $('exportTitle').textContent=info.title+' · '+time(info.seconds);
  form.elements.view.value=info.trail?mode:'wide';
  views.forEach(input=>input.parentElement.hidden=!info.trail&&input.value!=='wide');
  $('exportCC').checked=cc;
  $('exportSize').value=quality.value==='1440'?'1440':'1080';
  choose('mp4')
 }
 const elapsedText=s=>s<60?s+' 秒':Math.floor(s/60)+' 分 '+s%60+' 秒';
 function update(job){
  task=job;clearTimeout(pollTimer);
  const active=running(),done=job.state==='done';
  button.disabled=!active&&!info;
  $('exportLabel').textContent=active?'导出 '+job.percent+'%':'导出';
  if(job.state==='idle')return;
  form.hidden=true;$('job').hidden=false;
  $('exportTitle').textContent=job.title+' · '+(job.format==='pbook'?'PBook':'MP4');
  $('exportPhase').textContent=active?job.phase:done?(job.encoder?'导出完成 · '+job.encoder:'导出完成'):job.state==='cancelled'?'已取消导出':'导出失败';
  $('exportPercent').textContent=active||done?job.percent+'%':'';
  $('exportProgress').hidden=!active&&!done;$('exportProgress').value=job.percent;
  const timing=[];
  if(job.elapsedSeconds!=null)timing.push('已用 '+elapsedText(job.elapsedSeconds));
  if(active&&job.etaSeconds!=null)timing.push('当前画幅编码约剩 '+elapsedText(job.etaSeconds));
  const details=active?'可以关闭此面板，继续看书。':done?job.folder:job.error||'未保留未完成的文件。';
  $('exportDetails').textContent=[...timing,details].join(' · ');
  $('stopExport').hidden=!active;$('stopExport').disabled=job.phase==='正在取消';
  $('showExport').hidden=!done;$('newExport').hidden=active||!info;
  $('hideExport').hidden=done;$('hideExport').textContent=active?'后台导出':'关闭';
  if(active)pollTimer=setTimeout(poll,450);
  else if(!panel.open){msg(done?'导出完成，点「导出」查看文件夹。':$('exportPhase').textContent)}
 }
 async function poll(){
  try{const job=await api('export-status');if(job.state!=='idle'&&!inFlight){error('');update(job)}}
  catch(e){error('正在重新获取进度…');pollTimer=setTimeout(poll,1200)}
 }
 button.onclick=()=>{
  if(!info&&!running())return;
  audio.pause();error('');
  if(task&&task.state!=='idle')update(task);else settings();
  panel.showModal()
 };
 $('newExport').onclick=()=>{task=null;settings()};
 form.onsubmit=async e=>{
  e.preventDefault();if(!info||inFlight||running())return;
  inFlight=true;error('');$('startExport').disabled=true;
  try{update(await api('export',{key,format,mode:form.elements.view.value,short:+$('exportSize').value,cc:$('exportCC').checked,encoder:$('exportEncoder').value}))}
  catch(err){error(err.message)}
  finally{inFlight=false;$('startExport').disabled=false}
 };
 $('stopExport').onclick=async()=>{
  $('stopExport').disabled=true;
  try{update(await api('export-cancel',{id:task.id}))}catch(e){error(e.message);$('stopExport').disabled=false}
 };
 $('showExport').onclick=async()=>{
  try{await api('export-open',{id:task.id})}catch(e){error(e.message)}
 };
 panel.onclose=()=>{if(!running())task=null};
 poll()
})();
async function library(){
 books=await api('books');const grid=$('grid');grid.replaceChildren();
 for(const b of books){
  const card=node('button',null,'book'+(b.key===key?' active':'')),img=node('img');
  img.src=url('cover',{k:b.key});img.alt=b.title;
  card.append(img,node('strong',b.title),node('small',b.series?b.series+' · 第 '+b.episode+' 集 · '+time(b.seconds):b.count+' 幕　·　'+time(b.seconds)+(b.voice?'　·　'+b.voice:'')));
  card.onclick=()=>b.key===key&&info?$('shelf').close():openBook(b.key);grid.append(card)
 }
 if(!books.length)grid.append(node('p','书架还是空的，请添加第一本绘本。'));
 if(!$('shelf').open)$('shelf').showModal()
}
$('library').onclick=()=>{audio.pause();library().catch(e=>msg(e.message))};
$('open').onclick=$('add').onclick=()=>$('file').click();
async function add(file){
 if(!file)return;$('shelf').close();
 if(!/\.pbook$/i.test(file.name)){msg('请选择 .pbook 文件');return}
 loading(true,'正在检查绘本与素材…');audio.pause();
 try{
  books=await api('books');
  const known=books.find(b=>b.book===file.name&&b.size===file.size&&file.lastModified===b.modified);
  if(known){await openBook(known.key);return}
  const b=await api('import',file);books=await api('books');await openBook(b.key)
 }
 catch(e){loading(false);msg('导入失败 · '+e.message)}
 finally{$('file').value=''}
}
$('file').onchange=e=>add(e.target.files[0]);
window.ondragover=e=>{e.preventDefault();document.body.classList.add('drag')};
window.ondragleave=e=>{if(!e.relatedTarget)document.body.classList.remove('drag')};
window.ondrop=e=>{e.preventDefault();document.body.classList.remove('drag');add(e.dataTransfer.files[0])};
document.addEventListener('keydown',e=>{
 if(document.querySelector('dialog[open]')||!info||e.target.type==='range'||e.target===quality)return;
 if(e.code==='Space'){e.preventDefault();toggle()}
 if(e.key==='ArrowRight')seek(audio.currentTime+5);
 if(e.key==='ArrowLeft')seek(audio.currentTime-5);
 if(e.key.toLowerCase()==='f')$('full').click()
});
(async()=>{
 refresh();books=await api('books');
 setInterval(()=>fetch('ping').catch(()=>{}),35000);
 if(books.length)await openBook(books.some(b=>b.key===q.get('k'))?q.get('k'):books[0].key);
 else{loading(false);await library()}
})().catch(e=>{loading(false);msg(e.message)});
