"""PBook maker. Local MCP stdio, JSON-RPC 2.0, protocol messages only on stdout."""
import sys, os, json, base64, copy, subprocess, tempfile, traceback, contextlib, uuid
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parent))
from compose import c, PRESETS, LIGHTS, catalog, scene_check, words, recorded, source, compile_book
import playback, batch, vault
import voice_profiles as voices

S={'type':'string'}
N={'type':'number'}
B={'type':'boolean'}
def obj(props,req=(),**options):
    return dict(type='object',properties=props,required=list(req),additionalProperties=False,**options)
def arr(x):return dict(type='array',items=x)
def enum(*v):return dict(type='string',enum=list(v))
def desc(x,text):return dict(x,description=text)
ID=desc(S,'工程短名，中文、英文、数字或短横线')
ACTOR=obj(dict(asset=S,action=enum('呼吸','跳跃','跑入','出现','静止'),x=N,side=N,height=N,depth=N,z=N,flip=B,
               at=desc(N,'在本幕 0 至 0.97 之间入场'),until=N),['asset'])
SCENE=obj(dict(id=ID,label=S,text={'oneOf':[S,arr(S)]},actors=arr(dict(oneOf=[S,ACTOR])),
        place=enum('山坡','树林','村口','自设'),move=enum(*PRESETS),light=enum(*LIGHTS),
        seconds=N,turn=B,sky=S,fx=S,acting=desc(S,'对当前音色的表演指导'),note=S,
        timing=desc(arr(arr(N)),'各句相对本幕开始的 [起秒,止秒]，留空则按字数预排'),
        silent=desc(B,'显式设为 true 才允许纯字幕'),audio=desc(S,'素材内单幕 PCM WAV 路径')),['id','text'])
ASSET=obj(dict(id=S,file=S,rect=desc(arr({'type':'integer'}),'可选图集裁剪 [左,上,右,下]')),['id','file'])
OPTIONS=dict(title=S,sky=S,narration=desc(S,'可选整轨 PCM WAV 路径，对应每幕必须给 seconds'),music=S,voice=S,decor=B,style=S)
tools=[]
def tool(name,text,fields={},required=(),readonly=False):
    tools.append(dict(name='pbook_'+name,description=text,inputSchema=obj(fields,required),
                      annotations=dict(readOnlyHint=readonly,destructiveHint=False,openWorldHint=False)))
tool('catalog','列出工程、内置纸件名、可用音画文件和收件目录。所有媒体引用相对素材目录，不能读取外部路径。',readonly=True)
tool('create','批量建书，默认山谷素材和所选音色。scenes 每项同 pbook_scene.scene，例 {"id":"s1","text":"天亮了。","actors":["idle","sheep"]}。',dict(project=ID,**OPTIONS,assets=arr(ASSET),scenes=arr({'type':'object'})),['project','title'])
tool('settings','修改当前工程的书名、远景、配乐或登记纸件。空字符串可撤下整轨或配乐。使用新的纸件 id 可保留旧件。',dict(project=ID,**OPTIONS,assets=arr(ASSET)),['project'])
tool('scene','按 id 新增或替换一幕，自动保留上一版。before 指定插入位置。数字键 at 为幕内进度，x 与 side 分别控制横屏和竖屏横移。',dict(project=ID,scene=SCENE,before=S),['project','scene'])
tool('read','只读取目录和录音状态，给 scene 可读指定一幕。job 可查配音任务。',dict(project=ID,scene=S,job=S),['project'],True)
tool('narrate','异步录制尚未完成的旁白段落，返回 job。用 read 查询。修改 text 或 acting 后会自动失效并生成新录音。',dict(project=ID,scene=S),['project'])
tool('preview','实时渲染指定一幕为图片。缺音时允许静音预演。progress 是幕内 0 至 1 的进度。',dict(project=ID,scene=S,mode=enum('wide','tall'),progress=N),['project','scene'],True)
tool('publish','验证所有分镜、音频、纸件和两套镜头，生成独立 .pbook 并放入播放器书架。保留已有版本。',dict(project=ID),['project'])

