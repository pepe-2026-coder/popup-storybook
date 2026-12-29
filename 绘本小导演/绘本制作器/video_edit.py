"""Local-only CLI video importer. Inputs never become playback commands."""
from pathlib import Path
import math, json, subprocess, struct, tempfile, bisect, shutil, os, copy
from compose import c
import clips
from timeline import ffmpeg
from contextlib import redirect_stdout
import sys
def encoded(path,recipe,rate,count):
    if path.is_dir():
        log=c.load(path/'recording.json')
        times=[e['t'] for e in log]
        c.need(times==sorted(times) and times,'录屏时标无效')
        for i in range(count):
            j=max(0,bisect.bisect_right(times,recipe.get('start',0)+i/rate)-1)
            img=c.inside(path,log[j]['name'])
            c.need(img.suffix.lower() in ('.jpg','.jpeg'),'录屏使用 JPEG')
            yield img.read_bytes()
    elif path.suffix.lower() in ('.jpg','.jpeg','.webp','.png'):
        im=c.sk.Image.MakeFromEncoded(c.sk.Data.MakeWithCopy(path.read_bytes()))
        c.need(im is not None,'静帧无法解码')
        yield bytes(im.encodeToData(c.sk.kJPEG,96))
    else:
        c.need(path.suffix.lower() in ('.mp4','.mov','.webm','.mkv','.avi'),'不支持该视频格式')
        width=recipe.get('maxSide',1440)
        c.need(type(width)==int and 360<=width<=2160,'视频长边 360 到 2160')
        vf=f'fps={rate},scale={width}:{width}:force_original_aspect_ratio=decrease:force_divisible_by=2:flags=lanczos'
        with tempfile.TemporaryDirectory() as temp:
            cmd=[ffmpeg(),'-nostdin','-v','error','-xerror','-protocol_whitelist','file','-ss',str(recipe.get('start',0)),'-i',str(path),
                '-map','0:v:0','-an','-vf',vf,'-frames:v',str(count),'-threads','4','-q:v','3',str(Path(temp)/'%06d.jpg')]
            subprocess.run(cmd,check=True)
            results=sorted(Path(temp).glob('*.jpg'))
            c.need(len(results)>=count-1,'原片时长不足，请检查入点和截取长度')
            for frame in results:yield frame.read_bytes()

def import_clip(root,recipe):
    path=(root/recipe['file']).resolve()
    c.need(path.exists(),'找不到视频 '+path.name)
    rate=recipe.get('fps',24)
    c.need(type(rate)==int and 1<=rate<=60 and recipe.get('start',0)>=0,'入点或帧率无效')
    n=math.ceil(recipe.get('length',1)*rate-1e-7)
    c.need(1<=n<=18000,'片段长度越界')
    ids=[recipe]
    paths=sorted(path.glob('*')) if path.is_dir() else [path]
    for f in paths:
        st=f.stat();ids.append([f.name,st.st_size,st.st_mtime_ns])
    dest=root/'reels'/(c.digest(c.dump(ids))[:18]+'.pframes')
    if not dest.exists():
        frames=[];size=0
        for raw in encoded(path,recipe,rate,n):
            size+=len(raw);c.need(size<159*1024**2,'单条视频超过容量，请分段或降低采样帧率')
            frames.append(raw)
        c.need(frames,'截取的视频为空')
        head=clips.MAGIC+struct.pack('<%dI'%(len(frames)+2),len(frames),rate,*map(len,frames))
        c.write(dest,head+b''.join(frames))
    clips.unpack(dest)
    return dest.relative_to(root).as_posix()

def build(file,preview=False):
    root=file.parent
    source=c.load(file)
    b=copy.deepcopy(source)
    b.update(assets=b.get('assets',{}),skies=b.get('skies',{}))
    b['movies']={k:import_clip(root,v) for k,v in b.pop('inputs').items()}
    for shot in b['shots']:
        shot.setdefault('tail',0)
    voice=b.pop('voice','')
    cover=b.pop('coverAt',1.5)
    # Bake only user-selected audio edits. Narration remains a movable audio track.
    tracks=b.get('narration',[])
    for track in tracks if isinstance(tracks,list) else [tracks]:
        if 'tempo' not in track and not track.pop('extract',False):continue
        tempo=track.pop('tempo',1)
        c.need(.5<=tempo<=2,'语速范围 0.5 到 2')
        src=(root/track['file']).resolve()
        c.need(src.suffix.lower() in ('.wav','.mp4','.mov','.mkv','.mp3','.m4a','.webm'),'音轨格式无效')
        begin=track.pop('start',0);end=track.pop('stop',None)
        c.need(begin>=0 and (end is None or end>begin),'无效音频入点')
        dest=root/'reels'/(c.digest(c.dump([src.name,src.stat().st_mtime_ns,begin,end,tempo]))[:18]+'.wav')
        dest.parent.mkdir(exist_ok=True)
        if not dest.exists():
            with tempfile.TemporaryDirectory(dir=dest.parent) as td:
                tmp=Path(td)/'voice.wav'
                subprocess.run([ffmpeg(),'-nostdin','-v','error','-protocol_whitelist','file','-ss',str(begin)]+
                    (['-t',str(end-begin)] if end else [])+['-i',str(src),'-vn','-map','0:a:0','-af',f'atempo={tempo},apad=pad_dur=0.12','-ar','48000','-ac','1',str(tmp)],check=True)
                tmp.replace(dest)
        track.update(file=dest.relative_to(root).as_posix())
    c.write(root/'timeline.json',c.dump(b))
    with redirect_stdout(sys.stderr):
        if preview:
            track=c.validate(b,root)
            out=root/'checks'
            c.mix_all(b,root,track,out)
            for mode in ('wide','tall'):
                stage=c.stage_for(b,root,track,mode,144)
                stage.preview(out,mode)
            return dict(seconds=track[1]/track[0],folder=str(out),clips=len(b['movies']))
        p=c.free(c.LIB,b['title'],'.pbook')
        m=c.pack(b,root,p,voice=voice,cover_at=cover)
    return dict(book=p.name,seconds=m['seconds'],shots=len(m['chapters']),clips=len(b['movies']))
