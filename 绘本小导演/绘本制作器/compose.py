"""Compact authoring cues to a deterministic 24 fps paired storyboard."""
import math, re, wave, sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'引擎'))
import core as c
import voice_profiles as voices

PRESETS={'靠近':(6.7,4.6,9.5),'全景':(8,6.2,12),'对话':(5.1,4.25,6.2),'穿行':(6.5,5.2,13),'停驻':(5.6,5.6,2.3)}
LIGHTS={'白天':None,'黄昏':['6e365d',.16],'夜晚':['102057',.39],'暖光':['ffb238',.12]}
HEIGHTS={'sheep':1.04,'lamb':.9,'wolf':1.01,'crowd':1.73,'hug':1.92,'kind':1.76,'stern':1.76,'lamp':.72}
def catalog():
    assets=c.load(c.MEDIA/'山谷/素材表.json')
    if (c.MEDIA/'山谷/lamp.png').is_file(): assets['lamp']={'file':'山谷/lamp.png'}
    return assets

def source(path,kind):
    p=c.inside(c.MEDIA,path)
    c.need(p.is_file(),f'素材库缺少 {path}')
    c.need(p.suffix.lower() in (('.wav',) if kind=='sound' else ('.jpg','.png','.webp','.jpeg')),'素材类型不符')
    return path

def words(scene):
    return ''.join(scene['text'] if isinstance(scene['text'],list) else [scene['text']])

def recorded(story,s):
    identity=[s['id'],words(s),s.get('acting','')]
    if not (story.get('narration') or s.get('audio') or s.get('silent')):
        sig=voices.signature(voices.profile(story))
        if sig!=['vivian',voices.STYLE]:identity.append(sig)
    key=c.digest(c.dump(identity))[:16]
    return f"讲述/{story['id']}/{key}.wav"

def length(rel):
    with wave.open(str(c.inside(c.MEDIA,source(rel,'sound'))),'rb') as f:
        return f.getnframes()/f.getframerate()

def scene_check(s,story):
    c.name(s['id'])
    text=s['text']
    c.need(isinstance(text,str) or isinstance(text,list) and all(isinstance(t,str) and t.strip() for t in text),'text 需要文字或句子列表')
    c.need(0<len(words(s))<=300,'每幕请填写 1 至 300 字，长文拆幕')
    c.need(s.get('move','靠近') in PRESETS and s.get('light','白天') in LIGHTS,'未知运镜或光线')
    c.need(s.get('place','山坡') in ('山坡','村口','树林','自设'),'未知地点')
    c.need(0<=len(s.get('actors',[]))<=6,'一幕最多六件主体')
    for item in s.get('actors',[]):
        a={'asset':item} if isinstance(item,str) else item
        c.need(a['asset'] in story['assets'],'未登记纸件 '+a['asset'])
        c.need(a.get('action','呼吸') in ('呼吸','跳跃','跑入','出现','静止'),'动作未登记')
    if 'audio' in s:source(s['audio'],'sound')
    if s.get('sky'):source(s['sky'],'picture')
    if s.get('fx'):source(s['fx'],'sound')
    if 'seconds' in s:c.need(.5<=s['seconds']<=180,'镜长需在 0.5 到 180 秒')

