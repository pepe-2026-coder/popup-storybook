"use strict";
const $ = id => document.getElementById(id);
const svg = (name, attrs, parent) => {
  const el = document.createElementNS("http://www.w3.org/2000/svg",name);
  for(const [k,v] of Object.entries(attrs)) el.setAttribute(k,v);
  if(parent) parent.append(el);
  return el;
};
const icons = {
  plus:"M12 5V19M5 12H19",minus:"M5 12H19",close:"M6 6L18 18M6 18L18 6",
  folder:"M3 18V5H10L13 8H21V11M3 19H19L22 11H6Z",save:"M4 4H16L20 8V20H4ZM8 4V10H15V4M8 20V14H16V20",
  down:"M12 3V15M7 10L12 15L17 10M4 15V20H20V15",box:"M3 7L12 2L21 7V17L12 22L3 17ZM3 7L12 12L21 7M12 12V22M8 5L16 9",
  undo:"M9 5L4 10L9 15M4 10H15A5 5 0 0 1 15 20H13",redo:"M15 5L20 10L15 15M20 10H9A5 5 0 0 0 9 20H11",
  copy:"M8 8H20V20H8ZM4 15V4H15",trash:"M3 6H21M9 6V3H15V6M6 6L7 21H17L18 6M10 10V17M14 10V17",
  up:"M5 4H19M12 20V8M6 14L12 8L18 14",lower:"M5 20H19M12 4V16M6 10L12 16L18 10",
  fit:"M9 4H4V9M15 4H20V9M4 15V20H9M15 20H20V15",grid:"M3 3H21V21H3ZM3 9H21M3 15H21M9 3V21M15 3V21",
  edit:"M4 16L16 4L20 8L8 20H4ZM13 7L17 11",help:"M22 12A10 10 0 1 1 2 12A10 10 0 1 1 22 12M9 9A3 3 0 1 1 14 11L12 13V14M12 17V17.2",
  eye:"M2 12Q12 -2 22 12Q12 26 2 12ZM15 12A3 3 0 1 1 9 12A3 3 0 1 1 15 12",off:"M3 3L21 21M8 6Q16 3 22 12L19 16M5 8L2 12Q9 21 16 18",
  select:"M5 3L20 13L13 14L10 21Z",node:"M4 17Q11 1 20 17M2 16H6V20H2ZM18 16H22V20H18ZM10 7H14V11H10ZM4 9H10M14 9H20",
  pen:"M3 21L7 7L15 5L19 9L17 17ZM3 21L10 14M13 12A1.6 1.6 0 1 1 9.8 12A1.6 1.6 0 1 1 13 12M14 4L17 1L23 7L20 10",
  pencil:"M3 21Q10 21 9 16L19 6Q21 4 19 3Q18 2 16 4L6 14Q2 15 3 21ZM6 14L9 16M13 20Q18 16 21 20",
  rect:"M4 4H20V20H4Z",oval:"M21 12A9 9 0 1 1 3 12A9 9 0 1 1 21 12",
  star:"M12 2L15 9L22 10L17 15L18 22L12 18L6 22L7 15L2 10L9 9Z",
  hand:"M7 12V5A1.5 1.5 0 0 1 10 5V10V3A1.5 1.5 0 0 1 13 3V10V4A1.5 1.5 0 0 1 16 4V11V6A1.5 1.5 0 0 1 19 6V14Q19 22 13 22Q8 22 6 18L2 12Q2 9 5 10Z"
};
function icon(id){
  const s=svg("svg",{viewBox:"0 0 24 24",class:"icon","aria-hidden":true});
  svg("path",{d:icons[id]},s);
  return s;
}
document.querySelectorAll("[data-icon]").forEach(b=>{
  b.prepend(icon(b.dataset.icon));
  if(b.title)b.setAttribute("aria-label",b.title);
});
const tools = {
  select:["选择","V","拖动移动，拖角缩放，顶部圆点旋转。Shift 多选，双击编辑节点"],
  node:["节点","A","拖动锚点或手柄，双击锚点切换曲直，双击路径插点"],
  pen:["钢笔","P","点击落点，拖出曲线。点起点闭合，Enter 完成，Esc 取消"],
  pencil:["手绘","B","按住拖动绘制，回到起点附近闭合"],
  rect:["矩形","R","拖动画矩形，按住 Shift 画正方形"],
  oval:["椭圆","O","拖动画椭圆，按住 Shift 画圆"],
  star:["星形","S","从中心向外拖动画星形"],
  hand:["抓手","H","拖动画布，滚轮缩放，按 0 适合窗口"]
};
for(const [id,[name,key,hint]] of Object.entries(tools)){
  if(["pen","rect","hand"].includes(id))$("tools").append(document.createElement("hr"));
  const b=document.createElement("button");
  b.id="t-"+id;b.title=name+" ("+key+") · "+hint;b.append(icon(id),name);
  b.onclick=()=>setTool(id);
  $("tools").append(b);
}
const palette=["#172F54","#3058A5","#4778C7","#9FD9DF","#54BCCB","#63B890","#FFBB46","#FFE7BB","#FF9689","#FFFFFF"];
for(const hex of palette){
  const b=document.createElement("button");
  b.style.background=hex;b.title="填充 "+hex+" · Shift 设置描边";b.setAttribute("aria-label",b.title);
  b.onclick=e=>paint(e.shiftKey?"stroke":"fill",hex);
  $("palette").append(b);
}
const boolButtons=[...document.querySelectorAll("[data-op]")];
for(const b of boolButtons){
  const s=svg("svg",{viewBox:"0 0 26 24","aria-hidden":true});
  const a="M2 2H17V17H2Z",c="M9 8H24V23H9Z";
  svg("path",{d:a+c,stroke:"currentColor","stroke-width":1.3,fill:"none",opacity:.45},s);
  svg("path",{d:{union:a+c,difference:"M2 2H17V8H9V17H2Z",intersect:"M9 8H17V17H9Z",xor:a+c}[b.dataset.op],fill:"currentColor","fill-rule":b.dataset.op==="xor"?"evenodd":"nonzero"},s);
  b.prepend(s);b.onclick=()=>combine(b.dataset.op,b.textContent);
}
let timer;
function note(message){
  const n=$("notice");n.textContent=message;n.hidden=false;
  clearTimeout(timer);timer=setTimeout(()=>n.hidden=true,3400);
}
async function api(op,data={}){
  const response=await fetch(op,{method:"POST",headers:{"X-PBook":"1","Content-Type":"application/json"},body:JSON.stringify(data)});
  if(!response.ok)throw new Error((await response.json()).error);
  return op==="png"?response.blob():response.json();
}
window.addEventListener("unhandledrejection",e=>{e.preventDefault();note(e.reason?.message||"请求失败，请重新打开画室")});
setInterval(()=>fetch("ping").catch(()=>note("服务已断开，请先导出 JSON 备份")),45000);

