"""Shared, data-only PBook 1.0 archive, player and maker primitives."""
import copy, hashlib, json, math, os, re, sys, tempfile, zipfile
from pathlib import Path, PurePosixPath
from contextlib import contextmanager
ROOT = Path(__file__).resolve().parents[1]
LIB = ROOT/'书架'
PROJECTS = ROOT/'工程'
MEDIA = ROOT/'素材'
EXPORTS = ROOT/'导出'
for folder in (LIB,PROJECTS,MEDIA,EXPORTS):
    folder.mkdir(exist_ok=True)
sys.path.insert(0, str(ROOT/'.runtime'))
import skia as sk
import render
from timeline import plan, mix

def dump(data):
    return json.dumps(data,ensure_ascii=False,allow_nan=False,separators=(',',':')).encode()

def load(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))

def digest(data):
    return hashlib.sha256(data).hexdigest()

def need(test,msg):
    if not test:
        raise ValueError(msg)

def name(text):
    need(isinstance(text,str) and re.fullmatch(r'[\w \-·（）()，！《》]{1,80}',text) and text==text.strip(), '请使用简短的中英文文件名')
    need(not re.fullmatch(r'(?i:con|prn|aux|nul|com\d|lpt\d)',text),'文件名不可用')
    return text

def safe_label(text):
    return name(re.sub(r'[^\w \-·（）()，！《》]','',text)[:64].strip() or '绘本')

def inside(root,rel):
    need(isinstance(rel,str) and 0<len(rel)<=220 and not re.search(r'[\\:\x00-\x1f<>|?*"]',rel),'路径包含不支持的字符')
    for part in rel.split('/'):
        need(part not in ('','.','..') and part==part.rstrip('. ') and not re.match(r'(?i:^(con|prn|aux|nul|com\d|lpt\d)(\.|$))',part),'无效的相对路径')
    p=(root/rel).resolve()
    need(p.is_relative_to(root.resolve()),'路径越界')
    return p

def free(root,title,ext=''):
    s=safe_label(title)
    for n in range(1,10000):
        path=root/(s+('' if n==1 else f' ({n})')+ext)
        if not path.exists(): return path
    raise FileExistsError(s)

def write(path,data):
    path.parent.mkdir(parents=True,exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent,delete=False) as f:
        tmp=Path(f.name)
        f.write(data)
    try:
        tmp.replace(path)
    finally:
        tmp.unlink(missing_ok=True)

def refs(b):
    need(type(b.get('fps',24)) is int and 1<=b.get('fps',24)<=60,'帧率范围为 1 到 60')
    need(isinstance(b.get('title'),str) and 0<len(b['title'])<=120,'需要书名')
    need(0<len(b['shots'])<=180 and len(b['assets'])<=300,'请将长篇分卷')
    for k in ['font','titleFont']:
        if k in b: need(re.fullmatch(r'[\w \-]{1,64}',b[k]),'只支持系统字体名称')
    pictures=set()
    sounds=set()
    for group in ('assets','skies'):
        for a in b[group].values():
            pictures.add(a if isinstance(a,str) else a['file'])
    for k in ('music','narration'):
        items=b.get(k,[])
        for a in items if isinstance(items,list) else [items]:
            sounds.add(a['file'])
    for shot in b['shots']:
        for fx in shot.get('fx',[]): sounds.add(fx['file'])
        for line in shot.get('lines',[]):
            name(line['id'])
            if 'file' in line: sounds.add(line['file'])
            elif not (line.get('captionOnly') or 'end' in line and b.get('narration')):
                sounds.add('sound/'+line['id']+'.wav')
    need(all(PurePosixPath(p).suffix.lower() in ('.jpg','.jpeg','.png','.webp') for p in pictures),'图片需为 PNG、JPEG 或 WebP')
    need(all(PurePosixPath(p).suffix.lower()=='.wav' for p in sounds),'请先将配音和音乐转为 PCM WAV')
    reels=b.get('movies',{})
    need(isinstance(reels,dict) and len(reels)<=180 and all(isinstance(p,str) and p.endswith('.pframes') for p in reels.values()),'请用 cut 导入视频')
    for shot in b['shots']:
        if 'screen' not in shot:continue
        for s in [shot['screen'],{**shot['screen'],**shot['screen'].get('portrait',{})}]:
            need(s.get('source') in reels,'视频轨道缺少素材')
            if s.get('layout')=='pair':need(s['second']['source'] in reels,'缺少第二轨素材')
    return sorted(pictures|sounds|set(reels.values()))

def media_check(p):
    if p.suffix=='.pframes':
        from clips import unpack
        unpack(p)
        return
    if p.suffix.lower()=='.wav':
        import wave
        with wave.open(str(p),'rb') as f:
            need(f.getnchannels() in (1,2) and 0 < f.getnframes() <= f.getframerate()*900,'音频必须是 15 分钟内的单声道或双声道 PCM WAV')
    else:
        codec=sk.Codec.MakeFromData(sk.Data.MakeWithCopy(p.read_bytes()))
        need(codec and codec.getInfo().width()*codec.getInfo().height()<=32000000,'图片无效或过大')

def validate(b,root):
    files=refs(b)
    need(len(files)<=400,'素材过多，请分卷')
    size=0
    for rel in files:
        p=inside(root,rel)
        need(p.is_file(),f'缺少素材 {rel}')
        size+=p.stat().st_size
        need(size<=515*1024**2 and p.stat().st_size<=160*1024**2,'绘本体积过大')
        media_check(p)
    track=plan(b,root)
    need(track[1]/track[0]<=900,'单卷最长 15 分钟')
    return track