def compile_book(story,preview=False):
    scenes=story['scenes']
    c.need(bool(scenes),'还没有分镜')
    fps=24
    out=dict(title=story['title'],fps=fps,skies={},assets={},shots=[],trail=dict(legs=[],flora={},skipFx=['山谷/page.wav']))
    base=story['assets']
    def use(key):
        out['assets'][key]=base[key]
        return key
    if story.get('decor',True):
        for key,options in [('field',['oak','pine']),('forest',['pine']),('flowers',['bloom'])]:
            out['trail']['flora'][key]=[use(a) for a in options if a in base]
    narration=[]
    main=story.get('narration')
    if main:narration.append(dict(file=source(main,'sound'),db=-.5))
    if story.get('music'):out['music']=dict(file=source(story['music'],'sound'),db=-23,duck=6)
    start=0
    for i,s in enumerate(scenes):
        scene_check(s,story)
        sid=s['id']
        lines=s['text'] if isinstance(s['text'],list) else [s['text']]
        shared=bool(main)
        file=s.get('audio') or recorded(story,s)
        silent=not shared and (s.get('silent') or not c.inside(c.MEDIA,file).exists())
        c.need(not silent or s.get('silent') or preview,'请先用 pbook_narrate 生成 '+sid+' 的讲述，或明确指定 silent')
        c.need(not shared or 'seconds' in s,'使用整轨时每幕须给 seconds')
        c.need(not shared or not (s.get('audio') or s.get('silent')),'整轨不能混用单段音轨或静音幕')
        lead,tail=(.1,.18) if shared else (.64 if i==0 or s.get('turn') else .24,.55)
        voice_len=0 if shared or silent else length(file)
        if voice_len:narration.append(dict(file=file,at=start+lead,db=-.5))
        default=(voice_len or max(1.6,len(words(s))*.28))+lead+tail
        sec=math.ceil(s.get('seconds',default)*fps-1e-8)/fps
        c.need(not voice_len or lead+voice_len<=sec,'镜长不足以容纳配音 '+sid)
        ranges=s.get('timing')
        if not ranges:
            weights=[max(1,len(t)) for t in lines]
            scale=(voice_len or sec-lead-tail)/sum(weights)
            ranges=[[lead+scale*sum(weights[:n]),lead+scale*sum(weights[:n+1])] for n in range(len(lines))]
        c.need(len(ranges)==len(lines),'timing 需与字幕数一致')
        cues=[]
        for j,(line,(a,b)) in enumerate(zip(lines,ranges)):
            c.need(0<=a<b<=sec+.00001,'字幕时码超出镜头 '+sid)
            cue=dict(id=f'{sid}_{j+1}',text=line,speaker='讲述者',at=round(a,6),end=round(b,6))
            if silent:cue['captionOnly']=True
            cues.append(cue)
        place=s.get('place','山坡')
        sky=s.get('sky') or story['sky']
        out['skies'][sid]=source(sky,'picture')
        near,far,travel=PRESETS[s.get('move','靠近')]
        camera=dict(x=[[0,-.25],[1,.08]],span=[[0,near],[1,far]],angle=[[0,-5],[1,4]],pitch=[[0,18],[1,12]],y=1.36)
        if s.get('move')=='停驻':camera=dict(span=near,angle=1,pitch=14)
        shot=dict(label=s.get('label') or sid,note=s.get('note',''),sky=sid,camera=camera,duration=sec,tail=0,lines=cues,layers=[],fx=[])
        if i==0:
            shot.update(title=story['title'],titleSeconds=min(sec-.18,3.7),pop=.66)
        elif s.get('turn'):
            shot.update(turn=.78)
            out['shots'][-1]['fx'].append(dict(file=source('山谷/page.wav','sound'),at=.94,db=-33))
        if s.get('fx'):shot['fx'].append(dict(file=s['fx'],at=.16,db=-34))
        leg=dict(start=i+1,note=s.get('note','') or shot['label'],sky=sid,biome='forest' if place=='树林' else 'field',
                 travel=[[0,0],[.59,travel*.79],[1,travel]],cards=[],seed=310+i,eye=[[0,1.2],[1,1.55]])
        if i+1==len(scenes):
            leg['travel'][-1:]=[[.92,travel],[1,travel]]
        tint=LIGHTS[s.get('light','白天')]
        if tint:leg['tint']=shot['tint']=tint
        if story.get('decor',True) and place!='自设':
            for key,x,z,h in [('pine',-4,-2,3.16),('pine' if place=='树林' else 'oak',-3.2,-1,3.55),
                               ('pine' if place=='树林' else 'village',3.1,-1.75,3.24 if place!='山坡' else 2.45),
                               ('bloom',-3.5,1.96,1.12),('bloom',3.58,1.84,1.1)]:
                if key in base:shot['layers'].append(dict(asset=use(key),x=x,z=z,h=h,flip=x>0 and key=='bloom'))
            if place!='树林' and 'village' in base:
                leg['cards'].append(dict(asset=use('village'),at=travel+11,x=1.65,h=4 if place=='村口' else 2.9))
        actors=s.get('actors',[])
        for n,item in enumerate(actors):
            a=dict(asset=item) if isinstance(item,str) else item
            key=use(a['asset'])
            base_key=key.lstrip('@')
            x=a.get('x',(n-(len(actors)-1)/2)*2.33)
            h=a.get('height',HEIGHTS.get(base_key,2.16))
            side=a.get('side',x*.64)
            data=dict(asset=key,flip=a.get('flip',x>0 and base_key in ('lamb','sheep')),h=h)
            at=a.get('at',.05)
            c.need(0<=at<.98 and .08<=h<=8,'动作起点或高度超范围')
            if 'until' in a:data['to']=a['until']
            if 'at' in a:data['from']=at
            action=a.get('action','呼吸')
            if action in ('跑入','跳跃'):data['hop']=[at,.99,5 if action=='跑入' else 3,.16]
            if action=='出现':data['opacity']=[[at,0],[min(1,at+.2),1]]
            if action=='呼吸':data['lean']=[[0,-1.5],[.48,2],[1,-1]]
            wide=dict(data,x=x,h=h*1.19,z=a.get('z',.32+n*.06))
            tall=dict(data,x=side,at=travel+5.1+a.get('depth',0))
            if action=='跑入':
                wide['x']=[[at,4.1 if x>0 else -4.1],[.99,x]]
                tall['at']=[[at,travel+11],[.99,tall['at']]]
            shot['layers'].append(wide)
            leg['cards'].append(tall)
        out['shots'].append(shot)
        out['trail']['legs'].append(leg)
        start+=sec
    if main:c.need(length(main)<=start+.000001,'整轨比总时长长，请延长最后一幕')
    if narration:out['narration']=narration
    return out