tool('library','列出本机书架里的 PBook、时长和镜头数。',readonly=True)
tool('play','直接打开本 MCP 的内嵌播放器。book 填书架文件名，返回当前会话本机链接。',dict(book=S,mode=enum('wide','tall')),readonly=True)
tools[-1]['_meta']={'ui':{'resourceUri':playback.URI}}
tool('export','将书架绘本渲染为 MP4。指定横竖版、短边像素、帧率和字幕。用 pbook_export_status 看进度。',dict(book=S,mode=enum('wide','tall','both'),short={'type':'integer','enum':[540,720,1080]},fps={'type':'integer','enum':[24,30]},captions=B),['book'])
tool('export_status','查看视频导出进度和文件位置。显式 cancel=true 时取消。',dict(job=S,cancel=B),['job'])
tool('batch','批量制书、本地配音和导出。items 可放书架文件名、{"project":"工程名"} 或 {"title":"书名","scenes":[{"text":"天亮了。","actors":["idle","sheep"]}]}。mode=book 仅打包。之后只传 job 查询。',dict(items=arr(dict(oneOf=[S,{'type':'object'}])),mode=enum('book','wide','tall','both'),short={'type':'integer','enum':[540,720,1080]},fps={'type':'integer','enum':[24,30]},captions=B,job=S))
tool('edit','精简模式的工程操作。args 含 project 和对应参数。scene 传完整单幕，read 可传 scene 编号。',dict(action=enum('read','create','scene','settings','narrate','publish','export','export_status','library','voices'),args={'type':'object'}),['action','args'])
tool('assets','复用馆藏。search 查 ID、名、类、风格、用过的书数。register 登记素材内文件，tag 标注，preview 看图，harvest 提取书中非人声素材。用 @ID 编排。',dict(action=enum('search','register','tag','preview','harvest'),query=S,style=S,kind=S,id=S,file=S,rect=arr(N),title=S,tags=S,book=S,limit={'type':'integer'}))
tool('voices','本地音色管理。list 列表，default 设新书默认，rename 改名，add 从 id 派生讲述风格，remove 移除自定义预设。settings 的 voice 可为单本指定 ID。',dict(action=enum('list','default','rename','add','remove'),id=S,name=S,style=S))
def available():
    if '--compact' in sys.argv:
        return [t for t in tools if t['name'] in ('pbook_assets','pbook_play','pbook_batch','pbook_edit','pbook_preview')]
    return [t for t in tools if t['name']!='pbook_edit']

def project_dir(key):
    return c.inside(c.PROJECTS,c.name(key))

def commit(root,book):
    file=root/'draft.json'
    if file.exists():
        data=file.read_bytes()
        c.write(root/'history'/(c.digest(data)[:16]+'.json'),data)
    c.write(file,c.dump(book))

def settings(b,args):
    for key in OPTIONS:
        if key in args:b[key]=args[key]
    c.need(0<len(b['title'])<=90,'书名长度不合适')
    external=b.get('narration') or (b.get('scenes') and all(s.get('audio') or s.get('silent') for s in b['scenes']))
    if not external and ('voice' in args or 'voiceProfile' not in b):
        voices.assign(b,b.get('voice') if 'voice' in args else (b.get('voice') or ('vivian' if (project_dir(b['id'])/'draft.json').exists() else '')))
    elif external and 'voice' in args:
        b.pop('voiceProfile',None)
    vault.bind(b)
    source(b['sky'],'picture')
    for role in ('music','narration'):
        if b.get(role):source(b[role],'sound')
    for item in args.get('assets',[]):
        asset=dict(file=source(item['file'],'picture'))
        if 'rect' in item:
            c.need(len(item['rect'])==4,'无效图集范围')
            asset['rect']=item['rect']
        key=c.name(item['id'])
        ref=vault.manage(dict(item,action='register',style=b.get('style',vault.DEFAULT)))
        b['assets'][key]=vault.spec(vault.get(ref['id']))

