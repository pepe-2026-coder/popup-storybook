"""In-process video cuts. The bundle stores indexed JPEG frames for exact random seeks.
Only the creator CLI opens an input video. A reader never executes a demuxer on a book.
"""
import struct, math, bisect
from pathlib import Path
import skia as sk
from paper import AA, ink, ease, shade, color, poly

MAGIC=b'PBFRM01\0'
def unpack(file):
    with file.open('rb') as stream:
        if stream.read(8)!=MAGIC:raise ValueError('无法识别片段')
        count,rate=struct.unpack('<II',stream.read(8))
        if not 1<=count<=18000 or not 1<=rate<=60:raise ValueError('视频索引越界')
        sizes=struct.unpack('<%dI'%count,stream.read(count*4))
    pos=16+count*4;index=[]
    for n in sizes:
        if not 20<=n<=8*1024**2:raise ValueError('帧大小超限')
        index.append((pos,n));pos+=n
    if pos!=file.stat().st_size:raise ValueError('视频帧索引不完整')
    return index,rate

class Clips:
    def __init__(self,root,sources):
        self.data={}
        self.cache={}
        for name,src in sources.items():
            p=(root/src).resolve()
            if not p.is_relative_to(root.resolve()) or p.suffix.lower()!='.pframes':raise ValueError('无效视频引用')
            self.data[name]=(p,*unpack(p))
    def read(self,name,t):
        file,index,rate=self.data[name]
        n=min(len(index)-1,max(0,int(t*rate+.00001)))
        key=(name,n)
        if key not in self.cache:
            pos,size=index[n]
            with file.open('rb') as f:
                f.seek(pos);raw=f.read(size)
            data=sk.Data.MakeWithCopy(raw)
            codec=sk.Codec.MakeFromData(data)
            if not codec or not raw.startswith(b'\xff\xd8') or codec.getInfo().width()*codec.getInfo().height()>8500000:raise ValueError('视频帧无效')
            image=sk.Image.MakeFromEncoded(data).makeRasterImage()
            if not image:raise ValueError('视频解码失败')
            if len(self.cache)>2:self.cache.clear()
            self.cache[key]=image
        return self.cache[key]
    def paint(self,stage,frame,idx,t,shot):
        from render import face
        c=stage.c
        w,h=stage.size
        vertical=w<h
        settings=shot['screen']
        spec={**settings,**(settings.get('portrait',{}) if vertical else {})}
        elapsed=max(0,t);progress=ease(t/shot['_seconds']);entry=ease(t/.39)
        u=min(w,h)/1080
        def text(s,x,y,sz,col='fff3da',maxw=.89,center=False,title=False,alpha=1):
            if not s:return
            font=sk.Font(face('',title),sz*u)
            font.setSubpixel(True)
            font.setEmbolden(title or sz>62)
            bw=font.measureText(s)
            if bw>w*maxw:font.setSize(sz*u*w*maxw/bw)
            if center:x-=font.measureText(s)/2
            c.drawString(s,x,y,font,ink(col,alpha))
        c.drawPaint(shade((0,0),(w*.7,h),[0xff102f31,0xff193b39,0xff0e2026]))
        for i in range(32):
            x=w*((i*.618034+.02*progress)%1);y=h*((i*.427+.17)%1)
            r=(2+i%3)*u
            c.drawCircle(x,y,r,ink('ffdc99',.20+math.sin(i+progress)*.08))
        def place(s,box,rad):
            x,y,r,b=box
            im=self.read(s['source'],s.get('offset',0)+elapsed*s.get('speed',1))
            iw,ih=im.width(),im.height()
            left,top,right,bottom=s.get('crop',[0,0,1,1])
            sx,sy=left*iw,top*ih;dw,dh=(right-left)*iw,(bottom-top)*ih
            dest=sk.Rect.MakeLTRB(x,y,r,b)
            z0,z1=s.get('zoom',[1,1])
            z=z0+(z1-z0)*progress
            ratio=min(dw/(r-x),dh/(b-y))/max(z,1)
            sw,sh=ratio*(r-x),ratio*(b-y)
            fx,fy=s.get('focus',[.5,.5])
            sx+=(dw-sw)*fx;sy+=(dh-sh)*fy
            src=sk.Rect.MakeXYWH(sx,sy,sw,sh)
            if rad:
                c.drawRoundRect(sk.Rect.MakeLTRB(x,y+12*u,r,b+12*u),rad,rad,ink('000807',.28))
            c.save()
            c.clipRRect(sk.RRect.MakeRectXY(dest,rad,rad),True)
            c.drawImageRect(im,src,dest,sk.SamplingOptions(sk.FilterMode.kLinear))
            c.restore()
            if rad:c.drawRoundRect(dest,rad,rad,ink('ffe7bd',.46,2*u))
        mode=spec.get('layout','full')
        headline=spec.get('headline','');micro=spec.get('eyebrow','');sub=spec.get('sub','')
        if mode=='opening':
            # Reserve negative space for the same safe title used by paper scenes.
            box=(.05*w,.436*h,.95*w,.737*h) if vertical else (.222*w,.278*h,.778*w,.82*h)
            place(spec,box,28*u)
        elif mode=='full':
            place(spec,(0,0,w,h),0)
            if headline:
                c.drawRect(sk.Rect.MakeLTRB(0,0,w,h*.28),shade((0,0),(0,h*.28),[0xd7112b2c,0x00112b2c]))
                text(headline,w*.055,h*.116,62,title=True)
        elif mode=='card':
            if vertical:
                rect=(.059*w,.30*h,.941*w,.77*h)
                x=w*.068;y=h*.134;mw=.88
            else:
                ar=spec.get('aspect',1.48)
                hh=min(.75*h,w*.55/ar)
                rect=(w*.665-hh*ar/2,h*.47-hh/2,w*.665+hh*ar/2,h*.47+hh/2)
                x=w*.064;y=h*.31;mw=.303
            delta=(1-entry)*18*u
            place(spec,rect,27*u)
            text(micro,x,y+delta,33,'f6bd70',mw)
            text(headline,x,y+(93 if vertical else 123)*u+delta,87 if vertical else 92,'fff3d6',mw,title=True)
            if sub:
                c.drawLine(x,y+155*u,x+64*u,y+155*u,ink('edb870',1,4*u)) if not vertical else None
                text(sub,x,y+(156 if vertical else 232)*u+delta,36,'c0d9d1',mw)
        elif mode=='pair':
            if vertical:
                place(spec,(w*.05,h*.09,w*.95,h*.38),26*u)
                place(spec['second'],(w*.27,h*.409,w*.73,h*.825),26*u)
            else:
                place(spec,(w*.055,h*.178,w*.673,h*.788),23*u)
                place(spec['second'],(w*.707,h*.08,w*.935,h*.83),23*u)
                text(micro,w*.055,h*.133,35,'ffc885',.60)
        else:
            rect=spec.get('box',[.12,.105,.88,.82] if not vertical else [.04,.23,.96,.74])
            box=tuple(v*(w if i%2==0 else h) for i,v in enumerate(rect))
            place(spec,box,21*u)
            text(headline,w*.5,box[1]-36*u,50,'ffe6b0',.9,True,True)
        if spec.get('pointer'):
            a,b,x,y=spec['pointer']
            if a<=elapsed<b:
                pp=(elapsed-a)/(b-a)
                c.drawCircle(w*x,h*y,(19+24*pp)*u,ink('ffc26a',.97*(1-pp),5*u))
                c.drawCircle(w*x,h*y,9*u,ink('ffcd73',.95))
        if spec.get('wipe') and idx and elapsed<.36:
            old=stage.scenes[idx-1]
            if old.get('screen'):
                c.save();c.clipRect(sk.Rect.MakeLTRB(w*ease(elapsed/.36),0,w,h))
                self.paint(stage,frame,idx-1,old['_seconds']-1/stage.fps,old);c.restore()
                x=w*ease(elapsed/.36)
                c.drawLine(x,0,x,h,ink('ffe1a2',.74,4*u))