// Absolute SVG paths are edited as contours of anchors with optional cubic handles.
const xy=(x,y)=>[x,y],dist=(a,b)=>Math.hypot(a[0]-b[0],a[1]-b[1]);
const mix=(a,b,t)=>[a[0]+(b[0]-a[0])*t,a[1]+(b[1]-a[1])*t];
const coord=p=>p.map(v=>+v.toFixed(3)).join(" ");
function parse(d){
  const tokens=d.match(/[MLQCZ]|[-+]?(?:\d+\.?\d*|\.\d+)(?:[Ee][+-]?\d+)?/g)||[];
  const contours=[];
  let i=0,cmd,cur;
  function point(){
    const p=[Number(tokens[i++]),Number(tokens[i++])];
    if(!p.every(Number.isFinite))throw Error("路径坐标无效");
    return p;
  }
  while(i<tokens.length){
    if(/^[MLQCZ]$/.test(tokens[i]))cmd=tokens[i++];
    if(cmd==="M"){
      cur={nodes:[{p:point()}],closed:false};contours.push(cur);cmd="L";continue;
    }
    if(!cur || !cmd)throw Error("不支持的路径");
    const nodes=cur.nodes,last=nodes.at(-1);
    if(cmd==="Z"){
      if(nodes.length>1&&dist(last.p,nodes[0].p)<.0001){
        nodes[0].in=nodes.pop().in;
      }
      cur.closed=true;cmd=null;continue;
    }
    const next={};
    if(cmd==="C"){last.out=point();next.in=point();next.p=point()}
    else if(cmd==="Q"){
      const control=point();next.p=point();
      last.out=mix(last.p,control,2/3);next.in=mix(next.p,control,2/3);
    }else next.p=point();
    nodes.push(next);
  }
  return contours;
}
function encode(contours){
  return contours.map(({nodes,closed})=>{
    if(!nodes.length)return "";
    let s="M"+coord(nodes[0].p);
    for(let i=1;i<nodes.length+(closed?1:0);i++){
      const a=nodes[i-1],b=nodes[i%nodes.length];
      if(a.out||b.in)s+="C"+coord(a.out||a.p)+" "+coord(b.in||b.p)+" "+coord(b.p);
      else if(i<nodes.length)s+="L"+coord(b.p);
    }
    return s+(closed?"Z":"");
  }).join("");
}
function transform(d,f){
  const cs=parse(d);
  for(const {nodes} of cs)for(const n of nodes)for(const k of ["p","in","out"])if(n[k])n[k]=f(n[k]);
  return encode(cs);
}
function toggleSmooth(nodes,i,closed){
  const n=nodes[i],size=nodes.length;
  if(n.in||n.out){delete n.in;delete n.out;return}
  const a=nodes[(i+size-1)%size].p,b=nodes[(i+1)%size].p;
  const v=[(b[0]-a[0])/6,(b[1]-a[1])/6];
  if(i||closed)n.in=[n.p[0]-v[0],n.p[1]-v[1]];
  if(i<size-1||closed)n.out=[n.p[0]+v[0],n.p[1]+v[1]];
}
function splitAt(contours,point){
  let best=Infinity,hit;
  for(const {nodes,closed} of contours){
    for(let i=0;i<nodes.length-(closed?0:1);i++){
      const a=nodes[i],b=nodes[(i+1)%nodes.length];
      for(let j=1;j<100;j++){
        const t=j/100;
        const p=mix(a.p,a.out||a.p,t),q=mix(a.out||a.p,b.in||b.p,t),r=mix(b.in||b.p,b.p,t);
        const l=mix(p,q,t),h=mix(q,r,t),mid=mix(l,h,t),delta=dist(mid,point);
        if(delta<best){best=delta;hit={nodes,i,a,b,p,r,l,h,mid}}
      }
    }
  }
  if(!hit||best>10/view.z)return false;
  const {nodes,i,a,b,p,r,l,h,mid}=hit,n={p:mid};
  if(a.out||b.in){a.out=p;n.in=l;n.out=h;b.in=r}
  nodes.splice(i+1,0,n);return true;
}
function shape(kind,a,b,lock){
  let [x,y]=a,[u,v]=b;
  if(lock){const w=Math.max(Math.abs(u-x),Math.abs(v-y));u=x+(u<x?-w:w);v=y+(v<y?-w:w)}
  if(kind==="rect")return "M"+coord(a)+"L"+coord([u,y])+"L"+coord([u,v])+"L"+coord([x,v])+"Z";
  const nodes=[];
  if(kind==="star"){
    const r=dist(a,b),angle=Math.atan2(b[1]-a[1],b[0]-a[0]);
    for(let i=0;i<10;i++){
      const t=angle+i*Math.PI/5,k=i%2?r*.46:r;
      nodes.push({p:[x+k*Math.cos(t),y+k*Math.sin(t)]});
    }
  }else{
    const rx=(u-x)/2,ry=(v-y)/2,k=.55228475;
    for(let i=0;i<4;i++){
      const c=Math.cos(i*Math.PI/2),s=Math.sin(i*Math.PI/2);
      const p=[x+rx*(1+c),y+ry*(1+s)];
      nodes.push({p,in:[p[0]+k*s*rx,p[1]-k*c*ry],out:[p[0]-k*s*rx,p[1]+k*c*ry]});
    }
  }
  return encode([{nodes,closed:true}]);
}