def read_status(b,args,root):
    rows=[]
    for s in b['scenes']:
        status='整轨' if b.get('narration') else ('字幕' if s.get('silent') else ('已录' if s.get('audio') or (c.MEDIA/recorded(b,s)).exists() else '待录'))
        rows.append(dict(id=s['id'],label=s.get('label',''),audio=status))
    out=dict(project=b['id'],title=b['title'],voice=b.get('voice','vivian'),scenes=rows)
    if 'scene' in args:
        out['scene']=next((s for s in b['scenes'] if s['id']==args['scene']),None)
        c.need(out['scene'],'找不到该幕')
    if 'job' in args:
        job=c.name(args['job'])
        path=root/'jobs'/(job+'.result')
        c.need(path.exists() or path.with_suffix('.json').exists(),'未知配音任务')
        out['job']=c.load(path) if path.exists() else {'state':'running'}
    return out

def narrate(root,b,args):
    c.need(not b.get('narration'),'当前使用整轨，若要重录请先清空 narration')
    folder=c.MEDIA/'讲述'/b['id']
    folder.mkdir(exist_ok=True,parents=True)
    takes=[]
    for s in b['scenes']:
        if args.get('scene') and s['id']!=args['scene']:continue
        if s.get('audio') or s.get('silent'):continue
        path=c.MEDIA/recorded(b,s)
        if not path.exists():
            takes.append(voices.make_take(voices.profile(b),path.stem,words(s),s.get('acting','')))
    if not takes:return read_status(b,args,root)
    job=uuid.uuid4().hex[:12]
    spec=root/'jobs'/(job+'.json')
    c.write(spec,c.dump(dict(takes=takes,project=b['id'])))
    c.write(folder/spec.name,c.dump(dict(takes=takes)))
    subprocess.Popen([sys.executable,'-I','-B',str(Path(__file__).resolve()),'worker',b['id'],job],
          stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,
          creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0))
    return dict(job=job,state='running',count=len(takes))

def worker(key,job):
    root=project_dir(key)
    result=root/'jobs'/(c.name(job)+'.result')
    try:
        jobfile=c.MEDIA/'讲述'/key/(job+'.json')
        proc=subprocess.run([sys.executable,'-I','-B',str(c.ROOT/'引擎'/'narrate.py'),str(jobfile)],
                            capture_output=True,encoding='utf-8',errors='replace',timeout=7200)
        response={'state':'done'} if proc.returncode==0 else {'state':'failed','reason':proc.stderr[-900:]}
    except Exception as exc:
        response={'state':'failed','reason':str(exc)}
    c.write(result,c.dump(response))

def operate(name,a):
    schema=next((t['inputSchema'] for t in tools if t['name']==name),None)
    c.need(schema,'未知工具')
    c.need(set(schema['required'])<=set(a)<=set(schema['properties']),'请检查参数名和必填字段')
    op=name[6:]
    if op=='voices':return voices.manage(a)
    if op=='assets':return vault.manage(a)
    if op=='edit':
        c.need(a['action'] in schema['properties']['action']['enum'],'无效的操作')
        return operate('pbook_'+a['action'],a['args'])
    if op=='batch':return batch.submit(a,sys.modules[__name__])
    if op=='library':return {'books':playback.library()}
    if op=='play':return playback.play(a)
    if op=='export':return playback.export(a)
    if op=='export_status':return playback.job_status(a['job'],a.get('cancel',False))
    if op=='catalog':
        return dict(projects=sorted(p.parent.name for p in c.PROJECTS.glob('*/draft.json')),media=str(c.MEDIA),
            assets=list(catalog()),files=sorted(p.relative_to(c.MEDIA).as_posix() for p in c.MEDIA.rglob('*') if p.suffix.lower() in ('.wav','.png','.jpg','.jpeg','.webp') and '讲述' not in p.parts)[:200],
            camera=list(PRESETS),lighting=list(LIGHTS))
    key=a['project']
    root=project_dir(key)
    if op=='create':
        c.need(not root.exists(),'工程名已占用，使用 pbook_read 或新名字')
        b=dict(id=key,assets=catalog(),sky='山谷/valley.png',scenes=a.get('scenes',[]))
        settings(b,a)
        c.need(len({s['id'] for s in b['scenes']})==len(b['scenes']),'分镜编号重复')
        for s in b['scenes']:scene_check(s,b)
        root.mkdir()
        commit(root,b)
        return read_status(b,{},root)
    b=c.load(root/'draft.json')
    if op=='read':return read_status(b,a,root)
    if op=='narrate':return narrate(root,b,a)
    if op=='settings':
        settings(b,a)
        commit(root,b)
        return read_status(b,{},root)
    if op=='scene':
        row=a['scene']
        vault.bind(dict(b,scenes=[row]))
        scene_check(row,b)
        rows=b['scenes']
        old=next((i for i,s in enumerate(rows) if s['id']==row['id']),len(rows))
        rows[:]=[s for s in rows if s['id']!=row['id']]
        if a.get('before'):
            old=next((i for i,s in enumerate(rows) if s['id']==a['before']),None)
            c.need(old is not None,'找不到目标幕')
        rows.insert(old,row)
        commit(root,b)
        return dict(scene=row['id'],index=old+1,count=len(rows))
    spec=compile_book(b,op=='preview')
    if op=='preview':
        pos=next((i for i,s in enumerate(b['scenes']) if s['id']==a['scene']),None)
        c.need(pos is not None,'分镜不存在')
        track=c.validate(spec,c.MEDIA)
        s=spec['shots'][pos]
        stage=c.stage_for(spec,c.MEDIA,track,a.get('mode','wide'),360)
        img=c.snapshot(stage,s['_first']+round((s['_frames']-1)*max(0,min(1,a.get('progress',.62)))))
        return img
    out=c.free(c.LIB,b['title'],'.pbook')
    external=b.get('narration') or any(s.get('audio') for s in b['scenes'])
    voice=b.get('voice') if external else (voices.display(b) if spec.get('narration') else '')
    m=c.pack(spec,c.MEDIA,out,story=b,voice=voice or '')
    vault.harvest(spec,c.MEDIA,b.get('style',vault.DEFAULT))
    c.write(root/'timeline.json',c.dump(spec))
    return dict(file=str(out),seconds=m['seconds'],scenes=len(m['chapters']),bytes=out.stat().st_size,format='PBook 1.0')

