"""Small batch API with independent, verified caches for compilation and each camera."""
import time, secrets, threading, copy, os
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from compose import c, compile_book, recorded, catalog, scene_check
import playback

root=c.PROJECTS/'.索引'
pool=ThreadPoolExecutor(1,thread_name_prefix='PBookBatch')
tasks={}
engine=c.digest(b''.join(p.read_bytes() for p in sorted((c.ROOT/'引擎').glob('*.py'))))
def filehash(p):
    with p.open('rb') as f:
        h=c.hashlib.sha256()
        while b:=f.read(1024*1024):h.update(b)
        return h.hexdigest()

def lookup(tag,base):
    path=root/(tag+'.json')
    if not path.exists():return
    record=c.load(path)
    file=c.inside(base,record['path'])
    if file.is_file() and filehash(file)==record['checksum']:return file

def remember(tag,base,p):
    c.write(root/(tag+'.json'),c.dump(dict(path=p.relative_to(base).as_posix(),checksum=filehash(p))))

def create(item,m,status):
    item=copy.deepcopy(item)
    key=item.get('project') or c.safe_label(item['title'])
    path=m.project_dir(key)
    if 'scenes' in item:
        proposal=dict(id=key,assets=catalog(),sky='山谷/valley.png',scenes=item['scenes'])
        if 'voice' not in item and (path/'draft.json').is_file():
            old=c.load(path/'draft.json')
            for field in ('voice','voiceProfile'):
                if field in old:proposal[field]=old[field]
        m.settings(proposal,item)
        if 'voice' not in item and (path/'draft.json').is_file() and 'voiceProfile' not in old:
            proposal.pop('voiceProfile',None)
            if 'voice' not in old:proposal.pop('voice',None)
        for n,s in enumerate(proposal['scenes']):
            s.setdefault('id',f's{n+1}')
            scene_check(s,proposal)
        c.need(len(set(s['id'] for s in proposal['scenes']))==len(proposal['scenes']),'分镜编号重复')
        if path.exists():
            c.need(proposal==c.load(path/'draft.json'),'同名草稿内容不同，请改 project，或用 scene 编辑后只传 project')
        else:m.commit(path,proposal)
    story=c.load(path/'draft.json')
    if not story.get('narration'):
        status['stage']='配音'
        task=m.narrate(path,story,{})
        if 'job' in task:
            t0=time.monotonic()
            result=path/'jobs'/(task['job']+'.result')
            while not result.exists():
                time.sleep(.45)
                c.need(time.monotonic()-t0<7300,'讲述任务超时')
            r=c.load(result)
            c.need(r['state']=='done',r.get('reason','配音失败'))
    status['stage']='编排'
    spec=compile_book(story)
    sources={f:filehash(c.inside(c.MEDIA,f)) for f in c.refs(spec)}
    tag=c.digest(c.dump([engine,spec,story,sources]))
    p=lookup(tag,c.LIB)
    if not p:
        for existing in c.LIB.glob(c.safe_label(story['title'])+'*.pbook'):
            try:
                with zipfile.ZipFile(existing) as z:
                    if z.read('timeline.json')!=c.dump(spec) or z.read('story.json')!=c.dump(story):continue
                manifest=c.inspect(existing)
                if all(manifest['files'].get(f)==value for f,value in sources.items()):
                    p=existing
                    remember(tag,c.LIB,p)
                    break
            except (OSError,ValueError,zipfile.BadZipFile,KeyError):continue
    if not p:
        status['stage']='打包'
        p=c.free(c.LIB,story['title'],'.pbook')
        has_external=story.get('narration') or any(s.get('audio') for s in story['scenes'])
        voice=story.get('voice') if has_external else (m.voices.display(story) if spec.get('narration') else '')
        c.pack(spec,c.MEDIA,p,story=story,voice=voice or '')
        m.vault.harvest(spec,c.MEDIA,story.get('style',m.vault.DEFAULT))
        c.write(path/'timeline.json',c.dump(spec))
        remember(tag,c.LIB,p)
    else:status['bookCached']=True
    return p

def run(task,items,params,m):
    before=time.perf_counter()
    for item in items:
        step={'stage':'读取','files':{},'reused':[]}
        task['rows'].append(step)
        try:
            if isinstance(item,str):
                p=playback.shelf[playback.find(item)][0]
            else:
                p=create(item,m,step)
            step['book']=p.name
            bookhash=filehash(p)
            mode=params['mode']
            target_folder=None
            for part in (['wide','tall'] if mode=='both' else [] if mode=='book' else [mode]):
                opts=dict(params,mode=part)
                tag=c.digest(c.dump([engine,bookhash,opts]))
                target=lookup(tag,c.EXPORTS)
                if target:step['reused'].append(part)
                else:
                    step['stage']='横屏' if part=='wide' else '竖屏'
                    job=playback.export(dict(opts,book=p.name),target_folder)
                    while job['state'] in ('queued','rendering'):
                        step['percent']=job['percent']
                        time.sleep(.16)
                        job=playback.job_status(job['job'])
                    c.need(job['state']=='done',job.get('error','任务取消'))
                    target=Path(job['files'][part])
                    target_folder=target.parent
                    remember(tag,c.EXPORTS,target)
                step['files'][part]=target.relative_to(c.EXPORTS).as_posix()
            step.pop('percent',None)
            step['stage']='完成'
        except Exception as exc:
            step.update(stage='失败',error=str(exc)[:400])
    task.update(seconds=round(time.perf_counter()-before,3),state='partial' if any(s['stage']=='失败' for s in task['rows']) else 'done')

def submit(a,m):
    if a.get('job'):
        c.need(a['job'] in tasks,'任务不在本会话中')
        return copy.deepcopy(tasks[a['job']])
    items=a.get('items')
    c.need(isinstance(items,list) and 0<len(items)<=50,'每批 1 至 50 本')
    params=dict(mode=a.get('mode','both'),short=a.get('short',1080),captions=a.get('captions',True),fps=a.get('fps',0))
    c.need(params['mode'] in ('wide','tall','both','book') and params['short'] in (540,720,1080) and params['fps'] in (0,24,30),'导出设置无效')
    key=secrets.token_hex(6)
    t=tasks[key]=dict(job=key,state='running',total=len(items),rows=[],library=str(c.LIB),output=str(c.EXPORTS))
    pool.submit(run,t,items,params,m)
    return dict(job=key,total=len(items),state='running')