let doc={version:1,name:"未命名",width:960,height:720,layers:[]};
let sel=[],tool="select",ink={fill:"#4778C7",stroke:"none",sw:4},gesture=null,pen=null,focusNode=null;
let back=[],forward=[],saved="",status="未保存",space=false;
const board=$("board"),view={x:0,y:0,z:1,fit:true},blue="#305be1";
const snapshot=()=>JSON.stringify({doc,sel});
const selected=()=>sel.map(i=>doc.layers[i]);
const sameDoc=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
function checkpoint(prev){
  if(!prev||sameDoc(JSON.parse(prev).doc,doc))return;
  back.push(prev);forward=[];
  if(back.length>80||back.reduce((sum,s)=>sum+s.length,0)>12000000)back.shift();
}
function change(fn){
  if(gesture||pen)return;
  const prev=snapshot();fn();checkpoint(prev);draw();
}
function restore(src,dest){
  if(!src.length||gesture||pen)return;
  dest.push(snapshot());({doc,sel}=JSON.parse(src.pop()));focusNode=null;draw();
}
function select(i,add=false){
  if(pen||gesture||doc.layers[i]?.hidden)return;
  focusNode=null;
  if(i==null)sel=[];
  else if(add)sel=sel.includes(i)?sel.filter(j=>j!==i):[...sel,i];
  else sel=[i];
  if(tool!=="node"||sel.length>1)tool="select";
  draw();
}
function setTool(id){
  if(gesture)return;
  if(pen&&id!=="pen"){if(pen.nodes.length>1)finishPen(false);else pen=null}
  tool=id;focusNode=null;
  if(!["node","select","hand"].includes(tool))sel=[];
  if(tool==="node"&&sel.length>1)sel=[sel.at(-1)];
  draw();
}
function dirty(){return JSON.stringify(doc)!==saved}
function loadDoc(data,msg){
  if(!data.layers.every(l=>parse(l.d).length))throw Error("画稿路径无效");
  doc=data;sel=[];tool="select";gesture=pen=focusNode=null;
  back=[];forward=[];saved=JSON.stringify(doc);status=msg;fit();draw();
}
function paint(key,value){
  if(gesture||pen)return;
  ink[key]=value;
  if(key==="stroke"&&value!=="none"&&!ink.sw)ink.sw=3;
  change(()=>{
    for(const l of selected()){
      l[key]=value;
      if(key==="stroke"&&value!=="none"&&l.sw===0)l.sw=3;
    }
  });
}
function removeSelection(){
  if(!sel.length)return;
  change(()=>{
    if(tool==="node"&&focusNode){
      const cs=parse(selected()[0].d),c=cs[focusNode.c];
      if(c.nodes.length<=2){note("请保留至少两个锚点");return}
      c.nodes.splice(focusNode.i,1);selected()[0].d=encode(cs);focusNode=null;
    }else{
      doc.layers=doc.layers.filter((_,i)=>!sel.includes(i));sel=[];focusNode=null;
    }
  });
}
function duplicate(){
  if(!sel.length)return;
  change(()=>{
    const copies=[...sel].sort((a,b)=>a-b).map(i=>({...doc.layers[i],name:doc.layers[i].name.slice(0,84)+" 副本",
      d:transform(doc.layers[i].d,([x,y])=>[x+18,y+18])}));
    sel=copies.map(l=>doc.layers.push(l)-1);focusNode=null;
  });
}
function moveLayer(step){
  if(sel.length!==1||!doc.layers[sel[0]+step])return;
  change(()=>{
    const i=sel[0];doc.layers.splice(i+step,0,...doc.layers.splice(i,1));sel=[i+step];
  });
}
async function combine(op,name){
  if(sel.length<2||gesture||pen)return;
  const before=snapshot(),ids=[...sel].sort((a,b)=>a-b);
  const paths=ids.map(i=>doc.layers[i].d);
  const res=await api("boolean",{op,paths});
  if(before!==snapshot()||gesture||pen)return;
  const d=encode(parse(res.d));
  change(()=>{
    const i=ids[0];
    doc.layers[i]={...doc.layers[i],name:name+"图形",d};
    doc.layers=doc.layers.filter((_,j)=>j===i||!ids.includes(j));sel=[i];tool="select";focusNode=null;
  });
  note(name+"完成，可双击编辑节点");
}
function attrs(l){
  return {d:l.d,fill:l.fill||"none",stroke:l.stroke||"none","stroke-width":l.sw??2,
    "stroke-linecap":"round","stroke-linejoin":"round","fill-rule":"evenodd"};
}
const paper=$("sheet"),camera=$("camera"),art=$("art"),overlay=$("overlay");
function frame(){
  camera.setAttribute("transform","translate("+view.x+" "+view.y+") scale("+view.z+")");
  $("zoom").textContent=Math.round(view.z*100)+"%";
}
function fit(){
  const w=board.clientWidth,h=board.clientHeight;
  view.z=Math.max(.01,Math.min(w*.89/doc.width,h*.87/doc.height));
  view.x=(w-doc.width*view.z)/2;view.y=(h-doc.height*view.z)/2;view.fit=true;frame();handles();
}
function zoom(f,x=board.clientWidth/2,y=board.clientHeight/2){
  const z=Math.min(32,Math.max(.02,view.z*f));
  view.x=x-(x-view.x)*z/view.z;view.y=y-(y-view.y)*z/view.z;
  view.z=z;view.fit=false;frame();handles();
}
function bbox(){
  const boxes=sel.map(i=>art.children[i].getBBox());
  const x=Math.min(...boxes.map(b=>b.x)),y=Math.min(...boxes.map(b=>b.y));
  const w=Math.max(...boxes.map(b=>b.x+b.width))-x,h=Math.max(...boxes.map(b=>b.y+b.height))-y;
  return {x,y,w,h,cx:x+w/2,cy:y+h/2};
}
function handles(){
  overlay.replaceChildren();
  const z=view.z;
  const mark=(el,a,interactive=false)=>svg(el,{fill:"none",stroke:blue,"stroke-width":1.5/z,
    "pointer-events":interactive?"all":"none",...a},overlay);
  function dot(p,a,active=false){
    return mark("circle",{cx:p[0],cy:p[1],r:(active?5:4)/z,fill:active?blue:"white",cursor:"move",...a},true);
  }
  function line(a,b){
    mark("line",{x1:a[0],y1:a[1],x2:b[0],y2:b[1],"stroke-width":1/z});
  }
  if(pen){
    if(pen.nodes.length){
      mark("path",{d:encode([pen]),stroke:ink.stroke==="none"?blue:ink.stroke,"stroke-width":Math.max(1/z,ink.sw)});
      pen.nodes.forEach((n,i)=>dot(n.p,{"data-first":i===0?"1":"0"}));
      const n=pen.nodes.at(-1);
      if(n.out){line(n.p,n.out);dot(n.out,{})}
    }
    return;
  }
  if(!sel.length||!["node","select"].includes(tool))return;
  for(const l of selected())mark("path",{d:l.d,"stroke-width":1.25/z});
  if(tool==="node"){
    parse(selected()[0].d).forEach(({nodes},c)=>{
      nodes.forEach((n,i)=>{
        for(const k of ["in","out"])if(n[k]){
          line(n.p,n[k]);dot(n[k],{r:3.3/z,"data-node":[c,i,k].join(",")});
        }
      });
      nodes.forEach((n,i)=>dot(n.p,{"data-node":[c,i,"p"].join(",")},focusNode?.c===c&&focusNode.i===i));
    });
    return;
  }
  const {x,y,w,h,cx}=bbox();
  mark("rect",{x,y,width:w,height:h,"stroke-width":1/z});
  line([cx,y],[cx,y-23/z]);dot([cx,y-23/z],{"data-handle":"turn",cursor:"grab"});
  for(const [i,p] of [[x,y],[x+w,y],[x+w,y+h],[x,y+h]].entries()){
    mark("rect",{x:p[0]-4/z,y:p[1]-4/z,width:8/z,height:8/z,fill:"white",
      cursor:i%2?"nesw-resize":"nwse-resize","data-handle":i},true);
  }
}
function drawArt(){
  for(const el of [paper,$("clip")]){
    el.setAttribute("width",doc.width);el.setAttribute("height",doc.height);
  }
  art.replaceChildren();
  $("fibresOn").checked=!!doc.paper;
  if(doc.paper)art.setAttribute("filter","url(#fibres)");
  else art.removeAttribute("filter");
  doc.layers.forEach((l,i)=>{
    svg("path",{...attrs(l),"data-id":i,visibility:l.hidden?"hidden":"visible"},art);
  });
  handles();
}
function layerList(){
  const list=$("layers"),pos=list.scrollTop;list.replaceChildren();
  doc.layers.forEach((l,i)=>{
    const row=document.createElement("div");
    row.className="layer"+(sel.includes(i)?" selected":"")+(l.hidden?" dim":"");
    row.onclick=e=>select(i,e.shiftKey||e.ctrlKey);
    row.ondblclick=()=>{if(!l.hidden)rename()};
    const box=art.children[i].getBBox(),pad=(l.sw??2)/2+1;
    const t=svg("svg",{class:"thumb",viewBox:[box.x-pad,box.y-pad,box.width+2*pad,box.height+2*pad].join(" ")},row);
    svg("path",attrs(l),t);
    const label=document.createElement("span");label.className="label";label.textContent=l.name;row.append(label);
    const eye=document.createElement("button");eye.title=l.hidden?"显示":"隐藏";eye.append(icon(l.hidden?"off":"eye"));
    eye.onclick=e=>{e.stopPropagation();change(()=>{l.hidden=!l.hidden;sel=sel.filter(j=>j!==i);focusNode=null})};
    row.append(eye);list.prepend(row);
  });
  if(!doc.layers.length){
    const p=document.createElement("p");p.className="empty";p.textContent="从左侧选择工具开始绘制";list.append(p);
  }
  list.scrollTop=pos;
  $("count").textContent=doc.layers.length;
}
function draw(){
  drawArt();layerList();
  const l=selected().at(-1);
  if(l)ink={fill:l.fill||"none",stroke:l.stroke||"none",sw:l.sw??2};
  $("fill").value=ink.fill==="none"?"#ffffff":ink.fill;
  $("stroke").value=ink.stroke==="none"?"#172f54":ink.stroke;
  $("noFill").classList.toggle("active",ink.fill==="none");$("noStroke").classList.toggle("active",ink.stroke==="none");
  $("sw").value=ink.sw;
  $("selection").textContent=sel.length?"已选 "+sel.length+" 个":"绘图默认值";
  $("title").value=doc.name;
  $("state").textContent=dirty()?"未保存":status;$("state").classList.toggle("dirty",dirty());
  $("size").textContent=doc.width+" × "+doc.height;
  $("hint").textContent=tools[tool][2];
  board.style.cursor=space||tool==="hand"?"grab":tool==="select"?"default":"crosshair";
  for(const id in tools)$("t-"+id).classList.toggle("active",tool===id);
  $("undo").disabled=!back.length||!!pen;$("redo").disabled=!forward.length||!!pen;
  $("delete").disabled=$("copy").disabled=!sel.length;
  $("up").disabled=sel.length!==1||sel[0]===doc.layers.length-1;
  $("lower").disabled=sel.length!==1||sel[0]===0;
  $("rename").disabled=sel.length!==1;
  $("penbar").hidden=!pen;
  const ready=sel.length>=2&&selected().every(l=>parse(l.d).every(c=>c.closed));
  for(const b of boolButtons)b.disabled=!ready;
  $("boolNote").textContent=ready?"沿用最底层外观":sel.length>=2?"请先闭合路径":"Shift 多选闭合图形";
}

