"""Playback and export are services of the MCP process. No global web service."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from http.server import ThreadingHTTPServer,BaseHTTPRequestHandler
from urllib.parse import urlsplit,parse_qs,quote
from functools import lru_cache
import json,math,secrets,shutil,subprocess,tempfile,threading,zipfile,io,re,sys,os,time
from compose import c
import vault
import voice_profiles as voices
samples=ThreadPoolExecutor(1,thread_name_prefix="Samples")
sample_jobs={}

UI=Path(__file__).resolve().parent/'界面'
URI='ui://pbook/player.html'
MIME='text/html;profile=mcp-app'
temp=tempfile.TemporaryDirectory(prefix='pbook-')
WORK=Path(temp.name)
frames=ThreadPoolExecutor(1,thread_name_prefix='PBookPlayback')
exports=ThreadPoolExecutor(1,thread_name_prefix='PBookExport')
process_lock=threading.RLock()
jobs={}
server=None
view={}
shelf={}
prepared={}

def library():
    with process_lock:
        rows=[]
        for p in sorted(c.LIB.glob('*.pbook'),key=lambda p:p.stat().st_mtime,reverse=True):
            stat=p.stat()
            k=c.digest(c.dump([p.name,stat.st_mtime_ns,stat.st_size]))[:20]
            if k not in shelf:
                try:
                    with zipfile.ZipFile(p) as z:
                        c.need(z.getinfo('manifest.json').file_size<=8000000,'清单过大')
                        meta=json.loads(z.read('manifest.json'))
                        c.need(meta['format']=='pbook' and meta['version']=='1.0' and isinstance(meta['chapters'],list),'不支持该版本')
                        shelf[k]=(p,dict(key=k,book=p.name,title=meta['title'],voice=meta.get('voice',''),seconds=meta['seconds'],
                                         count=len(meta['chapters']),trail=meta['trail'],size=stat.st_size,vault=True))
                except Exception as exc:
                    print('Skipped',p.name,exc,file=sys.stderr)
                    continue
            rows.append(shelf[k][1])
        return rows

def find(book):
    for row in library():
        if book in (row['key'],row['book'],row['book'][:-6],str(c.LIB/row['book'])):return row['key']
    raise ValueError('书架中找不到这本书')

def import_book(p):
    with tempfile.TemporaryDirectory(dir=WORK) as folder:
        m=c.inspect(p,Path(folder))
        b=c.load(Path(folder)/'timeline.json')
        track=c.validate(b,Path(folder))
        for mode in ('wide','tall'): c.snapshot(c.stage_for(b,Path(folder),track,mode,144),0)
        for item in library():
            existing=shelf[item['key']][0]
            if existing.stat().st_size==p.stat().st_size and c.digest(existing.read_bytes())==c.digest(p.read_bytes()):
                return item['key']
        out=c.free(c.LIB,m['title'],'.pbook')
        c.write(out,p.read_bytes())
        return find(out.name)

def prepare(k):
    with process_lock:
        if k not in prepared:
            p=shelf[k][0]
            folder=Path(tempfile.mkdtemp(dir=WORK))
            m=c.inspect(p,folder)
            b=c.load(folder/'timeline.json')
            track=c.validate(b,folder)
            c.mix_all(b,folder,track,folder)
            prepared[k]=(folder,m)
        return prepared[k]

def stage(k,mode):
    if view.get('key')!=k:
        root,meta=prepare(k)
        b=c.load(root/'timeline.json')
        track=c.plan(b,root)
        if 'ctx' not in view:
            gl,context=c.render.gpu_context()
            view.update(gl=gl,ctx=context)
        view.update(key=k,book=b,track=track,root=root,stages={})
    if mode not in view['stages']:
        st=c.stage_for(view['book'],view['root'],view['track'],mode,540,True,view['ctx'])
        view['stages'][mode]=(st,st.cues,st.starts)
    return view['stages'][mode]

def picture(k,mode,frame,cc):
    st,cues,starts=stage(k,mode)
    st.cues,st.starts=(cues,starts) if cc else ([],[])
    return c.snapshot(st,max(0,min(frame,st.total-1)),87)

def details(k,mode):
    root,m=prepare(k)
    stage(k,mode)
    return {a:m[a] for a in ('title','trail','chapters','seconds','fps','voice','frames')}

def export_worker(k,job,modes,res,rate,cc,paired):
    def progress(f,n):
        if job.get('stop'):raise InterruptedError()
        job['percent']=round(97*(index+f/n)/len(modes),1)
    folder=None
    try:
        job.update(state='rendering',percent=0)
        root,m=prepare(k)
        b=c.load(root/'timeline.json')
        track=c.plan(b,root)
        folder=paired or c.free(c.EXPORTS,b['title'])
        folder.mkdir(exist_ok=bool(paired))
        gl,ctx=c.render.gpu_context()
        for index,mode in enumerate(modes):
            job['mode']=mode
            audio='mix-tall.wav' if mode=='tall' and (root/'mix-tall.wav').exists() else 'mix.wav'
            shutil.copyfile(root/audio,folder/audio)
            st=c.stage_for(b,root,track,mode,res,cc,ctx)
            st.movie(folder,mode,progress,rate)
            del st
            target=folder/(mode+'.mp4')
            subprocess.run([c.render.ffmpeg(),'-v','error','-xerror','-i',str(target),'-map','0:v','-map','0:a','-f','null','-'],check=True)
            job['files'][mode]=str(target)
        if ctx:ctx.releaseResourcesAndAbandonContext()
        for file in ('captions.srt','storyboard.md'):shutil.copyfile(root/file,folder/file)
        job.update(percent=100,state='done',directory=str(folder))
    except InterruptedError:
        job['state']='cancelled'
    except Exception as exc:
        job.update(state='failed',error=str(exc)[:500])
    finally:
        if folder:
            for file in ('mix.wav','mix-tall.wav','wide.partial.mp4','tall.partial.mp4'):
                (folder/file).unlink(missing_ok=True)

def export(args,paired=None):
    k=find(args['book'])
    mode=args.get('mode','both')
    res=args.get('short',1080)
    rate=args.get('fps',0)
    c.need(mode in ('wide','tall','both') and res in (540,720,1080) and rate in (0,24,30),'无效的导出设置')
    with process_lock:
        c.need(sum(1 for j in jobs.values() if j['state'] in ('queued','rendering'))<4,'导出任务过多，请稍后再试')
        key=secrets.token_hex(6)
        j=jobs[key]=dict(job=key,state='queued',percent=0,files={})
        exports.submit(export_worker,k,j,['wide','tall'] if mode=='both' else [mode],res,rate,args.get('captions',True),paired)
        return dict(j)

def job_status(job,cancel=False):
    c.need(job in jobs,'当前 MCP 会话中没有该导出任务')
    if cancel:jobs[job]['stop']=True
    return dict(jobs[job])

def voice_drafts():
    rows=[]
    for f in c.PROJECTS.glob('*/draft.json'):
        try:
            b=c.load(f)
            if b.get('narration') or not any(not s.get('silent') and not s.get('audio') for s in b['scenes']):continue
            rows.append(dict(id=f.parent.name,title=b['title'],voice=voices.profile(b)['name']))
        except (ValueError,KeyError,OSError):continue
    return rows

def audition(key):
    p=voices.resolve(key)
    f=voices.sample_file(p)
    def record():
        spec=f.with_suffix('.json')
        c.write(spec,c.dump(dict(takes=[voices.make_take(p,f.stem,voices.SAMPLE)])))
        subprocess.run([sys.executable,'-I','-B',str(c.ROOT/'引擎'/'narrate.py'),str(spec)],
            capture_output=True,timeout=360,check=True,creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0))
    with process_lock:
        if f.exists() and f.with_suffix('.voice.json').exists():return dict(ready=True)
        c.need(voices.state()['installed'],'本机尚未安装本地配音模型')
        if f not in sample_jobs:sample_jobs[f]=samples.submit(record)
        job=sample_jobs[f]
        if job.done():
            del sample_jobs[f]
            c.need(not job.exception(),'生成失败，请检查本地模型和可用空间')
        return dict(ready=False)

class Server(ThreadingHTTPServer):
    daemon_threads=True
    def handle_error(self,*args):
        if not isinstance(sys.exc_info()[1],(ConnectionResetError,ConnectionAbortedError,BrokenPipeError)):super().handle_error(*args)

class Handler(BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def log_message(self,*args):pass
    def answer(self,data,mime='application/json',code=200,cache=False):
        if not isinstance(data,bytes):data=c.dump(data)
        self.send_response(code)
        self.send_header('Content-Type',mime)
        self.send_header('Content-Length',str(len(data)))
        self.send_header('Cache-Control','private, max-age=3600' if cache else 'no-store')
        self.send_header('X-Content-Type-Options','nosniff')
        self.send_header('Referrer-Policy','no-referrer')
        self.send_header('Content-Security-Policy',"default-src 'self'; img-src 'self' blob: data:; style-src 'self' 'unsafe-inline'; object-src 'none'; base-uri 'none'; form-action 'none'")
        self.end_headers()
        self.wfile.write(data)

    def stream(self,file,mime,download=False):
        size=file.stat().st_size
        a,b=0,size-1
        part=self.headers.get('Range')
        if part:
            match=re.fullmatch(r'bytes=(\d+)-(\d*)',part)
            if not match:return self.answer({},code=416)
            a=int(match[1])
            if match[2]:b=min(b,int(match[2]))
            if not 0<=a<=b:return self.answer({},code=416)
        self.send_response(206 if part else 200)
        self.send_header('Content-Type',mime)
        self.send_header('Content-Length',str(b-a+1))
        self.send_header('Accept-Ranges','bytes')
        if part:self.send_header('Content-Range',f'bytes {a}-{b}/{size}')
        if download:self.send_header('Content-Disposition',"attachment; filename*=UTF-8''"+quote(file.name))
        self.end_headers()
        with file.open('rb') as f:
            f.seek(a)
            n=b-a+1
            while n:
                buf=f.read(min(n,65536))
                if not buf:break
                self.wfile.write(buf)
                n-=len(buf)

    def route(self,post=False):
        url=urlsplit(self.path)
        c.need(self.headers.get('Host')==server.host and url.path.startswith(server.base),'无效访问地址')
        endpoint=url.path[len(server.base):]
        server.last=time.monotonic()
        if endpoint=='ping':return self.answer({})
        q={k:v[0] for k,v in parse_qs(url.query).items()}
        k=q.get('k')
        mode=q.get('mode','wide')
        if post:
            c.need(self.headers.get('Origin','')=='http://'+server.host and self.headers.get('X-PBook')=='1','请从播放页操作')
            length=int(self.headers.get('Content-Length',0))
            c.need(0<length<=(550*1024**2 if endpoint=='import' else 32768),'文件大小不正确')
            if endpoint=='import':
                with tempfile.TemporaryDirectory(dir=WORK) as d:
                    file=Path(d)/'in.pbook'
                    with file.open('wb') as f:
                        while length:
                            buf=self.rfile.read(min(length,1024**2))
                            if not buf:raise ValueError('文件传输中断')
                            f.write(buf)
                            length-=len(buf)
                    return self.answer(dict(key=import_book(file)))
            a=json.loads(self.rfile.read(length))
            if endpoint=='cast':
                c.need(a['project'] in [i['id'] for i in voice_drafts()],'请选择可以配音的草稿')
                import mcp
                with process_lock:
                    mcp.operate('pbook_settings',dict(project=a['project'],voice=voices.resolve(a['id'])['id']))
                    return self.answer(voice_drafts())
            if endpoint=='voices':return self.answer(voices.manage(a))
            if endpoint=='audition':return self.answer(audition(a['id']))
            if endpoint=='export':return self.answer(export(a))
            if endpoint=='cancel':return self.answer(job_status(a['job'],True))
            if endpoint=='show':
                folder=job_status(a['job'])['directory']
                if os.name=='nt':os.startfile(folder)
                return self.answer(dict(folder=folder))
        if endpoint in ('','index.html','style.css','app.js','mark.svg'):
            path=UI/(endpoint or 'index.html')
            return self.answer(path.read_bytes(),{'.html':'text/html; charset=utf-8','.js':'text/javascript; charset=utf-8','.css':'text/css; charset=utf-8','.svg':'image/svg+xml'}[path.suffix])
        if endpoint=='drafts':return self.answer(voice_drafts())
        if endpoint=='voices':return self.answer(voices.state())
        if endpoint=='audition':
            p=voices.resolve(q['id'])
            return self.stream(voices.sample_file(p),'audio/wav')
        if endpoint=='books':return self.answer(library())
        if endpoint=='pieces':return self.answer(vault.search(limit=1000,verbose=True))
        if endpoint=='piece':
            row=vault.get(q['id'])
            if row['kind'] in ('音乐','音效'):
                return self.stream(c.inside(c.MEDIA,row['file']),'audio/wav')
            return self.answer(vault.thumb(row),'image/png',cache=True)
        if endpoint=='job':return self.answer(job_status(q['job']))
        if endpoint=='video':return self.stream(Path(job_status(q['job'])['files'][mode]),'video/mp4',True)
        c.need(k in shelf,'找不到书，请刷新书架')
        c.need(mode in ('wide','tall'),'画幅错误')
        if endpoint=='cover':
            with zipfile.ZipFile(shelf[k][0]) as z:
                c.need(z.getinfo('cover.jpg').file_size<=8*1024**2,'封面过大')
                return self.answer(z.read('cover.jpg'),'image/jpeg',cache=True)
        if endpoint=='detail':return self.answer(frames.submit(details,k,mode).result())
        if endpoint=='frame':
            data=frames.submit(picture,k,mode,int(q['f']),q.get('cc')!='0').result()
            return self.answer(data,'image/jpeg')
        if endpoint=='thumb':
            root,_=prepare(k)
            return self.answer((root/f'thumbs/{mode}-{int(q["n"])}.jpg').read_bytes(),'image/jpeg',cache=True)
        if endpoint=='audio':
            root,_=prepare(k)
            p=root/'mix-tall.wav'
            return self.stream(p if mode=='tall' and p.exists() else root/'mix.wav','audio/wav')
        if endpoint=='book':return self.stream(shelf[k][0],'application/octet-stream',True)
        self.answer({'error':'Not found'},code=404)

    def do_GET(self):
        try:self.route(self.command=='POST')
        except (BrokenPipeError,ConnectionResetError,ConnectionAbortedError):pass
        except Exception as exc:
            self.close_connection=True
            self.answer({'error':str(exc)[:400]},code=400)
    do_POST=do_GET

def start():
    global server
    if server is None:
        server=Server(('127.0.0.1',0),Handler)
        server.host='127.0.0.1:'+str(server.server_address[1])
        server.last=time.monotonic()
        server.base='/'+secrets.token_hex(20)+'/'
        threading.Thread(target=server.serve_forever,daemon=True).start()
    return 'http://'+server.host+server.base

def play(args):
    mode=args.get('mode','wide')
    c.need(mode in ('wide','tall'),'未知播放方式')
    book=args.get('book')
    rows=library()
    k=find(book) if book else (rows[0]['key'] if rows else '')
    url=start()+'?k='+k+'&mode='+mode
    return dict(url=url,book=shelf[k][1]['book'] if k else '',mode=mode,books=[i['book'] for i in rows],lifetime='当前本机 MCP 会话')

def resource():
    url=start()
    markup=(UI/'embed.html').read_text(encoding='utf-8').replace('__URL__',url)
    return dict(uri=URI,mimeType=MIME,text=markup,_meta={'ui':{'prefersBorder':False,'csp':{'frameDomains':['http://'+server.host]}}})
