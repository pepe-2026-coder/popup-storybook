"""Content addressed library. A sprite rectangle is part of its identity."""
import sqlite3, re, json, threading, tempfile
from pathlib import Path
import core as c
from paper import asset, sk, AA

HOME=c.MEDIA/'馆藏'
HOME.mkdir(exist_ok=True)
DEFAULT='山谷纸雕'
seeding=threading.Lock()
seeded=False
NAMES={
 'idle':('阿禾·牧羊','人物','牧童 红帽 男孩 阿禾 站立'),
 'cry':('阿禾·呼喊','人物','牧童 男孩 阿禾 呼救 双手'),
 'fear':('阿禾·害怕','人物','牧童 男孩 阿禾 惊恐 害怕'),
 'sad':('阿禾·低头','人物','牧童 男孩 阿禾 道歉 难过'),
 'hug':('阿禾·拥抱小羊','人物','牧童 男孩 阿禾 绵羊 温暖'),
 'laugh':('阿禾·笑','人物','牧童 男孩 阿禾 笑'),
 'crowd':('奔跑的村民','人物','村民 农夫 跑步'),
 'stern':('严肃的村民','人物','村民 告诫'),
 'kind':('微笑的村民','人物','村民 和好'),
 'sheep':('戴铃铛的羊','动物','小羊 绵羊 牧场'),
 'lamb':('跳跃的小羊','动物','羊羔 跑跳'),
 'wolf':('大灰狼','动物','狼 森林 反派'),
 'village':('红顶村庄','建筑','小镇 房屋 村口'),
 'oak':('大橡树','植物','秋天 山坡 大树'),
 'pine':('松树林','植物','森林 松树 树林 冷杉'),
 'bloom':('野花丛','植物','花朵 草地 前景'),
 'lamp':('小提灯','道具','夜晚 灯笼 暖光'),
 'valley':('山谷远景','背景','山坡 草原 天空 高山'),
 'bell':('羊铃','音效','铃声 羊群'),
 'page':('翻页','音效','书页 纸张 过渡'),
 'score':('山坡上的牧童','音乐','器乐 童话 轻快 转折')
}
def database():
    db=sqlite3.connect(HOME/'素材.sqlite',timeout=15)
    db.row_factory=sqlite3.Row
    db.executescript('''
    CREATE TABLE IF NOT EXISTS item (id TEXT PRIMARY KEY, title TEXT, kind TEXT, style TEXT, tags TEXT,
        src TEXT, file TEXT, rect TEXT, content TEXT UNIQUE);
    CREATE TABLE IF NOT EXISTS usage (id TEXT, title TEXT, PRIMARY KEY(id,title));
    ''')
    return db

def checktext(value):
    c.need(isinstance(value,str) and len(value)<=240,'元数据应为 240 字以内的文本')
    return value.strip()

def put(db,path,key,rect=None,style=DEFAULT,title=None,kind=None,tags='',origin='',book=None):
    c.name(key)
    c.need(path.is_file() and path.stat().st_size<=160*1024**2 and path.suffix.lower() in ('.wav','.png','.jpg','.jpeg','.webp'),'不支持的文件')
    raw=path.read_bytes()
    h=c.digest(raw)
    if rect is not None:
        c.need(isinstance(rect,list) and len(rect)==4 and all(type(x)==int for x in rect),'图集裁剪必须为四个整数')
    r=json.dumps(rect,separators=(',',':'))
    identity=h+r
    existing=db.execute('SELECT id FROM item WHERE content=?',(identity,)).fetchone()
    if existing:
        key=existing['id']
    else:
        c.media_check(path)
        if rect:
            im=sk.Codec.MakeFromData(sk.Data.MakeWithCopy(raw)).getInfo()
            c.need(0<=rect[0]<rect[2]<=im.width() and 0<=rect[1]<rect[3]<=im.height(),'裁剪超出图片')
        if db.execute('SELECT 1 FROM item WHERE id=?',(key,)).fetchone():
            key=key[:60]+'-'+c.digest(identity.encode())[:10]
        dst=HOME/'objects'/(h+path.suffix.lower())
        if not dst.exists():c.write(dst,raw)
        if not kind:kind='音效' if path.suffix.lower()=='.wav' else '道具'
        c.need((kind in ('音效','音乐'))==(path.suffix.lower()=='.wav'),'音频请使用 音效 或 音乐 类别')
        db.execute('INSERT INTO item VALUES (?,?,?,?,?,?,?,?,?)',(key,checktext(title or key),checktext(kind),
            checktext(style),checktext(tags),origin,dst.relative_to(c.MEDIA).as_posix(),r,identity))
    if book:db.execute('INSERT OR IGNORE INTO usage VALUES (?,?)',(key,book))
    return key

def seed():
    global seeded
    if seeded:return
    with seeding:
        if seeded:return
        with database() as db:
            base=c.load(c.MEDIA/'山谷/素材表.json')
            for key,ext in [('valley','png'),('lamp','png'),('bell','wav'),('page','wav')]:
                base[key]={'file':'山谷/'+key+'.'+ext}
            for key,a in base.items():
                p=c.inside(c.MEDIA,a['file'])
                if not p.exists():continue
                title,kind,tags=NAMES[key]
                put(db,p,key,a.get('rect'),title=title,kind=kind,tags=tags,origin=a['file'])
        seeded=True