def handle(r):
    method=r.get('method')
    if 'id' not in r:return
    response={'jsonrpc':'2.0','id':r['id']}
    p=r.get('params',{})
    if method=='initialize':
        v=p.get('protocolVersion')
        versions=['2025-11-25','2025-06-18','2025-03-26','2024-11-05']
        result=dict(protocolVersion=v if v in versions else versions[0],capabilities={'tools':{'listChanged':False},'resources':{}},
                    serverInfo={'name':'pbook-maker','version':'1.0.0'},instructions='先查 pbook_assets，批量生成用 pbook_batch，观看用 pbook_play。')
    elif method=='ping':result={}
    elif method=='tools/list':result={'tools':available()}
    elif method=='resources/list':
        result={'resources':[dict(uri=playback.URI,name='绘本小导演 · 播放器',mimeType=playback.MIME)]}
    elif method=='resources/templates/list':result={'resourceTemplates':[]}
    elif method=='resources/read' and p.get('uri')==playback.URI:
        result={'contents':[playback.resource()]}
    elif method=='tools/call':
        try:
            with contextlib.redirect_stdout(sys.stderr):data=operate(p['name'],p.get('arguments',{}))
            if isinstance(data,bytes):
                result={'content':[{'type':'image','mimeType':'image/png' if data.startswith(b'\x89PNG') else 'image/jpeg','data':base64.b64encode(data).decode()}]}
            else:result={'content':[{'type':'text','text':c.dump(data).decode()}],'structuredContent':data}
        except Exception as e:
            result={'isError':True,'content':[{'type':'text','text':f'{type(e).__name__}: {e}'}]}
    else:
        response['error']={'code':-32601,'message':'Method not found'}
        return response
    response['result']=result
    return response

def serve():
    channel=sys.stdout.buffer
    sys.stdout=sys.stderr
    for raw in sys.stdin.buffer:
        try:
            request=json.loads(raw)
            c.need(isinstance(request,dict) and request.get('jsonrpc')=='2.0','Invalid request')
            response=handle(request)
        except Exception as e:
            response=dict(jsonrpc='2.0',id=None,error=dict(code=-32700 if isinstance(e,json.JSONDecodeError) else -32600,message=str(e)))
        if response is not None:
            channel.write(c.dump(response)+b'\n')
            channel.flush()

if __name__=='__main__':
    if len(sys.argv)>1 and sys.argv[1]=='worker':worker(*sys.argv[2:])
    else:serve()
