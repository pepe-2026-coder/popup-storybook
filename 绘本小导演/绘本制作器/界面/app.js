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
let books=[],key='',mode=q.get('mode')==='tall'?'tall':'wide',info=null,cc=true,shot=-1,busy=false,last='',seq=0,toastTimer,drag=false;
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
async function showFrame(f){
 if(!info||busy)return;
 const path=url('frame',{cc:+cc,f});if(path===last)return;
 const id=seq;busy=true;
 try{
   const res=await fetch(path);
   if(!res.ok)throw Error((await res.json()).error);
   const b=await createImageBitmap(await res.blob());
   if(id===seq){draw(b);last=path}else b.close()
 }catch(e){if(id===seq){last=path;audio.pause();msg(e.message)}}finally{busy=false}
}
function pick(t){
 if(!info)return;
 const i=Math.max(0,info.chapters.findLastIndex(s=>s.start<=t+.0001));
 if(shot===i)return;
 shot=i;
 const list=$('list'),el=list.children[i];
 if(!el)return;
 for(const n of list.children)n.classList.toggle('active',el===n);
 $('sceneLabel').textContent=String(i+1).padStart(2,'0')+'  /  '+info.chapters[i].label.replace(/^\d+\s+/,'');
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
  if(!audio.paused||last===''||drag||audio.seeking)showFrame(f)
 }
 requestAnimationFrame(refresh)
}
function seek(t){if(!info)return;audio.currentTime=Math.min(info.seconds,Math.max(0,t));seq++;last='';pick(t)}
async function toggle(){
 if(!info)return;
 if(audio.paused){if(audio.ended)seek(0);try{await audio.play()}catch(e){msg(e.message)}}
 else audio.pause()
}
function playing(){
 $('deck').classList.toggle('playing',!audio.paused);
 $('play').innerHTML=icon(audio.paused?'play':'pause')
}
audio.onplay=audio.onpause=playing;
audio.onended=()=>{playing();seek(0)};
$('play').onclick=$('screen').onclick=toggle;
$('prev').onclick=()=>seek(info?.chapters[Math.max(0,shot-1)]?.start||0);
$('next').onclick=()=>seek(info?.chapters[shot+1]?.start??(info?.seconds||0));
$('bar').oninput=()=>{drag=true;last=''};
$('bar').onchange=()=>{drag=false;seek(+$('bar').value)};
$('bar').onpointercancel=()=>{drag=false};
function volume(){const silent=audio.muted||!audio.volume;$('sound').innerHTML=icon(silent?'mute':'sound');$('volume').value=silent?0:audio.volume;progress($('volume'))}
$('sound').onclick=()=>{if(!audio.volume){audio.volume=.8;audio.muted=false}else audio.muted=!audio.muted;volume()};
$('volume').oninput=()=>{audio.volume=+$('volume').value;audio.muted=false;volume()};
$('cc').onclick=()=>{cc=!cc;$('cc').classList.toggle('on',cc);last='';seq++};
$('speed').onclick=()=>{const rates=[1,1.25,1.5,.75],rate=rates[(rates.indexOf(audio.playbackRate)+1)%rates.length];audio.playbackRate=rate;$('speed').textContent=rate===1?'1.0×':rate+'×'};
$('full').onclick=async()=>{try{if(document.fullscreenElement)await document.exitFullscreen();else await $('deck').requestFullscreen()}catch{msg('当前窗口不支持全屏，请打开本机播放链接')}};
function chapters(){
 const list=$('list'),marks=$('marks');list.replaceChildren();marks.replaceChildren();
 info.chapters.forEach((s,i)=>{
    const b=node('button',null,'shot'),img=node('img'),label=node('div');
    img.src=url('thumb',{n:i});img.alt='';
    label.append(node('strong',s.label.replace(/^\d+\s+/,'')),node('small',time(s.start)));
    b.title=s.note||s.label;b.append(img,label);b.onclick=()=>seek(s.start);list.append(b);
    if(i){const n=node('i');n.style.left=100*s.start/info.seconds+'%';marks.append(n)}
 })
}
let opening=0;
function loading(v,t='正在展开绘本…'){$('loading').hidden=!v;$('loadText').textContent=t}
async function openBook(k,format=mode,keep=false){
 const stamp=++opening,position=keep?audio.currentTime:0,was=keep&&!audio.paused,rate=audio.playbackRate;
 seq++;audio.pause();info=null;last='';key=k;mode=format;shot=-1;drag=false;
 $('shelf').close();$('save').disabled=$('posters').disabled=true;loading(true);
 $('display').classList.toggle('tall',mode==='tall');
 for(const name of ['wide','tall'])$(name).classList.toggle('active',mode===name);
 const cover=url('cover',{});$('screen').style.setProperty('--cover','url("'+cover+'")');
 try {
   const data=await api(url('detail',{}));
   if(stamp!==opening)return;
   const seekTo=Math.min(position,data.seconds-.05);
   audio.src=url('audio',{});audio.playbackRate=rate;
   const loaded=new Promise((res,rej)=>{audio.onloadedmetadata=res;audio.onerror=()=>rej(Error('音轨载入失败'))});
   const f=Math.floor(seekTo*data.fps);
   const path=url('frame',{cc:+cc,f});
   const first=mode==='tall'?url('frame',{cc:0,f:0}):cover;
   const img=await fetch(keep&&seekTo>0?path:first);
   if(!img.ok)throw Error('载入画面失败');
   const bitmap=await createImageBitmap(await img.blob());
   await loaded;if(stamp!==opening){bitmap.close();return}
   draw(bitmap);
   info=data;last=path;audio.currentTime=seekTo;chapters();pick(seekTo);
   $('title').textContent=info.title;document.title=info.title+' · 绘本小导演';
   $('voice').innerHTML=icon('mic');$('voice').append(document.createTextNode(info.voice?info.voice+' 讲述':'绘本原声'));
   $('length').textContent=time(info.seconds);$('total').textContent='共 '+info.chapters.length+' 幕';
   $('end').textContent=time(info.seconds);$('bar').max=info.seconds;
   $('save').disabled=$('posters').disabled=false;loading(false);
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
async function library(){
 books=await api('books');const grid=$('grid');grid.replaceChildren();
 for(const b of books){
  const card=node('button',null,'book'+(b.key===key?' active':'')),img=node('img');
  img.src=url('cover',{k:b.key});img.alt=b.title;
  card.append(img,node('strong',b.title),node('small',b.count+' 幕　·　'+time(b.seconds)+(b.voice?'　·　'+b.voice:'')));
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
 try{let b=await api('import',file);books=await api('books');await openBook(b.key)}
 catch(e){loading(false);msg('导入失败 · '+e.message)}
 finally{$('file').value=''}
}
$('file').onchange=e=>add(e.target.files[0]);
window.ondragover=e=>{e.preventDefault();document.body.classList.add('drag')};
window.ondragleave=e=>{if(!e.relatedTarget)document.body.classList.remove('drag')};
window.ondrop=e=>{e.preventDefault();document.body.classList.remove('drag');add(e.dataTransfer.files[0])};
let job='';
$('save').onclick=()=>{audio.pause();$('exportTitle').textContent=info.title+'  ·  '+time(info.seconds);$('opts').elements.cc.checked=cc;$('export').showModal()};
$('opts').onsubmit=async e=>{
 e.preventDefault();const f=new FormData(e.target);
 try{
   const j=await api('export',{book:key,mode:f.get('mode'),short:+f.get('short'),fps:+f.get('fps'),captions:f.has('cc')});
   job=j.job;$('opts').hidden=true;$('job').hidden=false;watch()
 }catch(e){alert(e.message)}
};
async function watch(){
 try{
  const j=await api('job?job='+job);
  const pending=['rendering','queued'].includes(j.state);
  $('job').querySelector('h3').textContent=pending?(j.mode==='tall'?'竖屏探险':'正在导出')+'　'+Math.floor(j.percent)+'%':({done:'导出完成',failed:'导出失败',cancelled:'已取消'})[j.state];
  $('job').querySelector('progress').value=j.percent;
  $('job').querySelector('p').textContent=j.error||j.directory||(pending?'可关闭面板继续阅读，导出会在当前 MCP 会话中继续。':'');
  $('stop').hidden=!pending;$('again').hidden=pending;$('show').hidden=j.state!=='done';$('links').replaceChildren();
  if(pending){setTimeout(watch,550);return}
  for(const m of Object.keys(j.files)){const link=node('a',m==='wide'?'保存横屏 MP4':'保存竖屏 MP4');link.href='video?job='+job+'&mode='+m;link.download=m+'.mp4';$('links').append(link)}
  if(!$('export').open)msg(j.state==='done'?'视频已导出，点击导出视频查看':'导出任务已结束')
 }catch(e){$('job').querySelector('p').textContent=e.message;$('again').hidden=false}
}
$('stop').onclick=()=>api('cancel',{job});
$('show').onclick=()=>api('show',{job});
$('again').onclick=()=>{$('job').hidden=true;$('opts').hidden=false;job=''};
document.addEventListener('keydown',e=>{
 if(document.querySelector('dialog[open]')||!info||e.target.type==='range')return;
 if(e.code==='Space'){e.preventDefault();toggle()}
 if(e.key==='ArrowRight')seek(audio.currentTime+5);
 if(e.key==='ArrowLeft')seek(audio.currentTime-5);
 if(e.key.toLowerCase()==='f')$('full').click()
});
(async()=>{
 refresh();books=await api('books');$('assets').hidden=!!books.length&&!books[0].vault;
 if(!$('assets').hidden)setInterval(()=>fetch('ping').catch(()=>{}),35000);
 if(books.length)await openBook(books.some(b=>b.key===q.get('k'))?q.get('k'):books[0].key);
 else{loading(false);await library()}
})().catch(e=>{loading(false);msg(e.message)});
let pieces=[];
function showPieces(){
 const terms=$('search').value.trim().toLowerCase().split(/\s+/);
 const list=pieces.filter(p=>(!$('kind').value||p.kind===$('kind').value)&&(!$('styleFilter').value||p.style===$('styleFilter').value)&&terms.every(t=>[p.id,p.title,p.kind,p.style,p.tags,...p.stories].join(' ').toLowerCase().includes(t)));
 $('matches').textContent=list.length+' 件素材 · 选图复制 ID，声音可试听';
 $('results').replaceChildren();
 for(const p of list){
    const piece=node('button',null,'piece'),src='piece?id='+encodeURIComponent(p.id),sound=['音乐','音效'].includes(p.kind);
    if(sound){const glyph=node('div',null,'soundGlyph');glyph.innerHTML=icon('sound');piece.append(glyph)}
    else{const img=node('img');img.src=src;img.loading='lazy';img.alt=p.title;piece.append(img)}
    piece.title=[p.title,p.style,p.tags,p.stories.join('、')].join(' · ');
    piece.append(node('strong',p.title),node('small',p.kind+' · '+p.uses+' 本使用'));
    piece.onclick=async()=>{
      $('sample').pause();$('sample').hidden=!sound;
      if(sound){$('sample').src=src;$('sample').play().catch(()=>{})}
      let note='@'+p.id;
      try{await navigator.clipboard.writeText(note);note='已复制 '+note}catch{}
      $('pieceInfo').textContent=note+'　'+p.style+'　'+p.stories.join('、')
    };
    $('results').append(piece)
 }
}
$('assets').onclick=async()=>{
 audio.pause();try{
 pieces=await api('pieces');
 for(const [id,field,label] of [['kind','kind','全部类别'],['styleFilter','style','全部画风']]){
   $(id).replaceChildren(new Option(label,''));
   for(const value of new Set(pieces.map(p=>p[field])))$(id).add(new Option(value,value));
   $(id).onchange=showPieces
 }
 $('search').value='';$('search').oninput=showPieces;$('pieceInfo').textContent='点选素材复制 ID';
 showPieces();$('vault').showModal()
 }catch(e){msg(e.message)}
};
$('vault').onclose=()=>{$('sample').pause();$('sample').hidden=true};
// Voice profiles are local to this installation. Preserve the book transport.
(()=>{
 let db, selected, editId, seq=0;
 const panel=$('voices'), player=$('vpreview');
 function drafts(rows){
   $('draftBar').hidden=!rows.length;
   $('castProject').replaceChildren(new Option('为单本草稿选择声音',''),...rows.map(v=>new Option(v.title+' · '+v.voice,v.id)));
   $('castVoice').disabled=true;
 }
 $('castProject').onchange=()=>{$('castVoice').disabled=!$('castProject').value};
 $('castVoice').onclick=async()=>{
   try{drafts(await api('cast',{project:$('castProject').value,id:selected}));status('草稿已更新。下次生成时将使用所选音色。')}
   catch(e){status(e.message)}
 };
 function status(s){$('vmsg').textContent=s}
 function stop(){seq++;player.pause();player.hidden=true}
 function btn(label,action,cls=''){let b=node('button',label,cls);b.onclick=action;return b}
 function pickVoice(v){
   stop();selected=v.id;$('vtitle').textContent=v.name+'  ·  '+v.model;
   $('vtext').textContent=db.text;status('');
   $('castVoice').textContent='使用「'+v.name+'」';
   for(const row of $('voiceGrid').children)row.classList.toggle('chosen',row.dataset.id===selected)
 }
 function render(id){
   $('vtotal').textContent=db.items.length+' 个音色  ·  '+(db.installed?'模型已就绪':'仅可播放已存样音');
   $('voiceGrid').replaceChildren();
   for(const v of db.items){
     const row=node('div',null,'voiceRow');row.dataset.id=v.id;
     const demo=btn('试听',()=>listen(v),'demo');demo.innerHTML=icon('play')+'试听';demo.setAttribute('aria-label','试听'+v.name);
     const bio=node('button',null,'vBio');bio.onclick=()=>pickVoice(v);bio.append(node('strong',v.name),node('small',[v.gender,v.builtin?v.tag:'自定义',v.model].join(' · ')));
     bio.title=v.style;row.append(demo,bio);
     if(v.id===db.default)row.append(node('span','默认音色','vdefault'));
     else row.append(btn('设为默认',()=>commit({action:'default',id:v.id}),'setDefault'));
     row.append(btn('改名',()=>edit(v.id),'rename'));
     if(!v.builtin&&v.id!==db.default)row.append(btn('移除',()=>{if(confirm('移除预设“'+v.name+'”？已录制的声音会保留。'))commit({id:v.id,action:'remove'})},'rename'));
     $('voiceGrid').append(row)
   }
   pickVoice(db.items.find(v=>v.id===id)||db.items.find(v=>v.id===db.default))
 }
 async function commit(a){
   try{db=await api('voices',a);closeForm();render(db.changed);status(a.action==='default'?'已设置新工程默认音色':'已更新音色库')}
   catch(e){status(e.message)}
 }
 async function listen(v){
   pickVoice(v);const current=seq;
   try{
    if(!v.ready){
      status('正在本机生成样音，首次试听需要稍等…');
      while(current===seq){
        const r=await api('audition',{id:v.id});if(r.ready){v.ready=true;break}
        await new Promise(ok=>setTimeout(ok,1400))
      }
    }
    if(current!==seq)return;
    status('');player.src='audition?id='+encodeURIComponent(v.id);player.hidden=false;await player.play()
   }catch(e){if(current===seq)status(e.message)}
 }
 function closeForm(){$('vform').hidden=true;$('vfoot').hidden=false;status('')}
 function edit(id){
   stop();editId=id;status('');$('vform').hidden=false;$('vfoot').hidden=true;
   const v=db.items.find(v=>v.id===(id||selected));$('vname').value=id?v.name:'';
   $('vbaseLabel').hidden=$('vstyleLabel').hidden=!!id;
   $('vbase').replaceChildren(...db.items.map(s=>new Option(s.name,s.id)));$('vbase').value=v.id;
   $('vstyle').value=v.style;$('vname').focus();$('vname').select()
 }
 $('vbase').onchange=()=>{$('vstyle').value=db.items.find(v=>v.id===$('vbase').value).style};
 $('vadd').onclick=()=>edit(null);$('vcancel').onclick=closeForm;
 $('vform').onsubmit=e=>{e.preventDefault();commit({action:editId?'rename':'add',id:editId||$('vbase').value,name:$('vname').value,style:$('vstyle').value})};
 $('manageVoice').onclick=async()=>{
    audio.pause();try{db=await api('voices');drafts(await api('drafts'));closeForm();render(db.default);panel.showModal()}catch(e){msg(e.message)}
 };
 panel.onclose=stop;
 for(let n of [8,18,28,15,37,29,12,24,34,17,8]){const i=node('i');i.style.height=n+'px';$('soundmark').append(i)}
})();