def get(key):
    seed()
    with database() as db:row=db.execute('SELECT * FROM item WHERE id=?',(key.lstrip('@'),)).fetchone()
    c.need(row is not None,'素材库中找不到 '+key)
    return dict(row)

def spec(item):
    d={'file':item['file']}
    if item['rect']!='null':d['rect']=json.loads(item['rect'])
    return d

def bind(b):
    for s in b['scenes']:
        for a in s.get('actors',[]):
            key=a if isinstance(a,str) else a['asset']
            if key.startswith('@') or key not in b['assets']:
                item=get(key)
                c.need(item['kind'] not in ('音乐','音效','背景'),'请用纸件 ID')
                b['assets'][key]=spec(item)
        for field in ('sky','fx','audio'):
            if isinstance(s.get(field),str) and s[field].startswith('@'):
                s[field]=get(s[field])['file']
    for field in ('sky','music'):
        if isinstance(b.get(field),str) and b[field].startswith('@'):
            b[field]=get(b[field])['file']

def harvest(b,root,style=DEFAULT):
    seed()
    processed=[]
    with database() as db:
        def one(ident,a,kind):
            d={'file':a} if isinstance(a,str) else a
            rel=d['file']
            src=c.inside(root,rel)
            key=ident.lstrip('@')
            if key=='score' and style==DEFAULT:
                title,kind,tags=NAMES['score']
            else:title,tags=key,''
            processed.append(put(db,src,c.safe_label(key),d.get('rect'),style,title,kind,tags,rel,b['title']))
        for k,a in b['assets'].items():one(k,a,'道具')
        for k,a in b['skies'].items():one(k,a,'背景')
        music=b.get('music',[])
        for a in music if isinstance(music,list) else [music]:one(Path(a['file']).stem,a,'音乐')
        for s in b['shots']:
            for a in s.get('fx',[]):one(Path(a['file']).stem,a,'音效')
    return list(dict.fromkeys(processed))

def search(q='',style='',kind='',limit=40,verbose=False):
    seed()
    with database() as db:
        rows=db.execute('SELECT item.*, (SELECT count(*) FROM usage u WHERE u.id=item.id) AS uses FROM item ORDER BY rowid').fetchall()
        results=[]
        for row in rows:
            if kind and kind!=row['kind'] or style and style!=row['style']:continue
            hay=' '.join(str(row[k]) for k in ('id','title','tags','kind','style')).casefold()
            if not all(t in hay for t in q.casefold().split()):continue
            result={k:row[k] for k in ('id','title','kind','style','uses')}
            if verbose:
                result['tags']=row['tags']
                result['stories']=[r[0] for r in db.execute('SELECT title FROM usage WHERE id=?',(row['id'],))]
            results.append(result)
        return results[:max(1,min(1000,limit))]

def manage(a):
    seed()
    op=a.get('action','search')
    if op=='search':
        rows=search(a.get('query',''),a.get('style',''),a.get('kind',''),a.get('limit',24))
        return {'items':[[i['id'],i['title'],i['kind'],i['style'],i['uses']] for i in rows]}
    if op=='register':
        with database() as db:
            path=c.inside(c.MEDIA,a['file'])
            key=put(db,path,a['id'],a.get('rect'),a.get('style',DEFAULT),a.get('title'),a.get('kind'),a.get('tags',''),a['file'])
            return {'id':key,'reference':'@'+key}
    if op=='tag':
        row=get(a['id'])
        fields={k:checktext(a.get(k,row[k])) for k in ('title','tags','style','kind')}
        c.need((fields['kind'] in ('音效','音乐'))==(row['kind'] in ('音效','音乐')),'类别与素材类型不符')
        with database() as db:
            db.execute('UPDATE item SET title=:title,tags=:tags,style=:style,kind=:kind WHERE id=:id',dict(fields,id=row['id']))
        return fields
    if op=='harvest':
        from playback import shelf,find
        f=shelf[find(a['book'])][0]
        with tempfile.TemporaryDirectory() as folder:
            c.inspect(f,Path(folder))
            return {'ids':harvest(c.load(Path(folder)/'timeline.json'),Path(folder),a.get('style',DEFAULT))}
    if op=='preview':
        row=get(a['id'])
        c.need(row['kind'] not in ('音乐','音效'),'音频可在播放界面的素材库试听')
        return thumb(row)
    raise ValueError('不支持的素材操作')

def thumb(row):
    key=c.digest(row['content'].encode())
    path=HOME/'thumbs'/(key+'.png')
    if not path.exists():
        img=asset(c.MEDIA,spec(row),False)
        ratio=min(1,320/max(img.width(),img.height()))
        w,h=max(1,round(img.width()*ratio)),max(1,round(img.height()*ratio))
        surf=sk.Surface(w,h)
        surf.getCanvas().clear(0)
        surf.getCanvas().drawImageRect(img,sk.Rect.MakeWH(w,h),AA)
        c.write(path,bytes(surf.makeImageSnapshot().encodeToData(sk.kPNG,100)))
    return path.read_bytes()
