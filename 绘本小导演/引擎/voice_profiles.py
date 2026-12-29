"""Local preset voices. Profile snapshots freeze an existing project's sound."""
from pathlib import Path
import os, json, tempfile, threading, hashlib, uuid
ENGINE=Path(__file__).resolve().parent
HOME=Path(os.environ.get('STORYBOOK_VOICE_HOME',Path.home()/'.cache/popup-storybook/vivian-v1')).expanduser()
STORE=ENGINE.parent/'素材'/'音色'
CONF=STORE/'profiles.json'
LOCK=threading.RLock()
STYLE='用标准普通话，像妈妈在床边轻声给孩子讲故事，语气温柔亲切，语速稍慢，自然连贯。'
BASE={
    'vivian':('Vivian','温柔妈妈','女声','睡前故事',STYLE),
    'uncle_fu':('Uncle_Fu','傅叔叔','男声','沉稳讲解','用自然流畅的标准普通话，像一位温厚有亲和力的男主持人在向朋友介绍自己的作品，音色温暖沉稳，语速适中，吐字清楚。'),
    'serena':('Serena','小晴','女声','明快叙述','用标准普通话自然地讲述，清晰明快，语气亲切，有微笑感。')}
SAMPLE='你好，欢迎来到绘本小导演。让我们一起，翻开今天的故事。'
def require(ok,msg):
    if not ok:raise ValueError(msg)
def init():
    return {'default':'vivian','items':{k:dict(id=k,voice=k,name=v[1],style=v[4]) for k,v in BASE.items()}}
def load():
    with LOCK:
        return json.loads(CONF.read_text(encoding='utf-8')) if CONF.is_file() else init()
def save(cfg):
    STORE.mkdir(exist_ok=True,parents=True)
    with tempfile.NamedTemporaryFile('w',encoding='utf-8',dir=STORE,delete=False) as f:
        json.dump(cfg,f,ensure_ascii=False,indent=2)
    Path(f.name).replace(CONF)
def resolve(key='',cfg=None):
    cfg=cfg or load()
    key=(key or cfg['default']).casefold()
    if key not in cfg['items']:
        key=next((v['id'] for v in cfg['items'].values() if v['name'].casefold()==key),None)
    require(key in cfg['items'],'找不到该音色，请在音色管理中选择')
    return dict(cfg['items'][key])
def signature(p):
    return [p['voice'],p['style']]
def profile(b):
    return b.get('voiceProfile') or resolve(b.get('voice') or 'vivian')
def display(b):
    p=profile(b)
    return BASE[p['voice']][0] if p['id'] in BASE else p['name']
def assign(b,key):
    p=resolve(key)
    b.update(voice=p['id'],voiceProfile=p)
def sample_id(p):
    return 'sample-'+hashlib.sha256(json.dumps(signature(p)+[SAMPLE]).encode()).hexdigest()[:16]
def sample_file(p):return STORE/(sample_id(p)+'.wav')
def make_take(p,key,text,acting=''):
    return dict(id=key,voice=p['voice'],text=text,style=p['style'],direction=acting)
def state():
    cfg=load()
    rows=[]
    for p in cfg['items'].values():
        _,_,gender,tag,_=BASE[p['voice']]
        f=sample_file(p)
        rows.append(dict(p,gender=gender,tag=tag,model=BASE[p['voice']][0],builtin=p['id'] in BASE,
                         ready=f.is_file() and f.with_suffix('.voice.json').is_file(),sample=sample_id(p)))
    return dict(default=cfg['default'],items=rows,installed=(HOME/'qwen17/Qwen/config.json').is_file(),text=SAMPLE)
def manage(a):
    action=a.get('action','list')
    with LOCK:
        if action=='list':return state()
        cfg=load()
        require(a.get('id'),'请指定音色')
        item=resolve(a['id'],cfg)
        key=item['id']
        if action=='default':cfg['default']=key
        elif action in ('rename','add'):
            name=a['name'].strip()
            require(0<len(name)<=24 and name.isprintable(),'名称须为 1 至 24 个可见字符')
            if action=='add':
                key=item['id']='v-'+uuid.uuid4().hex[:12]
                style=a.get('style','').strip() or item['style']
                require(len(style)<=240 and style.isprintable(),'讲述风格限一行，最多 240 字')
                require(len(cfg['items'])<48,'最多保存 48 个音色')
                item['style']=style
            require(not any(name.casefold() in (k,v['name'].casefold()) and key!=k for k,v in cfg['items'].items()),'请换一个名称')
            item['name']=name
            cfg['items'][key]=item
        elif action=='remove':
            require(key not in BASE,'内置音色不能移除')
            require(key!=cfg['default'],'请先切换默认音色')
            del cfg['items'][key]
        else:raise ValueError('无效的音色操作')
        save(cfg)
        return dict(state(),changed=key)
