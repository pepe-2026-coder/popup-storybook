"""Command line bridge into the same PBook tools used by the MCP host."""
from pathlib import Path
import sys,json,os,time,subprocess,webbrowser,contextlib
sys.path.insert(0,str(Path(__file__).resolve().parent))
HELP={
'':'pbook cut | voices | find 关键词 | build 分镜.json | play 书名 | export 书名... | help 命令',
'cut':'cut 剪辑.json [--preview]。导入实拍、录屏或静帧，按分镜剪裁后打包。用 export 输出视频。',
'voices':'voices [list|default ID|rename ID 名称|add ID 名称 风格|remove ID]。build 的 voice 填音色 ID。新书使用当前默认，旧书保持录制时的音色。',
'find':'find [关键词] [--style 山谷纸雕] [--kind 动物] [--limit 12] → ID、名、类、风格、用过的书数。用 @ID 引用。',
'build':'build 分镜.json [--mode book|wide|tall|both] [--short 540|720|1080]。默认只打包。示例 {"title":"微风","scenes":[{"text":"风停了。","actors":["@idle","@sheep"]}]}。也可传数组、{"project":"已有草稿"} 或 - 从 stdin 读取。',
'play':'play [书名或 .pbook 路径] [--tall] [--no-open]。打开本机播放器，退出终端结束本次播放服务。',
'export':'export 书名... [--mode both|tall|wide] [--short 1080] [--fps 24|30] [--no-cc]。相同输入会复用输出。',
'list':'list 显示书架目录。',
'preview':'preview 工程 幕ID [--tall] [--at 0.62] [--out 文件.jpg] 输出单镜。',
'asset':'asset register|tag|harvest|preview 参数.json [--out 图.png]。文件路径相对素材目录。可传 -。示例 {"id":"door","file":"门.png","kind":"道具","style":"山谷纸雕","tags":"木门 入口"}。',
'check':'check 文件.pbook 验证完整性、时序和资源。pack 时间轴.json [--title 书名] [--voice Vivian]。unpack 文件.pbook --out 新目录。',
'call':'call create|read|scene|settings|narrate|publish|catalog 参数.json。参数文件可传 - 读取标准输入。只返回紧凑结果。'}
def run(argv):
    args=list(argv)
    command=args.pop(0) if args else 'help'
    if command in ('-h','--help','help') or '--help' in args:
        topic=command if '--help' in args else (args[0] if args else '')
        print(HELP.get(topic,HELP['']));return
    import mcp
    from compose import c
    if command=='home':
        print(c.ROOT)
        return
    if command=='mcp-config':
        print(json.dumps({'mcpServers':{'pbook':{'command':'powershell.exe','args':[
            '-NoProfile','-ExecutionPolicy','RemoteSigned','-File',str(Path(__file__).with_name('maker.ps1')),'-Compact']}}},
            indent=2,ensure_ascii=False))
        return
    def flag(key):
        if key in args:args.remove(key);return True
        return False
    def opt(key,default=None):
        if key not in args:return default
        i=args.index(key)
        args.pop(i)
        return args.pop(i)
    def read(file):return json.load(sys.stdin) if file=='-' else c.load(Path(file))
    def call(name,**kw):return mcp.operate('pbook_'+name,kw)
    def select(file):
        path=Path(file)
        if path.suffix.lower()=='.pbook' and path.is_file():
            return mcp.playback.import_book(path)
        return file
    def out(data):
        print(c.dump(data).decode(),file=sys.__stdout__,flush=True)
    if command in ('check','pack','unpack'):
        sys.argv=[sys.argv[0],command,*args]
        c.main();return
    if command=='list':
        out([[b['book'],b['seconds']] for b in mcp.playback.library()]);return
    if command=='cut':
        import video_edit
        preview=flag('--preview')
        out(video_edit.build(Path(args[0]).resolve(),preview))
        return
    if command=='voices':
        action=args.pop(0) if args else 'list'
        r=call('voices',action=action,**dict(zip(('id','name','style'),args)))
        out(dict(default=r['default'],items=[[v['id'],v['name'],v['gender'],v['tag']] for v in r['items']]))
        return
    if command=='find':
        style,kind,n=opt('--style',''),opt('--kind',''),int(opt('--limit','12'))
        out(call('assets',query=' '.join(args),style=style,kind=kind,limit=n)['items']);return
    if command=='call':
        out(call(args[0],**read(args[1])));return
    if command in ('asset','preview'):
        to=opt('--out')
        if command=='asset':
            data=call('assets',**dict(read(args[1]),action=args[0]))
        else:
            pos=float(opt('--at',.62))
            data=call('preview',mode='tall' if flag('--tall') else 'wide',progress=pos,project=args[0],scene=args[1])
        if isinstance(data,bytes):
            target=Path(to) if to else c.free(c.EXPORTS,'预览','.png' if command=='asset' else '.jpg')
            with target.open('xb') as f:f.write(data)
            out(str(target))
        else:out(data)
        return
    if command in ('build','export'):
        quiet=open(os.devnull,'w')
        sys.stdout=quiet
        mode=opt('--mode','book' if command=='build' else 'both')
        short=int(opt('--short',1080))
        fps=int(opt('--fps',0))
        captions=not flag('--no-cc')
        if command=='build':
            inp=read(args[0])
            items=inp if isinstance(inp,list) else [inp]
        else:items=[select(x) for x in args]
        result=call('batch',items=items,mode=mode,short=short,fps=fps,captions=captions)
        while result['state']=='running':
            time.sleep(.16)
            result=call('batch',job=result['job'])
        for row in result['rows']:
            if mode=='book' and 'book' in row:out('书架/'+row['book'])
            else:out(row)
        if result['state']!='done':raise SystemExit(1)
        return
    if command=='play':
        auto=not flag('--no-open')
        mode='tall' if flag('--tall') else 'wide'
        book=select(args[0]) if args and args[0] else ('认识绘本小导演' if (c.LIB/'认识绘本小导演.pbook').exists() else '')
        data=call('play',book=book,mode=mode)
        url=data['url']
        print(url,flush=True)
        if auto:
            edge=Path(os.environ.get('ProgramFiles(x86)',''))/'Microsoft/Edge/Application/msedge.exe'
            if edge.is_file():subprocess.Popen([str(edge),'--app='+url,'--window-size=1380,900'])
            else:webbrowser.open(url)
        server=mcp.playback.server
        try:
            while True:
                time.sleep(2)
                active=any(j['state'] in ('rendering','queued') for j in mcp.playback.jobs.values())
                if auto and not active and time.monotonic()-server.last>240:break
        except KeyboardInterrupt:pass
        server.shutdown()
        return
    raise ValueError(HELP[''])
if __name__=='__main__':
    try:run(sys.argv[1:])
    except Exception as exc:
        print(str(exc),file=sys.stderr)
        raise SystemExit(1)
