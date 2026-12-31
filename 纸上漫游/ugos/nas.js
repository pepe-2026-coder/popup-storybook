'use strict';
const $=s=>document.getElementById(s), audio=$('audio'), film=$('film'), ctx=film.getContext('2d',{alpha:false});
const prefs={read(k,def){try{return JSON.parse(localStorage.getItem('pw.'+k))??def}catch{return def}},write(k,v){try{localStorage.setItem('pw.'+k,JSON.stringify(v))}catch{}}};
let all=[], albums=[], filtered=[], active=prefs.read('album',null), labels=new Map(prefs.read('labels',[]));
const name=a=>labels.get(a)?.name||a||'未分组', visible=b=>!labels.get(b.album)?.hidden;
const time=t=>[Math.floor(t/60),Math.floor(t%60)].map(n=>String(n).padStart(2,'0')).join(':');
const url=(route,b,data={})=>route+'?'+new URLSearchParams({k:b.key,v:b.version,...data});
const collate=new Intl.Collator('zh-CN',{numeric:true});
function el(tag,text,cls){const x=document.createElement(tag);if(text!=null)x.textContent=text;if(cls)x.className=cls;return x}
function btn(text,click,cls){const b=el('button',text,cls);b.onclick=click;return b}
function pressed(x,on){x.setAttribute('aria-pressed',String(on))}
let timer;
function toast(s){clearTimeout(timer);$('toast').textContent=s;$('toast').hidden=false;timer=setTimeout(()=>$('toast').hidden=true,3200)}
function gate(){if(current)leave();$('dialog').close();$('shelf').hidden=true;$('gate').hidden=false;$('pin').focus()}
async function api(path,post){
 const res=await fetch(path,post===undefined?{}:{method:'POST',headers:{'X-Paperwalk':'1'},body:post});
 if(res.status===401){gate();throw Error('请先登录')}
 let data=await res.json();if(!res.ok)throw Error(data.error);return data
}
$('signin').onsubmit=async e=>{
 e.preventDefault();$('reason').textContent='';
 try{await api('login',$('pin').value);$('pin').value='';await rescan()}
 catch(e){$('reason').textContent=e.message}
};
$('logout').onclick=async()=>{try{await api('logout','1');all=[];gate()}catch{toast('退出失败，请重试')}};
async function rescan(){
 $('refresh').disabled=true;
 try{
  const {books,skipped}=await api('books');
  all=books.sort((x,y)=>collate.compare(x.album,y.album)||collate.compare(x.series||'',y.series||'')||(x.episode||0)-(y.episode||0)||collate.compare(x.file,y.file));
  albums=[...new Set(all.map(x=>x.album))];
  $('notice').textContent=skipped?'已跳过 '+skipped+' 个不可读项目':'';
  $('gate').hidden=true;$('shelf').hidden=false;render();if(filtered.length)$('start').focus({preventScroll:true})
 }finally{$('refresh').disabled=false}
}
$('refresh').onclick=()=>rescan().then(()=>toast('书架已更新')).catch(e=>toast(e.message));
$('search').oninput=()=>render();
function resume(b){const t=prefs.read('at.'+b.key,0);return t>2&&t<b.seconds-1?t:0}
let feature=null;
function highlight(b){
 if(!b)return;
 feature=b;$('title').textContent=b.title;$('series').textContent=name(b.album);
 const at=resume(b);
 $('meta').textContent=b.count+' 幕　·　'+time(b.seconds)+(b.voice?'　·　'+b.voice+' 讲述':'');
 $('start').textContent=at?'▶　继续 '+time(at):'▶　开始阅读';
 const src=url('cover',b);if($('art').getAttribute('src')!==src)$('art').src=src;
}
function render(){
 const query=$('search').value.trim().toLowerCase(),groups=albums.filter(a=>!labels.get(a)?.hidden);
 if(!groups.includes(active))active=null;
 $('tabs').replaceChildren();
 for(const a of [null,...groups]){
  const b=btn(a===null?'全部':name(a),()=>{active=a;prefs.write('album',a);render();$('tabs').querySelector('[aria-pressed=true]').focus()});
  pressed(b,active===a);$('tabs').append(b)
 }
 filtered=all.filter(b=>visible(b)&&(active===null||b.album===active)&&[b.title,b.file,name(b.album)].join(' ').toLowerCase().includes(query));
 $('label').textContent=query?'搜索结果':active===null?'全部绘本':name(active);
 $('count').textContent=filtered.length+' 本';
 $('manage').disabled=!albums.length;
 $('hero').hidden=$('empty').hidden=true;
 $('grid').replaceChildren();
 if(!filtered.length){
  $('empty').hidden=false;$('empty').textContent=all.length?(query?'没有找到匹配的绘本':'请在「管理合集」里显示要看的合集。'):'书架里还没有绘本。把 .pbook 放入 NAS 映射的绘本目录，每个子文件夹是一个合集，然后点「刷新」。';return
 }
 $('hero').hidden=false;
 highlight(filtered.find(b=>b.key===prefs.read('last',null))||filtered[0]);
 for(const book of filtered){
  const card=btn(null,()=>open(book,false,resume(book)),'card'),img=el('img');
  img.alt='';img.loading='lazy';img.src=url('cover',book);
  card.dataset.key=book.key;card.onfocus=()=>highlight(book);
  card.append(img,el('strong',book.title),el('small',name(book.album)+'　·　'+time(book.seconds)));
  $('grid').append(card)
 }
}
$('start').onclick=()=>open(feature,false,resume(feature));
$('chain').onclick=()=>open(filtered.find(b=>b.album===feature.album),true,0);
function panel(title){
 $('dialogTitle').textContent=title;$('options').replaceChildren();$('dialog').showModal()
}
$('close').onclick=()=>$('dialog').close();
$('manage').onclick=()=>{
 panel('管理合集');
 $('options').append(el('p','名称和显示偏好只保存在这台设备上，原文件夹保持不变。','mutedText'));
 for(const a of albums){
  const row=el('div',null,'item'),input=el('input');
  input.value=name(a);input.maxLength=60;input.setAttribute('aria-label','合集名称');
  let hidden=!!labels.get(a)?.hidden;
  const save=()=>{labels.set(a,{name:input.value.trim()||a,hidden});prefs.write('labels',[...labels]);render()};
  input.onchange=save;
  const change=btn(hidden?'显示':'隐藏',()=>{hidden=!hidden;change.textContent=hidden?'显示':'隐藏';save()});
  const restore=btn('还原',()=>{labels.delete(a);input.value=name(a);hidden=false;change.textContent='隐藏';save()});
  row.append(input,change,restore);$('options').append(row)
 }
};
let current=null,detail=null,mode='wide',cc=prefs.read('cc',true),continuous=false,playlist=[],short=720;
let epoch=0,generation=0,shown=-1,target=0,raf,hideTimer,startTimer,starting=false,seekDrag=false,measured=0,late=0,lastSample=-1,lastSave=0;
const ready=new Map(),requests=new Map();
function reset(){
 generation++;for(const item of requests.values())item.abort();
 requests.clear();for(const img of ready.values())img.close();ready.clear();
 shown=-1;measured=late=0;lastSample=-1
}
function frameAt(t){return Math.max(0,Math.min(detail.frames-1,Math.floor(t*detail.fps)))}
async function fetchFrame(n){
 const id=generation,ctrl=new AbortController();requests.set(n,ctrl);
 try{
  for(let attempt=0;attempt<3;attempt++){
   if(id!==generation||n<=shown||n<target-6)return;
   try{
    const res=await fetch(url('frame',current,{f:n,short,cc:+cc,mode}),{signal:ctrl.signal});
    if(res.status===401){if(id===generation)gate();return}
    if(!res.ok)throw Error('画面读取失败');
    const bitmap=await createImageBitmap(await res.blob());
    if(id!==generation||n<=shown||n<target-6)bitmap.close();else ready.set(n,bitmap);
    return
   }catch(e){
    if(id!==generation||e.name==='AbortError')return;
    if(attempt===2){
     if(n>shown&&n>=target-6){leave();toast('未能读取画面，请检查 NAS 连接和书包')}
     return
    }
    await new Promise(resolve=>setTimeout(resolve,60*(attempt+1)))
   }
  }
 }finally{if(requests.get(n)===ctrl)requests.delete(n);if(id===generation)fill()}
}
function fill(){
 if(!detail||seekDrag||document.hidden)return;
 const head=short>720?10:14;
 for(let i=target;i<Math.min(target+head,detail.frames)&&requests.size<5;i++){
  if(i>shown&&!requests.has(i)&&!ready.has(i))fetchFrame(i)
 }
}
function show(){
 if(!detail)return;
 const t=audio.currentTime||0;
 if(!seekDrag){
  const n=frameAt(t);if(n<target-1||n>target+24)reset();target=n;
  let best=-1;
  for(const [i,img] of ready){
   if(i<=shown||i<n-6){img.close();ready.delete(i)}
   else if(i<=n&&i>best)best=i
  }
  if(best>=0){
   const img=ready.get(best);ready.delete(best);
   if(film.width!==img.width||film.height!==img.height){film.width=img.width;film.height=img.height}
   ctx.drawImage(img,0,0);img.close();shown=best;$('loading').hidden=true;
  }
  if(!audio.paused&&lastSample!==n){
   lastSample=n;measured++;if(n-shown>1)late++;
   if(measured>=24){
    if(late>4&&!+$('quality').value&&short>360)quality(short>540?540:360);
    late=measured=0
   }
   // If the renderer falls behind, let it catch up at a fixed timestamp.
   if((shown<0?measured:n-shown)>Math.max(8,detail.fps/2)&&!audio.ended){
    if(!+$('quality').value&&short>360)quality(short>540?540:360);
    audio.pause();$('loading').hidden=false;begin()
   }
   if(performance.now()-lastSave>2200){saveTime();lastSave=performance.now()}
  }
  $('at').textContent=time(t);$('bar').value=t;fill()
 }
 raf=requestAnimationFrame(show)
}
function quality(n){short=n;$('quality').options[0].text='自动 '+n+'p'}
function saveTime(){if(current&&detail)prefs.write('at.'+current.key,audio.currentTime||0)}
function seek(t){
 if(!detail)return;
 reset();audio.currentTime=Math.max(0,Math.min(t,detail.seconds-.01));
 target=frameAt(audio.currentTime);fill();reveal()
}
function reveal(){
 $('theater').classList.remove('quiet');clearTimeout(hideTimer);
 if(!audio.paused)hideTimer=setTimeout(()=>{if(!seekDrag&&!audio.paused&&!$('dialog').open)$('theater').classList.add('quiet')},2550)
}
function stop(){
 epoch++;starting=false;clearTimeout(startTimer);cancelAnimationFrame(raf);
 reset();saveTime();detail=null;current=null;audio.onloadedmetadata=null;audio.onerror=null;
 audio.pause();audio.removeAttribute('src');audio.load();seekDrag=false;ctx.clearRect(0,0,film.width,film.height);
}
function leave(){
 const last=current?.key;stop();$('dialog').close();
 if(document.fullscreenElement)document.exitFullscreen().catch(()=>{});
 $('theater').hidden=true;$('shelf').hidden=false;render();
 const card=[...$('grid').children].find(c=>c.dataset.key===last);
 (card||$('start')).focus({preventScroll:true})
}
function begin(){
 if(!detail||starting||document.hidden)return;
 const id=epoch,until=performance.now()+850;starting=true;
 function wait(){
  if(id!==epoch||!starting)return;
  if(document.hidden){starting=false;return}
  let n=Math.max(shown+1,target),end=Math.min(detail.frames,target+8);
  while(n<end&&ready.has(n))n++;
  if(shown<target||n<end&&performance.now()<until){startTimer=setTimeout(wait,15);return}
  starting=false;
  audio.play().catch(()=>{if(id===epoch){reveal();$('play').focus();toast('按确认键开始播放')}})
 }
 wait()
}
async function open(book,chain,t=0,play=true,keep=false){
 if(!book)return;
 stop();current=book;continuous=chain;pressed($('auto'),chain);pressed($('cc'),cc);
 if(!keep)playlist=all.filter(b=>b.album===book.album);
 const id=epoch;
 prefs.write('last',book.key);
 $('shelf').hidden=true;$('theater').hidden=false;$('loading').hidden=false;$('now').textContent=book.title;
 $('play').textContent='播放';$('play').focus();reveal();
 quality(+$('quality').value||720);
 try{
  const meta=await api(url('detail',book));
  if(id!==epoch)return;
  if(!meta.trail)mode='wide';$('mode').hidden=!meta.trail;$('mode').textContent=mode==='wide'?'竖屏':'横屏';
  $('bar').max=meta.seconds;$('end').textContent=time(meta.seconds);
  audio.onloadedmetadata=()=>{
    if(id!==epoch)return;
    detail=meta;seek(t);show();if(play)begin()
  };
  audio.onerror=()=>{if(id===epoch){leave();toast('原声音轨读取失败')}};
  audio.src=url('audio',book,{mode})
 }catch(e){if(id===epoch){leave();toast(e.message)}}
}
function toggle(){
 if(starting){starting=false;reveal();return}
 if(!detail)return;
 if(audio.paused){if(audio.ended)seek(0);begin()}else audio.pause()
}
audio.onplay=()=>{$('play').textContent='暂停';reveal()};
audio.onpause=()=>{$('play').textContent='播放';saveTime();reveal()};
audio.onended=()=>{
 if(!current)return;
 const next=playlist[playlist.findIndex(b=>b.key===current.key)+1];
 if(continuous&&next)open(next,true,0,true,true);else leave()
};
$('film').onclick=$('play').onclick=toggle;$('back').onclick=leave;
$('theater').onpointermove=reveal;$('theater').onfocusin=reveal;
$('bar').oninput=()=>{seekDrag=true;$('at').textContent=time(+$('bar').value)};
$('bar').onchange=()=>{seekDrag=false;seek(+$('bar').value)};$('bar').onpointercancel=()=>seekDrag=false;
$('auto').onclick=()=>{continuous=!continuous;pressed($('auto'),continuous);toast(continuous?'本合集连续播放':'单本播放')};
$('cc').onclick=()=>{cc=!cc;prefs.write('cc',cc);pressed($('cc'),cc);reset();fill();reveal()};
$('mode').onclick=()=>{if(detail){mode=mode==='wide'?'tall':'wide';open(current,continuous,audio.currentTime,!audio.paused,true)}};
$('quality').onchange=()=>{quality(+$('quality').value||720);reset();fill();$('play').focus()};
$('full').onclick=async()=>{try{if(document.fullscreenElement)await document.exitFullscreen();else await $('theater').requestFullscreen()}catch{toast('浏览器不支持全屏')}};
function hop(step){
 if(!detail)return;
 let n=0;detail.chapters.forEach((c,i)=>{if(c.start<=audio.currentTime+.01)n=i});
 const ch=detail.chapters[Math.max(0,n+step)];if(ch)seek(ch.start);else toast('已经是最后一幕')
}
$('prev').onclick=()=>hop(-1);$('next').onclick=()=>hop(1);
$('chapters').onclick=()=>{
 if(!detail)return;
 starting=false;audio.pause();panel('分镜目录');
 detail.chapters.forEach((c,i)=>{
  const row=btn(null,()=>{$('dialog').close();seek(c.start);begin()},'chapter');
  const img=el('img');img.loading='lazy';img.src=url('thumb',current,{n:i,mode});img.alt='';
  row.append(img,el('span',time(c.start)+'　'+(c.label||'第 '+(i+1)+' 幕')));$('options').append(row)
 })
};
document.addEventListener('visibilitychange',()=>{if(document.hidden){starting=false;audio.pause()}else fill()});
window.addEventListener('pagehide',saveTime);
function move(dir){
 const area=$('dialog').open?$('dialog'):current?$('theater'):$('shelf');
 const options=[...area.querySelectorAll('button,input,select')].filter(b=>!b.disabled&&b.getClientRects().length);
 const origin=document.activeElement;if(!options.includes(origin)){options[0]?.focus();return}
 const center=b=>{const r=b.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]};
 const [x,y]=center(origin);let best=null,score=Infinity;
 for(const b of options){
  const [u,v]=center(b),xx=u-x,yy=v-y;
  const d=dir==='ArrowRight'?xx:dir==='ArrowLeft'?-xx:dir==='ArrowUp'?-yy:yy;
  const cross=Math.abs(dir==='ArrowLeft'||dir==='ArrowRight'?yy:xx);
  const cost=d+cross*2.8;
  if(d>5&&cost<score){score=cost;best=b}
 }
 if(best){best.focus({preventScroll:true});best.scrollIntoView({block:'nearest',inline:'nearest'})}
}
document.addEventListener('keydown',e=>{
 const key=e.key,edit=['search','text','password'].includes(e.target.type);
 if(edit&&key!=='ArrowDown'&&key!=='ArrowUp')return;
 if(key==='Escape'||key==='Backspace'||key==='GoBack'){
  if($('dialog').open){e.preventDefault();$('dialog').close();return}
  if(current&&!document.fullscreenElement){e.preventDefault();leave()}return
 }
 if(current&&!$('dialog').open){
  const hidden=$('theater').classList.contains('quiet');reveal();
  if(e.code==='Space'||key==='MediaPlayPause'||hidden&&key==='Enter'){e.preventDefault();toggle();return}
  if(hidden&&key.startsWith('Arrow')){$('play').focus();e.preventDefault();return}
 }
 if(key.startsWith('Arrow')&&$('gate').hidden){
  if(e.target.tagName==='SELECT'&&(key==='ArrowUp'||key==='ArrowDown'))return;
  if(e.target.type==='range'&&(key==='ArrowRight'||key==='ArrowLeft')){e.preventDefault();seek(audio.currentTime+(key==='ArrowRight'?10:-10));return}
  e.preventDefault();move(key)
 }
});
rescan().catch(e=>{gate();if(!e.message.includes('请先登录'))$('reason').textContent=e.message})
