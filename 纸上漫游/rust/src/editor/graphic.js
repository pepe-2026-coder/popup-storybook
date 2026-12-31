'use strict';
// The WebAssembly core expands the original rigs, contacts and camera curves.
// Browser-native paths are retained, with per-part texture caches for playback.
window.createRenderer = async function(canvas, data, wasm, inspect=null) {
  const W=1920,H=1080, k=Math.PI/180, shots=data.shots, fps=data.fps;
  canvas.width=W; canvas.height=H;
  const ctx=canvas.getContext('2d',{alpha:false}), decoder=new TextDecoder();
  const make=(w,h)=>Object.assign(document.createElement('canvas'),{width:w,height:h});
  const still=async url=>{const im=new Image(); im.src=url; await im.decode(); return im;};
  const tile=await still(data.tile);
  const stock=data.paper && await still(data.paper),back=data.back && await still(data.back);
  const clamp=x=>Math.min(1,Math.max(0,x)), ease=x=>(x=clamp(x),x*x*(3-2*x));
  function value(a,t,s) {
    if(!Array.isArray(a)||!a.length)return Number(a)||0;
    const at=x=>typeof x==='string'?(s._anchors?.[x.slice(1).split(':')[0]]||0)+Number(x.split(':')[1]||0):x*s._seconds;
    let [u,b]=a[0]; u=at(u);
    for(let i=1;i<a.length;i++){
      const v=at(a[i][0]),z=a[i][1];
      if(t<=v)return b+(z-b)*ease((t-u)/Math.max(.000000001,v-u));
      u=v;b=z;
    }
    return b;
  }
  async function load(doc,actor) {
    const [left,top,w,h]=doc.bounds;
    const im=doc.image && await still(doc.image);
    const layers=(doc.layers||[]).filter(x=>!x.hidden).map(l=>({...l,path:new Path2D(l.d)}));
    const cache=new Map();
    function texture(tag=''){
      if(cache.has(tag))return cache.get(tag);
      const scale=im?1:Math.min(actor?1.7:1,2048/Math.max(w,h));
      const img=make(Math.max(1,Math.ceil(w*scale)),Math.max(1,Math.ceil(h*scale)));
      const c=img.getContext('2d');
      if(tag.startsWith('#')){
        c.drawImage(texture(),0,0);c.globalCompositeOperation='source-in';
        c.fillStyle=tag;c.fillRect(0,0,img.width,img.height);
      }else if(im)c.drawImage(im,0,0);
      else{
        c.scale(img.width/w,img.height/h);c.translate(-left,-top);
        c.beginPath();c.rect(0,0,doc.width,doc.height);c.clip();
        c.lineJoin=c.lineCap='round';
        const paper=doc.paper && c.createPattern(tile,'repeat');
        for(const layer of layers){
          if(layer.fill && layer.fill!=='none'){
            c.fillStyle=layer.fill;c.fill(layer.path,'evenodd');
            if(paper){c.fillStyle=paper;c.fill(layer.path,'evenodd');}
          }
          if(layer.stroke && layer.stroke!=='none' && layer.sw!==0){
            c.strokeStyle=layer.stroke;c.lineWidth=layer.sw??2;
            if(tag==='interior')c.globalCompositeOperation='destination-out';
            c.stroke(layer.path);c.globalCompositeOperation='source-over';
          }
        }
      }
      cache.set(tag,img);return img;
    }
    return texture;
  }
  const parts=new Map(await Promise.all(Object.entries(data.assets).map(async ([id,doc])=>[id,await load(doc,true)])));
  const skies=await Promise.all(data.pool.map(x=>load(x,false)));
  const sky=name=>skies[data.skies[name]]?.();
  function polygon(c,points,color){
    c.beginPath();c.moveTo(...points[0]);
    for(let i=1;i<points.length;i++)c.lineTo(...points[i]);
    c.closePath();if(color){c.fillStyle=color;c.fill();}
  }
  function shade(c,y,a,b){
    const g=c.createLinearGradient(0,y,0,H);g.addColorStop(0,a);g.addColorStop(1,b);
    c.fillStyle=g;c.fillRect(0,y,W,H-y);
  }
  // Projective image mapping. Use one affine transform when opposite sides
  // agree to within a pixel. Foreshortened pages are subdivided in both axes.
  function map(c,img,q,alpha=1,ox=0,oy=0,src=null){
    if(alpha<=.001 || !img)return;
    const [a,b,d,e]=q,w=img.width,h=img.height;
    const ux=b[0]-d[0],uy=b[1]-d[1],vx=e[0]-d[0],vy=e[1]-d[1];
    const cx=a[0]-b[0]+d[0]-e[0],cy=a[1]-b[1]+d[1]-e[1],det=ux*vy-uy*vx;
    if(Math.abs(det)<.0001)return;
    const g=(cx*vy-cy*vx)/det,j=(ux*cy-uy*cx)/det;
    const X=b[0]*(1+g)-a[0],Y=b[1]*(1+g)-a[1],R=e[0]*(1+j)-a[0],S=e[1]*(1+j)-a[1];
    const point=(u,v)=>{const z=1+g*u+j*v;return [(a[0]+X*u+R*v)/z,(a[1]+Y*u+S*v)/z];};
    const size=Math.hypot(cx,cy);
    c.save();c.globalAlpha=clamp(alpha);c.translate(ox,oy);
    if(size<2 || src || (img.width<1024 && size<8)){
      c.transform((b[0]-a[0]-vx)/2/w,(b[1]-a[1]-vy)/2/w,(e[0]-a[0]-ux)/2/h,(e[1]-a[1]-uy)/2/h,a[0]-cx/4,a[1]-cy/4);
      if(src)c.drawImage(img,...src,0,0,w,h);else c.drawImage(img,0,0);
    }else{
      const n=Math.min(10,Math.ceil(Math.sqrt(size/1.8)));
      const dx=w/n,dy=h/n;
      function tri(p,l,r,x,y,sign){
        const ax=(l[0]-p[0])*sign/dx,ay=(l[1]-p[1])*sign/dx,bx=(r[0]-p[0])*sign/dy,by=(r[1]-p[1])*sign/dy;
        const mx=(p[0]+l[0]+r[0])/3,my=(p[1]+l[1]+r[1])/3;
        c.save();polygon(c,[p,l,r].map(([u,v])=>{const t=.9/Math.max(1,Math.hypot(u-mx,v-my));return [u+(u-mx)*t,v+(v-my)*t];}));c.clip();
        c.transform(ax,ay,bx,by,p[0]-ax*x-bx*y,p[1]-ay*x-by*y);c.drawImage(img,0,0);c.restore();
      }
      for(let row=0;row<n;row++)for(let col=0;col<n;col++){
        const tl=point(col/n,row/n),tr=point((col+1)/n,row/n),br=point((col+1)/n,(row+1)/n),bl=point(col/n,(row+1)/n);
        tri(tl,tr,bl,col*dx,row*dy,1);tri(br,bl,tr,(col+1)*dx,(row+1)*dy,-1);
      }
    }
    c.restore();
  }
  function cards(c,all){
    for(const p of all){
      const opacity=p.shadow*p.a;
      if(opacity<.001)continue;
      map(c,parts.get(p.asset)('#48311e'),p.sq,opacity*.24);
      if(p.joint||!p.floor)continue;
      const [x,y,r,a]=p.floor;
      c.fillStyle='rgba(68,39,19,'+clamp(a)+')';
      for(let i=1;i<=5;i++){c.beginPath();c.ellipse(x,y,r*i/5,Math.max(H*.008,r*.12)*i/5,0,0,Math.PI*2);c.fill();}
    }
    for(let i=0;i<all.length;){
      const first=all[i];let end=i+1;
      while(end<all.length && first.weld && all[end].weld===first.weld)end++;
      for(let m=i;m<end;m++){
        const p=all[m],art=parts.get(p.asset);
        if(!art)throw new Error('缺少素材 '+p.asset);
        if(!p.joint){
          const d=H/430;
          map(c,art('#874e29'),p.q,p.a*.88,d,1.45*d);map(c,art('#fff1c2'),p.q,p.a,-.46*d,-.7*d);
        }
        if(p.front){c.save();polygon(c,p.front);c.clip();}
        map(c,art(),p.q,p.a);
        if(p.front)c.restore();
      }
      if(end>i+1)for(let m=i;m<end;m++){
        const p=all[m];map(c,parts.get(p.asset)('interior'),p.q,p.a);
      }
      i=end;
    }
  }
  function spread(c,i,t) {
    const s=shots[i],ptr=wasm.scene(i,t);
    const state=JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer,ptr,wasm.len())));
    if(state.error)throw new Error(state.error);
    if(inspect){
      inspect(state,parts);
      if(state.backdrop){
        c.fillStyle=state.backdrop;c.fillRect(0,0,W,H);
        cards(c,state.cards);return;
      }
    }
    const m=state.cam,sa=Math.sin(k*m.angle),ca=Math.cos(k*m.angle),sp=Math.sin(k*m.pitch),cp=Math.cos(k*m.pitch);
    function project(x,y,z){
      x-=m.x;y-=m.y;z-=m.z;
      const depth=z*ca+x*sa,f=m.distance*H/Math.max(.01,m.span)/Math.max(.1,m.distance-depth*cp-y*sp);
      return [W/2+f*(x*ca-z*sa),H/2-f*(y*cp-depth*sp)];
    }
    const plane=(y,x,z)=>[project(-x,y,-z),project(x,y,-z),project(x,y,z),project(-x,y,z)];
    const page=plane(0,5.28,2.85),seam=Math.max(page[0][1],page[1][1])+H*.04;
    shade(c,0,'#152f32','#385a32');
    const im=sky(s.sky),ar=im.width/im.height,sh=Math.max(H*.79,seam+H*.085,W*1.16/ar),sw=sh*ar;
    c.drawImage(im,Math.min(0,Math.max(W-sw,(W-sw)*.5-H*(sa*.13-m.x*.025))),seam-sh*.89,sw,sh);
    for(const [y,x,z,col] of [[-.28,5.44,3.01,'#502524'],[-.22,5.44,3.01,'#a3462c'],[-.2,5.4,2.97,'#d49646'],[-.18,5.4,2.97,'#7f3525']])polygon(c,plane(y,x,z),col);
    for(let n=0;n<9;n++)polygon(c,plane(-.17+n*.02,5.278+Math.sin(n*9)*.018,2.85+Math.cos(n*5)*.016),['#aa7941','#e0b36f','#ffedbf'][n%3]);
    const paper=data.pool[data.skies[s.paper]];
    if(paper?.layers?.length===1 && !paper.paper && !paper.layers[0].stroke && paper.layers[0].fill && /^M0 0L[\d.]+ 0L[\d.]+ [\d.]+L0 [\d.]+Z$/.test(paper.layers[0].d)){
      polygon(c,page,paper.layers[0].fill);
    }else map(c,sky(s.paper)||stock,page);
    polygon(c,[[-.14,-.015,2.85],[.14,-.015,2.85],[.19,-.38,3.2],[.045,-.31,3.13],[-.11,-.4,3.21]].map(p=>project(...p)),'#b33b24');
    cards(c,state.cards);
    if(state.turn!=null && back){
      const u=state.turn;
      const edge=n=>{const q=n/32,a=Math.PI*ease(u)+.32*Math.sin(Math.PI*u)*(1-q),x=5.3*q*Math.cos(a),y=5.3*q*Math.sin(a);return [project(x,y,-2.85),project(x,y,2.85)];};
      for(let j=0;j<32;j++){
        const a=edge(j),b=edge(j+1),points=[a[0],b[0],b[1],a[1]];
        map(c,back,points,1,0,0,[back.width*j/32,0,back.width/32,back.height]);
        polygon(c,points,'rgba(106,56,28,'+(.25*Math.sin(Math.PI*u)*(1-j/32))+')');
      }
    }
    if(s.tint){c.save();c.globalAlpha=clamp(value(s.tint[1],t,s));c.fillStyle=s.tint[0];c.fillRect(0,0,W,H);c.restore();}
    const now=t+s._first/fps;
    for(let n=0;n<Math.min(400,s.dust??21);n++){
      const x=(n*.61803+.012*now+.01*Math.sin(now+n)+1)%1*W;
      const y=(n*.372-.019*now+.018*Math.cos(.68*now+n)+100)%1*H*.82;
      c.fillStyle='rgba(255,247,195,'+(.38+.29*Math.sin(1.5*now+n))+')';c.beginPath();c.arc(x,y,H*(.001+(n%3)*.0008),0,Math.PI*2);c.fill();
    }
  }
  function text(msg,y,sz,max,title,a){
    if(a<=.001||!msg)return;
    ctx.save();ctx.globalAlpha=clamp(a);ctx.textAlign='center';ctx.lineJoin='round';
    const font=title?'KaiTi,STKaiti,serif':'"Microsoft YaHei","PingFang SC",sans-serif';
    ctx.font=sz+'px '+font;
    sz*=Math.min(1,max/Math.max(1,ctx.measureText(msg).width));ctx.font=sz+'px '+font;
    const paint=title?[[.064,'#7a4424',.112],[0,'#ffe7a6',.108],[0,'#fff4cd',.071],[0,'#a33823',.019],[0,'#972a1b',0]]:[[.045,'#281811',.139],[0,'#fff2d5',.012],[0,'#fff5d9',0]];
    for(const [dy,col,line] of paint){
      if(line>0){ctx.lineWidth=line*sz;ctx.strokeStyle=col;ctx.strokeText(msg,W/2,y+dy*sz);}
      else{ctx.fillStyle=col;ctx.fillText(msg,W/2,y);}
    }
    ctx.restore();
  }
  const aux=make(W,H), overlay=aux.getContext('2d',{alpha:false});
  return function paint(frame,cc){
    const f=Math.max(0,Math.min(data.frames-1,Math.floor(frame)));
    let i=shots.length-1;while(i>0&&shots[i]._first>f)i--;
    const s=shots[i],t=(f-s._first)/fps;
    if(inspect){spread(ctx,i,t);return;}
    let dissolved=false;
    for(const right of [i,i+1]){
      if(!right||!shots[right]?.dissolve)continue;
      const len=shots[right-1]._seconds,r=Math.min(shots[right].dissolve,len,shots[right]._seconds)*.5,off=i===right?t:t-len;
      if(Math.abs(off)>=r)continue;
      const u=(r+off)/(2*r);
      spread(ctx,right-1,len-r*(1-u)**2);spread(overlay,right,r*u*u);
      ctx.globalAlpha=ease(u);ctx.drawImage(aux,0,0);ctx.globalAlpha=1;dissolved=true;break;
    }
    if(!dissolved)spread(ctx,i,t);
    if(s.title){
      const len=Math.min(s.titleSeconds??3.6,s._seconds),alpha=ease((len-t)/Math.max(.001,Math.min(.6,len*.36)));
      if(i===0){
        const msg=s.title.split('\n').join(' '),size=Math.min(155,.855*.75*H/(Array.from(msg).length+.13));
        text(msg,H*.169+.3*size,size,.855*.75*H,true,alpha);
      }else text(s.title,H*.22,H*.163,W*.84,true,Math.min(alpha,ease((t+.28)/.42)));
    }
    if(s.lesson){
      const width=Math.min(W*.91,Array.from(s.lesson).length*.09*H+H*.2),a=ease((t-.24)/.48);
      ctx.save();ctx.globalAlpha=a;
      for(const [dy,col,pad] of [[.009,'#86412152',0],[0,'#fdf0d0fa',0],[0,'#ffda86',.008]]){
        ctx.beginPath();ctx.roundRect((W-width)*.5+pad*H,H*(.082+dy+pad),width-pad*2*H,H*(.146-pad*2),.064*H);
        ctx.fillStyle=col;ctx.fill();
      }
      ctx.restore();text(s.lesson,H*(.155+.09*.32),.09*H,width-H*.11,true,a);
    }
    const line=cc && s.lines?.find(l=>l._at<=t && t<l._end);
    if(line){shade(ctx,H*.76,'#18070500','#1f120e7f');line.text.split('\n').reverse().forEach((str,j)=>text(str,H*(.925-.045*1.34*j),H*.045,W*.88,false,1));}
    if(data.fadeOut>0){ctx.fillStyle='rgba(33,23,15,'+(1-ease((data.frames-1-f)/fps/data.fadeOut))+')';ctx.fillRect(0,0,W,H);}
  };
};