def snapshot(stage,frame,quality=87):
    stage.paint(frame)
    img=stage.surface.makeImageSnapshot()
    return bytes(img.encodeToData(sk.kJPEG,quality))

def stage_for(b,root,track,mode,short=540,subs=True,ctx=None):
    size=(short*16//9,short)
    need(mode in ('wide','tall'),'未知画幅')
    return render.Theatre(b,root,track,size if mode=='wide' else size[::-1],subs,ctx)

def mix_all(b,root,track,out):
    out.mkdir(parents=True,exist_ok=True)
    mix(b,root,out,*track)
    if b.get('trail',{}).get('skipFx'): mix(b,root,out,*track,trail=True)

def pack(spec,root,target,story=None,voice='',cover_at=None):
    raw=dump(spec)
    b=copy.deepcopy(spec)
    track=validate(b,root)
    fps,count,dialogue=track
    chapters=[]
    for i,s in enumerate(b['shots']):
        chapters.append(dict(start=s['_first']/fps,duration=s['_seconds'],label=s.get('label',f'第 {i+1} 幕'),
                              note=s.get('note',''),text=''.join(l['text'] for l in s.get('lines',[]))))
    meta=dict(format='pbook',version='1.0',title=b['title'],fps=fps,frames=count,seconds=count/fps,
              voice=voice,trail=bool(b.get('trail') or b.get('movies')),chapters=chapters,files={})
    need(not target.exists(),'文件已存在，请另取书名')
    target.parent.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target.parent) as folder:
        temp=Path(folder)
        mix_all(b,root,track,temp)
        tmp=temp/'book.zip'
        with zipfile.ZipFile(tmp,'w',zipfile.ZIP_DEFLATED,compresslevel=4) as z:
            def add(rel,data):
                need(rel not in meta['files'],'重名文件 '+rel)
                meta['files'][rel]=digest(data)
                z.writestr(rel,data)
            add('timeline.json',raw)
            add('story.json',dump(story or dict(title=b['title'],scenes=chapters)))
            for f in refs(b):add(f,inside(root,f).read_bytes())
            for mode in ('wide','tall'):
                stage=stage_for(b,root,track,mode,270,False)
                for i,s in enumerate(b['shots']):
                    offset=min(s['_frames']-1,int(s['_frames']*.62))
                    if i==0 and stage.scenes[0].get('title'):offset=0
                    add(f'thumbs/{mode}-{i}.jpg',snapshot(stage,s['_first']+offset))
            stage=stage_for(b,root,track,'wide',540,False)
            default_frame=0 if stage.scenes[0].get('title') else int(b['shots'][0]['_frames']*.36)
            frame=min(count-1,round(fps*cover_at)) if cover_at is not None else default_frame
            add('cover.jpg',snapshot(stage,max(0,frame),92))
            z.writestr('manifest.json',dump(meta))
        inspect(tmp)
        tmp.rename(target)
    return meta

def inspect(path,dest=None):
    need(path.stat().st_size<=550*1024**2,'文件过大')
    with zipfile.ZipFile(path) as z:
        info=z.infolist()
        need(0<len(info)<1024 and len({i.filename.casefold() for i in info})==len(info),'重复条目或条目过多')
        need(sum(i.file_size for i in info)<570*1024**2,'解压体积过大')
        for i in info:
            inside(dest or path.parent,i.filename)
            need(not i.is_dir() and not (i.flag_bits & 1) and i.file_size<=(8 if i.filename.endswith('.json') else 160)*1024**2,'无效条目')
        m=json.loads(z.read('manifest.json'))
        need(m['format']=='pbook' and m['version']=='1.0','请使用 PBook 1.0')
        b=json.loads(z.read('timeline.json'))
        names={'cover.jpg','timeline.json','story.json',*refs(b)}
        names.update(f'thumbs/{mode}-{i}.jpg' for mode in ('wide','tall') for i in range(len(b['shots'])))
        need(set(m['files'])==names and set(z.namelist())==names|{'manifest.json'},'清单与文件不一致')
        need(m['title']==b['title'] and len(m['chapters'])==len(b['shots']),'分镜与清单不一致')
        for f in names:
            data=z.read(f)
            need(digest(data)==m['files'][f],'文件校验失败 '+f)
            if dest:
                p=inside(dest,f)
                p.parent.mkdir(parents=True,exist_ok=True)
                with p.open('xb') as stream: stream.write(data)
        if dest:
            track=validate(b,dest)
            need(m['fps']==track[0] and m['frames']==track[1] and abs(m['seconds']-track[1]/track[0])<.0001,'时长不一致')
            write(dest/'manifest.json',dump(m))
        return m

def main():
    import argparse
    ap=argparse.ArgumentParser(description='PBook 1.0')
    ap.add_argument('action',choices=['pack','check','unpack'])
    ap.add_argument('file',type=Path)
    ap.add_argument('--out',type=Path)
    ap.add_argument('--title')
    ap.add_argument('--voice',default='')
    args=ap.parse_args()
    if args.action=='pack':
        b=load(args.file)
        if args.title:b['title']=args.title
        out=args.out or free(LIB,b['title'],'.pbook')
        m=pack(b,args.file.resolve().parent,out,voice=args.voice)
        print(out)
    elif args.action=='unpack':
        need(args.out and not args.out.exists(),'请选择不存在的输出目录')
        m=inspect(args.file,args.out)
    else:
        with tempfile.TemporaryDirectory() as d: m=inspect(args.file,Path(d))
    print(m['title'],m['seconds'],'s',len(m['chapters']),'scenes')

if __name__=='__main__':main()