function position(e){
  const p=new DOMPoint(e.clientX,e.clientY).matrixTransform(camera.getScreenCTM().inverse());
  return [p.x,p.y];
}
function lineInk(closed){
  const out={...ink};
  if(!closed)out.fill="none";
  if(out.fill==="none"&&(out.stroke==="none"||out.sw===0)){
    out.stroke=ink.fill==="none"?"#172F54":ink.fill;out.sw=ink.sw||4;
  }
  return out;
}
function insert(d,closed,name){
  const layer={name,d,...lineInk(closed)};
  change(()=>{sel=[doc.layers.push(layer)-1];tool="select";focusNode=null});
  $("layers").scrollTop=0;
}
function finishPen(closed){
  if(!pen||gesture)return;
  if(pen.nodes.length<2){note("请至少放两个点");return}
  const c=pen;pen=null;c.closed=closed;
  if(!closed){delete c.nodes[0].in;delete c.nodes.at(-1).out}
  insert(encode([c]),closed,"钢笔路径");
}
function cancelGesture(){
  const g=gesture;gesture=null;
  if(g?.before)({doc,sel}=JSON.parse(g.before));
  if(g?.kind==="pen")pen.nodes.pop();
  if(!g||!pen?.nodes.length)pen=null;
  draw();
}
function drag(e,kind,extras={}){
  board.setPointerCapture(e.pointerId);
  gesture={kind,pointer:e.pointerId,start:position(e),before:snapshot(),...extras};
}
let lastTap=null;
board.onpointerdown=e=>{
  if(gesture||e.button>1)return;
  e.preventDefault();if(document.activeElement instanceof HTMLInputElement)document.activeElement.blur();
  const p=position(e),a=e.target.dataset;
  const id=a.id===undefined?null:Number(a.id);
  const now=performance.now();
  const twice=lastTap&&now-lastTap.time<380&&dist(p,lastTap.p)*view.z<5;
  lastTap=twice?null:{p,time:now};
  if(space||tool==="hand"||e.button===1){
    drag(e,"pan",{mouse:[e.clientX,e.clientY],x:view.x,y:view.y});return;
  }
  if(tool==="pen"){
    if(pen&&pen.nodes.length>=2&&dist(p,pen.nodes[0].p)*view.z<9){finishPen(true);return}
    if(pen&&twice&&pen.nodes.length>1){finishPen(false);return}
    if(!pen)pen={nodes:[],closed:false};
    pen.nodes.push({p});drag(e,"pen");handles();$("penbar").hidden=false;return;
  }
  if(tool==="node"&&sel.length&&a.node){
    const [c,i,key]=a.node.split(","),cs=parse(selected()[0].d);
    focusNode={c:+c,i:+i};
    if(twice&&key==="p"){
      change(()=>{toggleSmooth(cs[c].nodes,+i,cs[c].closed);selected()[0].d=encode(cs)});return;
    }
    drag(e,"node",{cs,c,i,key,initial:structuredClone(cs[c].nodes[i])});handles();return;
  }
  if(tool==="node"&&sel[0]===id&&twice){
    const cs=parse(selected()[0].d);
    if(splitAt(cs,p))change(()=>{selected()[0].d=encode(cs);focusNode=null});
    else note("双击轮廓边缘插入节点");
    return;
  }
  if(tool==="select"&&a.handle!=null){
    drag(e,"transform",{handle:a.handle,box:bbox(),paths:selected().map(l=>l.d)});return;
  }
  if(tool==="select"||tool==="node"){
    if(id==null){select(null);return}
    if(twice&&sel.includes(id)&&tool==="select"){select(id);setTool("node");return}
    if(e.shiftKey||e.ctrlKey){select(id,true);return}
    if(!sel.includes(id))select(id);
    drag(e,"move",{paths:selected().map(l=>l.d)});return;
  }
  drag(e,"sketch",{points:[p],type:tool});
};
function preview(g,p,lock){
  if(g.type==="pencil"){
    const pts=g.points;
    if(dist(p,pts.at(-1))*view.z>=2.4&&pts.length<4000)pts.push(p);
    const closed=pts.length>=5&&dist(p,pts[0])*view.z<9;
    const nodes=(closed?pts.slice(0,-1):pts).map(p=>({p}));
    for(let i=closed?0:1;i<nodes.length-(closed?0:1);i++)toggleSmooth(nodes,i,closed);
    g.closed=closed;g.d=encode([{nodes,closed}]);
  }else{
    g.closed=true;g.d=shape(g.type,g.start,p,lock);
  }
  overlay.replaceChildren();
  svg("path",attrs({d:g.d,...lineInk(g.closed)}),overlay);
}
board.onpointermove=e=>{
  const g=gesture;
  if(!g||e.pointerId!==g.pointer)return;
  const p=position(e),dx=p[0]-g.start[0],dy=p[1]-g.start[1];
  if(g.kind==="pan"){
    view.x=g.x+e.clientX-g.mouse[0];view.y=g.y+e.clientY-g.mouse[1];view.fit=false;frame();return;
  }
  if(!g.moved&&Math.hypot(dx,dy)*view.z<2)return;
  g.moved=true;
  if(g.kind==="sketch"){preview(g,p,e.shiftKey);return}
  if(g.kind==="pen"){
    const n=pen.nodes.at(-1);n.out=p;n.in=[n.p[0]-dx,n.p[1]-dy];handles();return;
  }
  if(g.kind==="node"){
    const n=g.cs[g.c].nodes[g.i];
    if(g.key==="p"){
      for(const k of ["p","in","out"])if(g.initial[k])n[k]=[g.initial[k][0]+dx,g.initial[k][1]+dy];
    }else n[g.key]=p;
    selected()[0].d=encode(g.cs);drawArt();return;
  }
  let f=([x,y])=>[x+dx,y+dy];
  if(g.kind==="transform"){
    const {x,y,w,h,cx,cy}=g.box;
    if(g.handle==="turn"){
      let a=Math.atan2(p[1]-cy,p[0]-cx)-Math.atan2(g.start[1]-cy,g.start[0]-cx);
      if(e.shiftKey)a=Math.round(a*12/Math.PI)*Math.PI/12;
      const c=Math.cos(a),s=Math.sin(a);
      f=([u,v])=>[cx+c*(u-cx)-s*(v-cy),cy+s*(u-cx)+c*(v-cy)];
    }else{
      const [ax,ay]=[[x+w,y+h],[x,y+h],[x,y],[x+w,y]][+g.handle];
      let kx=w>.001?1+dx/(x===ax?w:-w):1,ky=h>.001?1+dy/(y===ay?h:-h):1;
      if(e.shiftKey)kx=ky=Math.max(.01,Math.abs(kx),Math.abs(ky));
      f=([u,v])=>[ax+kx*(u-ax),ay+ky*(v-ay)];
    }
  }
  selected().forEach((l,i)=>l.d=transform(g.paths[i],f));drawArt();
};
board.onpointerup=e=>{
  const g=gesture;
  if(!g||g.pointer!==e.pointerId)return;
  gesture=null;
  if(g.kind==="sketch"){
    if(g.d&&g.moved){
      const box=overlay.firstElementChild.getBBox();
      if(g.type==="pencil"||Math.min(box.width,box.height)>.01){insert(g.d,g.closed,tools[g.type][0]);return}
    }
    handles();return;
  }
  if(g.kind==="pen"||g.kind==="pan")return;
  checkpoint(g.before);draw();
};
board.onpointercancel=cancelGesture;
board.addEventListener("wheel",e=>{
  e.preventDefault();if(gesture)return;
  const r=board.getBoundingClientRect();zoom(e.deltaY>0?.88:1/.88,e.clientX-r.left,e.clientY-r.top);
},{passive:false});
function bind(id,fn){$(id).onclick=fn}
bind("undo",()=>restore(back,forward));bind("redo",()=>restore(forward,back));
bind("up",()=>moveLayer(1));bind("lower",()=>moveLayer(-1));
bind("delete",removeSelection);bind("copy",duplicate);
bind("fit",fit);bind("zoom",fit);bind("plus",()=>zoom(1.2));bind("minus",()=>zoom(1/1.2));
bind("closePath",()=>finishPen(true));bind("endPath",()=>finishPen(false));bind("discard",cancelGesture);
bind("noFill",()=>paint("fill","none"));bind("noStroke",()=>paint("stroke","none"));
for(const key of ["fill","stroke"])$(key).onchange=()=>paint(key,$(key).value);
$("sw").onchange=()=>paint("sw",Math.min(256,Math.max(0,Number($("sw").value))));
$("title").onchange=()=>change(()=>{doc.name=$("title").value.trim()||"未命名"});
$("fibresOn").onchange=()=>change(()=>{doc.paper=$("fibresOn").checked});
const pat=svg("pattern",{id:"checks",width:24,height:24,patternUnits:"userSpaceOnUse"},board.querySelector("defs"));
svg("rect",{width:24,height:24,fill:"white"},pat);
svg("path",{d:"M0 0H12V12H0ZM12 12H24V24H12Z",fill:"#e9ecf1"},pat);
bind("paper",()=>paper.setAttribute("fill",$("paper").classList.toggle("active")?"url(#checks)":"white"));

