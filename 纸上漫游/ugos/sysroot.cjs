const fs=require('fs'),path=require('path'),{execFileSync}=require('child_process');
function tar(args,input){return execFileSync('tar.exe',args,{input,maxBuffer:240*1024*1024,windowsHide:true})}
for(let p of ['sys','lib','boot','notices'])fs.mkdirSync(p,{recursive:true})
for (let pkg of Object.keys(require("./debian.lock.json"))){let d=pkg+".deb";
 let bytes=tar(['-xOf','deb/'+d,'data.tar.xz']);
 let list=tar(['-tf','-'],bytes).toString().trim().split(/\r?\n/);
 let match=list.filter(f=>!f.startsWith('./lib64/')).filter(f=>/\/(libc\.so\.6|ld-linux-x86-64\.so\.2|libm\.so\.6|libgcc_s\.so\.1|libstdc\+\+\.so\.6\.[0-9.]+|libfontconfig\.so\.1\..+|libfreetype\.so\.6\..+|libbrotli(dec|common)\.so\.1\..+|libpng16\.so\.16\..+|libexpat\.so\.1\..+|libbz2\.so\.1\.0\..*|libz\.so\.1\..*)$/.test(f));
 let misc=list.filter(f=>/\/(Scrt1\.o|crtbeginS\.o|crtendS\.o|crti\.o|crtn\.o|lib(pthread|dl|rt|util|gcc|c_nonshared)\.a|wqy-microhei\.ttc)$/.test(f));
 const names=[...match,...misc];
 names.push(...list.filter(f=>f.endsWith('/copyright')).slice(0,1));
 if(names.length){
   let temp=names.some(n=>n.endsWith('/copyright'))?tar(['-xOf','-',...names.filter(n=>n.endsWith('/copyright'))],bytes):null;
   if(names.some(n=>n.endsWith('/copyright')))fs.writeFileSync('notices/'+d+'.txt',temp);
   let files=names.filter(n=>!n.endsWith('/copyright'));
   if(files.length)tar(['-xf','-','-C','sys','--strip-components','0',...files],bytes);
 }
 for(let n of match){
  let filename=path.basename(n),short=filename.replace(/(\.so\.\d+)\..*/,'$1');
  if(!fs.existsSync('sys/'+n))continue;
  fs.copyFileSync('sys/'+n,'lib/'+short);
  fs.copyFileSync('sys/'+n,'sys/'+short.replace(/\.so\..*/,'.so'));
 }
 for(let n of misc){
  fs.copyFileSync('sys/'+n,(/\.(a|o)$/.test(n)?'sys/':'boot/')+path.basename(n));
 }
}
fs.copyFileSync('lib/ld-linux-x86-64.so.2','sys/ld-linux-x86-64.so.2')
