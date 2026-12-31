// Create a Docker save archive without requiring a daemon on the build host.
// Run with a Debian 12 amd64 sysroot directory prepared by build.ps1.
const fs=require('fs'),path=require('path'),crypto=require('crypto');
const cache=path.resolve(__dirname,'../rust/target/ugos');
const tar=require(path.join(cache,'node_modules/tar-stream'));
const tag='paperwalk/reader:2.1.4',stamp='2026-01-01T00:00:00Z';
const hash=b=>crypto.createHash('sha256').update(b).digest('hex');
const json=b=>Buffer.from(JSON.stringify(b));
const input=x=>fs.readFileSync(path.join(cache,x));
function files(){
 const out=[];
 function dir(name,mode=0o755){out.push({name,type:'directory',mode,data:Buffer.alloc(0)})}
 function file(name,data,mode=0o644){out.push({name,mode,data})}
 for(const d of ['app','app/fonts','app/licenses','books','lib','lib64','etc'])dir(d);
 dir('tmp',0o1777);
 file('app/reader',input('cargo/x86_64-unknown-linux-gnu/release/paperwalk-nas'),0o755);
 file('app/fonts/wqy-microhei.ttc',input('boot/wqy-microhei.ttc'));
 file('etc/fonts.conf',fs.readFileSync(path.join(__dirname,'fonts.conf')));
 for(const f of fs.readdirSync(path.join(cache,'lib')).sort()){
   const dst=f.startsWith('ld-linux')?'lib64/':'lib/';
   file(dst+(f==='libbz2.so.1'?'libbz2.so.1.0':f),input('lib/'+f),0o755)
 }
 for(const f of fs.readdirSync(path.join(cache,'notices')).sort()){
   if(f==='skia.txt'||Object.hasOwn(require('./debian.lock.json'),f.replace(/\.deb\.txt$/,''))&&!f.includes('-dev'))
      file('app/licenses/'+f,input('notices/'+f));
 }
 return out;
}
function pack(entries){
 const archive=tar.pack(),chunks=[];
 return new Promise((resolve,reject)=>{
  archive.on('data',b=>chunks.push(b)).on('end',()=>resolve(Buffer.concat(chunks))).on('error',reject);
  for(const {name,type='file',mode=0o644,data} of entries)archive.entry({name,type,mode,mtime:new Date(stamp),uid:0,gid:0},data);
  archive.finalize()
 })
}
async function build(){
 const layer=await pack(files()), id=hash(layer);
 const config=json({created:stamp,architecture:'amd64',os:'linux',
   config:{User:'1000:1000',WorkingDir:'/app',Env:['FONTCONFIG_FILE=/etc/fonts.conf','PBOOK_LIBRARY=/books','HOME=/tmp','TMPDIR=/tmp','LANG=C.UTF-8'],Entrypoint:['/app/reader'],ExposedPorts:{'19871/tcp':{}},Labels:{'org.opencontainers.image.title':'Paperwalk','org.opencontainers.image.version':'2.1.4'}},
   rootfs:{type:'layers',diff_ids:['sha256:'+id]},history:[{created:stamp,created_by:'paperwalk NAS build'}]});
 const cfg=hash(config)+'.json';
 const file=await pack([{name:cfg,data:config},{name:id+'/VERSION',data:Buffer.from('1.0')},{name:id+'/json',data:json({id,created:stamp,os:'linux',architecture:'amd64'})},
  {name:id+'/layer.tar',data:layer},{name:'repositories',data:json({'paperwalk/reader':{'2.1.4':id}})},
  {name:'manifest.json',data:json([{Config:cfg,RepoTags:[tag],Layers:[id+'/layer.tar']}])}]);
 const project=path.join(cache,'cn.paperwalk.docker.reader');
 fs.mkdirSync(path.join(project,'rootfs_amd64/images'),{recursive:true});
 fs.cpSync(path.join(__dirname,'package'),project,{recursive:true});
 fs.writeFileSync(path.join(project,'rootfs_amd64/images/paperwalk.tar'),file);
 console.log(tag,hash(file),file.length);
}
module.exports={files,build};
if(require.main===module)build().catch(e=>{console.error(e);process.exitCode=1});