const dialog=$("modal"),form=$("options");
function modal(title,content,onSubmit){
  if(pen||gesture){note("请先完成当前路径");return false}
  $("heading").textContent=title;form.innerHTML=content;
  form.onsubmit=e=>{e.preventDefault();if(onSubmit)onSubmit(new FormData(form))};
  if(!dialog.open)dialog.showModal();return true;
}
bind("cancel",()=>dialog.close());
function newDocument(data,msg){
  if((dirty()||pen)&&!confirm("当前画稿还未保存，确定放弃改动吗？"))return;
  loadDoc(data,msg);dialog.close();
}
bind("new",()=>{
  modal("新建画稿",'<label>名称<input name="name" required maxlength="60" value="未命名"></label><label>宽度<input name="w" type="number" min="16" max="4096" value="960" required></label><label>高度<input name="h" type="number" min="16" max="4096" value="720" required></label><button class="primary">创建画板</button>',f=>{
    newDocument({version:1,name:f.get("name").trim()||"未命名",width:+f.get("w"),height:+f.get("h"),layers:[]},"新画稿");
    ink={fill:"#4778C7",stroke:"none",sw:4};draw();
  });
});
async function openDrafts(){
  const list=await api("list");
  if(!modal("打开画稿",'<div class="row"><button type="button" id="sample">星星鲸示例</button><button type="button" id="local">导入 JSON</button></div><div class="row"><input id="vectorId" aria-label="矢量素材编号" placeholder="名称、图层名或 @编号"><button type="button" id="fromVault">搜矢量素材</button></div><div class="saved" id="hits"></div><p>本地画稿 · 最近保存的排在前面</p><div class="saved"></div>'))return;
  bind("sample",async()=>newDocument(await api("example"),"示例画稿"));
  bind("local",()=>$("import").click());
  bind("fromVault",async()=>{
    const hits=$("hits"),rows=await api("search",{query:$("vectorId").value.trim()});
    hits.replaceChildren();if(!rows.length)hits.textContent="未找到矢量素材";
    for(const [id,kind,names] of rows){
      const b=document.createElement("button");b.type="button";b.textContent=id+" · "+kind+" · "+names;b.title=b.textContent;
      b.onclick=async()=>{try{newDocument(await api("source",{id}),"矢量素材")}catch(e){alert(e.message)}};
      hits.append(b);
    }
  });
  form.onsubmit=e=>{e.preventDefault();$("fromVault").click()};
  const box=form.querySelector(".saved");
  if(!list.length)box.textContent="还没有保存过画稿";
  for(const name of list){
    const b=document.createElement("button");b.type="button";b.textContent=name;b.title=name;
    b.onclick=async()=>{try{newDocument(await api("read",{name}),"已保存")}catch(e){alert(e.message)}};
    box.append(b);
  }
}
bind("open",openDrafts);
$("import").onchange=async e=>{
  const file=e.target.files[0];if(!file)return;
  try{
    if(file.size>4194304)throw Error("文件超过 4 MB");
    const data=JSON.parse((await file.text()).replace(/^\uFEFF/,""));
    await api("check",{doc:data});newDocument(data,"导入画稿");
  }catch(err){alert(err.message)}
  e.target.value="";
};
async function saveDoc(){
  if(pen||gesture){note("请先完成当前路径");return}
  const copy=doc,raw=JSON.stringify(doc);
  const res=await api("save",{doc});
  if(copy!==doc)return;
  saved=raw;status="已保存";draw();note("已保存 · "+res.name+".json");
}
bind("save",saveDoc);
function download(blob,ext){
  const a=document.createElement("a");a.href=URL.createObjectURL(blob);
  a.download=doc.name+"."+ext;document.body.append(a);a.click();a.remove();
  setTimeout(()=>URL.revokeObjectURL(a.href),30000);
}
function exportSvg(){
  const s=svg("svg",{width:doc.width,height:doc.height,viewBox:"0 0 "+doc.width+" "+doc.height});
  for(const l of doc.layers)if(!l.hidden)svg("path",attrs(l),s);
  download(new Blob([new XMLSerializer().serializeToString(s)],{type:"image/svg+xml"}),"svg");
}
bind("export",()=>{
  if(!modal("导出画稿",'<button id="svg" type="button">SVG · 可缩放矢量图</button><button id="png" type="button">PNG · 透明底整张画板</button><button id="json" type="button">JSON · 含隐藏图层的可编辑原稿</button>'))return;
  bind("svg",()=>{dialog.close();exportSvg()});
  bind("json",()=>{dialog.close();download(new Blob([JSON.stringify(doc,null,2)],{type:"application/json"}),"json")});
  bind("png",async()=>{dialog.close();download(await api("png",{doc}),"png")});
});
bind("register",()=>{
  if(!modal("登记到素材库",'<label>素材名<input name="id" required maxlength="60"></label><label>范围<select name="scope"><option value="all">画板上全部可见图形</option><option value="part">仅选中的图形</option></select></label><label>类别<select name="kind"><option>部件</option><option>道具</option><option>人物</option><option>动物</option><option>背景</option></select></label><p>以矢量原件 .pvec 入库，保留节点和图层。骨骼渲染按可见轮廓计算部件尺寸。</p><button class="primary">登记素材</button>',async f=>{
    const btn=form.querySelector(".primary");btn.disabled=true;
    try{
      const layers=doc.layers.filter((l,i)=>!l.hidden&&(f.get("scope")==="all"||sel.includes(i)));
      const result=await api("register",{id:f.get("id").trim(),kind:f.get("kind"),doc:{...doc,layers}});
      modal("已登记素材",'<p>可在分镜或骨骼部件的 asset 字段引用这个编号。相同内容会复用已有编号。</p><input id="assetId" readonly><button id="done" class="primary" type="button">完成</button>');
      $("assetId").value=result.ids[0];$("assetId").select();bind("done",()=>dialog.close());
    }catch(err){btn.disabled=false;alert(err.message)}
  }))return;
  const controls=form.elements;
  controls.scope.options[1].disabled=!sel.length;controls.scope.value=sel.length?"part":"all";
  controls.kind.value=sel.length?"部件":"道具";
  controls.scope.onchange=()=>{controls.id.value=(controls.scope.value==="part"?doc.name+"-"+(sel.length===1?selected()[0].name:"部件"):doc.name).slice(0,60)};
  controls.scope.onchange();
});
function rename(){
  if(sel.length!==1)return;
  if(modal("重命名图层",'<input name="label" maxlength="80" required><button class="primary">确定</button>',f=>{
    change(()=>{selected()[0].name=f.get("label").trim()||"图形"});dialog.close();
  })){
    form.elements.label.value=selected()[0].name;form.elements.label.select();
  }
}
bind("rename",rename);
bind("help",()=>modal("操作指南",'<p>选择 V　按 Shift 多选。拖角缩放，拖顶部圆点旋转，按 Shift 保持比例或按 15° 旋转。</p><p>节点 A　双击图形进入节点编辑。拖动圆点或手柄，双击轮廓插点，双击锚点切换曲直，Delete 删选中节点。</p><p>钢笔 P　单击折线，按住拖出曲线。点起点闭合，Enter 完成开放路径。手绘 B　拖动绘制。</p><p>布尔运算　选择多个闭合图形，从最底层减去上层，或合并、相交、排除。结果沿用底层颜色。Ctrl+Z 可撤销。</p><p>按住空格平移，滚轮缩放，0 复位。Ctrl+D 复制，Ctrl+S 另存新版本。画稿保存在素材目录的矢量画稿文件夹中。</p>'));
window.addEventListener("keydown",e=>{
  if(dialog.open||e.isComposing||e.target instanceof HTMLInputElement)return;
  const k=e.key.toLowerCase(),ctrl=e.ctrlKey||e.metaKey;
  if(k==="escape"){cancelGesture();focusNode=null;handles();return}
  if(gesture)return;
  if(ctrl){
    if(!["s","z","y","d","a"].includes(k))return;
    e.preventDefault();
    if(k==="s")saveDoc();
    if(k==="z"&&!e.shiftKey)restore(back,forward);
    if(k==="y"||k==="z"&&e.shiftKey)restore(forward,back);
    if(k==="d")duplicate();
    if(k==="a"&&!pen){sel=doc.layers.map((l,i)=>l.hidden?-1:i).filter(i=>i!==-1);setTool("select")}
    return;
  }
  if(k===" "){space=true;board.style.cursor="grab";e.preventDefault();return}
  if(pen){
    if(k==="enter"){e.preventDefault();finishPen(false)}
    if(k==="backspace"){pen.nodes.pop();if(!pen.nodes.length)pen=null;draw()}
    return;
  }
  if(k==="delete"||k==="backspace"){e.preventDefault();removeSelection()}
  if(k==="0")fit();
  if(k==="["||k==="]")moveLayer(k==="]"?1:-1);
  const t=Object.keys(tools).find(id=>tools[id][1].toLowerCase()===k);
  if(t)setTool(t);
  const v={arrowleft:[-1,0],arrowright:[1,0],arrowup:[0,-1],arrowdown:[0,1]}[k];
  if(v&&sel.length){
    e.preventDefault();const d=e.shiftKey?10:1;
    change(()=>selected().forEach(l=>l.d=transform(l.d,([x,y])=>[x+v[0]*d,y+v[1]*d])));
  }
});
function releaseSpace(){if(space){space=false;draw()}}
window.addEventListener("keyup",e=>{if(e.key===" ")releaseSpace()});
window.addEventListener("blur",releaseSpace);
window.addEventListener("beforeunload",e=>{if(dirty()||pen){e.preventDefault();e.returnValue=""}});
new ResizeObserver(()=>{if(view.fit)fit()}).observe(board);
fit();draw();
api("example").then(example=>loadDoc(example,"示例画稿"));
