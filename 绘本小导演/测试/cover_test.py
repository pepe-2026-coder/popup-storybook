"""Visual and geometric regression checks for center-cropped video posters."""
from pathlib import Path
import sys, tempfile, zipfile, json, math, copy
ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT/'引擎'))
import core as c, render, numpy as np, skia as sk
def check_ink(w,h,title,family=''):
    x,y,sz=render.cover_type(w,h,title,family)
    canvas=sk.Surface(w,h)
    g=canvas.getCanvas()
    g.clear(0)
    render.lettering(g,title,x,y,sz,w,family,True,1)
    mask=canvas.makeImageSnapshot().toarray()[:,:,3]
    yy,xx=np.nonzero(mask>0)
    for ratio in [3/4,4/3]:
        l,t,r,b=render.cover_window(w,h,ratio)
        gap=min((min(xx)-l)/(r-l),(r-max(xx)-1)/(r-l),(min(yy)-t)/(b-t),(b-max(yy)-1)/(b-t))
        assert gap>.047,(w,h,title,ratio,gap)
def proof(p,base):
    m=c.inspect(p,base)
    b=c.load(base/'timeline.json')
    t=c.plan(b,base)
    if not b['shots'][0].get('title'):return
    label=b['shots'][0]['title']
    for width in [270,540,720,1080]:
        for a,d in [(9,16),(16,9)]:check_ink(width*a//9,width*d//9,label)
    board=sk.Surface(1260,790);cv=board.getCanvas();cv.clear(0xfff3ece0)
    for j,mode in enumerate(['tall','wide']):
        stage=c.stage_for(b,base,t,mode,540,False)
        w,h=stage.size
        for n,time in enumerate([0,1.9]):
            stage.paint(min(round(time*24),b['shots'][0]['_frames']-1))
            frame=stage.surface.makeImageSnapshot().makeRasterImage()
            x=10+n*625
            for r in [.75,4/3]:
                width=210 if r==.75 else 385
                height=round(width/r)
                sr=sk.Rect.MakeLTRB(*render.cover_window(w,h,r))
                dst=sk.Rect.MakeXYWH(x,30+j*385,width,height)
                cv.drawImageRect(frame,sr,dst,render.AA)
                x+=width+10
    data=bytes(board.makeImageSnapshot().encodeToData(sk.kJPEG,94))
    (ROOT/'测试'/(b['title']+'-封面检查.jpg')).write_bytes(data)
    print(label,'OK')
if __name__=='__main__':
    for p in (ROOT/'书架').glob('*.pbook'):
        with tempfile.TemporaryDirectory() as d:proof(p,Path(d))
    for msg in ['花','春天来了','我要睡觉觉','谁在森林里点亮了第一盏灯？','PBook 2026','Moonlit Forest']:
        for w,h in [(1080,1920),(1920,1080),(540,960),(960,540)]:check_ink(w,h,msg)

    print('PASS cover title bounds')
