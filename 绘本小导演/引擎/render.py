"""Render a cut-paper picture book. Usage: python render.py /path/to/book.json --preview"""
import argparse
import os
import bisect
from functools import lru_cache
import json
import math
from pathlib import Path
import subprocess
import time

import numpy as np
import skia as sk

from timeline import ffmpeg, plan, mix, anchor
from paper import AA, PI, Lens, Card, asset, stock, ink, shade, color, sin, cos, book, turn, ease, value


def gpu_context():
    # GL initialization can abort the process on a headless Windows session.
    # Keep CPU rendering available even when the optional driver is installed.
    if os.environ.get("PBOOK_GPU") != "1":
        return None, None
    try:
        import glcontext
        gl = glcontext.default_backend()(glversion=330, mode="standalone")
        return gl, sk.GrDirectContext.MakeGL()
    except (ImportError, AttributeError, RuntimeError, OSError, ValueError) as exc:
        print("Using CPU:", exc)
        return None, None


@lru_cache(None)
def face(name, title):
    mgr = sk.FontMgr.RefDefault()
    for candidate in [name, "KaiTi" if title else "Microsoft YaHei",
                      "PingFang SC", "Noto Sans CJK SC", "SimHei", "Arial"]:
        if not candidate:
            continue
        font = sk.Typeface.MakeFromFile(candidate) if Path(candidate).is_file() else mgr.matchFamilyStyle(candidate, sk.FontStyle())
        if font:
            return font
    raise ValueError("Set font and titleFont to installed typefaces or font paths")


def lettering(c, msg, x, y, size, width, fontname="", title=False, opacity=1):
    f = sk.Font(face(fontname, title), size)
    f.setSubpixel(True)
    if any(g == 0 for g in f.textToGlyphs(msg)):
        raise ValueError(f"Missing glyphs for {msg!r}. Set font or titleFont.")
    if f.measureText(msg) > width:
        size *= width / f.measureText(msg)
        f.setSize(size)
    x -= f.measureText(msg)/2
    if title:
        for dy, col, thickness in [(size*.064, "7a4424", .112), (0, "ffe7a6", .108),
                                   (0, "fff4cd", .071), (0, "a33823", .019), (0, "972a1b", 0)]:
            c.drawString(msg, x, y+dy, f, ink(col, opacity, size*thickness))
    else:
        c.drawString(msg, x, y+size*.045, f, ink("281811", opacity*.97, size*.139))
        c.drawString(msg, x, y, f, ink("fff2d5", opacity, size*.012))
        c.drawString(msg, x, y, f, ink("fff5d9", opacity))


def cover_window(w,h,ratio):
    """Centered thumbnail crop, in source pixels."""
    cw,ch=min(w,h*ratio),min(h,w/ratio)
    return ((w-cw)*.5,(h-ch)*.5,(w+cw)*.5,(h+ch)*.5)


def cover_proofs(movie, width, height):
    """Decode frame zero of the final MP4. Keep exact centered 3:4 and 4:3 posters."""
    for a,b in [(3,4),(4,3)]:
        unit=min(width//a,height//b)
        cw,ch=a*unit,b*unit
        dest=movie.with_name(f'{movie.stem}-{a}x{b}.jpg')
        subprocess.run([ffmpeg(),'-v','error','-nostdin','-y','-i',str(movie),
                        '-vf',f'format=yuv444p,crop={cw}:{ch}:(iw-ow)/2:(ih-oh)/2:exact=1',
                        '-frames:v','1','-q:v','2','-update','1',str(dest)],check=True)


@lru_cache(maxsize=256)
def cover_type(w,h,msg,family):
    # Keep the *painted* extent (including the extruded edge) inside both crops.
    left=cover_window(w,h,3/4)[0]
    top=cover_window(w,h,4/3)[1]
    sw,sh=w-2*left,h-2*top
    target_width=.855*sw
    target_height=min(.194*sh,.181*min(w,h))
    f=sk.Font(face(family,True),256)
    glyphs=f.textToGlyphs(msg)
    if not glyphs or 0 in glyphs:
        raise ValueError(f'Missing glyphs for {msg!r}')
    x=0
    l,r,a,b=0,0,0,0
    for rect,advance in zip(f.getBounds(glyphs),f.getWidths(glyphs)):
        l=min(l,x+rect.left());r=max(r,x+rect.right())
        a=min(a,rect.top());b=max(b,rect.bottom());x+=advance
    out=.065*256
    l-=out;r=max(r,x)+out;a-=out;b+=out+.064*256
    scale=min(target_width/(r-l),target_height/(b-a))
    cx=w/2-(l+r-x)*.5*scale
    cy=top+sh*(.174 if w<h else .169)
    return cx,cy-(a+b)*.5*scale,256*scale


def variation(d, portrait):
    return {**d, **d.get("portrait", {})} if portrait else d


class Theatre:
    def __init__(self, spec, root, timeline, size, captions, ctx=None):
        self.spec, self.shots = spec, spec["shots"]
        self.fps, self.total, dialogue = timeline
        self.start = [s["_first"] for s in self.shots]
        self.size = w, h = size
        self.portrait = w < h
        self.cues = [(a, b, line["text"]) for a, b, line, _ in dialogue] if captions else []
        self.starts = [a for a, _, _ in self.cues]
        self.images = {k: asset(root, v) for k, v in spec["assets"].items()}
        self.skies = {k: asset(root, v, False) for k, v in spec["skies"].items()}
        self.pages = {}
        self.verso = stock([], True)
        self.pixels = np.empty((h, w, 4), np.uint8)
        self.info = sk.ImageInfo.MakeN32Premul(w, h)
        self.surface = sk.Surface.MakeRenderTarget(ctx, sk.Budgeted.kYes, self.info) if ctx else None
        self.gpu = self.surface is not None
        if not self.gpu:
            self.surface = sk.Surface.MakeRasterDirect(self.info, self.pixels)
        self.c = self.surface.getCanvas()
        self.table = shade((0, h*.43), (0, h), [0xff152f32, 0xff385a50, 0xff152d2e])
        self.vignette = sk.Paint(Shader=sk.GradientShader.MakeRadial((w*.5, h*.45), math.hypot(w,h)*.57,
                    [0x001d1420, 0x001d1420, 0x47170907], [0, .55, 1]))
        self.scenes = []
        for s in self.shots:
            group = spec["sets"][s["set"]] if "set" in s else {}
            scene = {**group, **s}
            scene["layers"] = [variation(i, self.portrait) for i in group.get("layers", []) + s.get("layers", [])]
            scene["camera"] = variation(scene.get("camera", {}), self.portrait)
            self.scenes.append(scene)
        self.clips=None
        if spec.get("movies"):
            from clips import Clips
            self.clips=Clips(root,spec["movies"])
        self.trail = None
        if self.portrait and spec.get("trail"):
            from trail import Trail
            self.trail = Trail(self, spec["trail"])

    def lens(self, idx, t):
        """Join camera trajectories during a leaf turn, even with different shot scales."""
        shot = self.scenes[idx]
        settings = shot["camera"]
        for boundary in (idx, idx+1):
            if not 0 < boundary < len(self.scenes):
                continue
            left, right = self.scenes[boundary-1:boundary+1]
            duration = right.get("turn", 0)
            if not duration:
                continue
            u = t if boundary == idx else t-shot["_seconds"]
            r = min(duration*.5+.49, left["_seconds"]*.5, right["_seconds"]*.5)
            if abs(u) >= r:
                continue
            weight = ease(.5+.5*u/r)
            defaults = dict(x=0, y=1.32, z=0, span=6.65, distance=13, pitch=19, angle=0)
            settings = {}
            for key, default in defaults.items():
                a = value(left["camera"].get(key,default), left["_seconds"]+min(0,u), left)
                b = value(right["camera"].get(key,default), max(0,u), right)
                settings[key] = a + (b-a)*weight
        return Lens(self.size, settings, t, shot)

    def paint_spread(self, frame, idx, t, shot):
        c, (w, h), fps = self.c, self.size, self.fps
        remaining = shot["_seconds"] - t
        lens = self.lens(idx, t)
        sky = self.skies[shot["sky"]]
        pagekey = tuple(shot.get("palette", self.spec.get("palette", ["91a75c","dbc471","a2ae57"])))
        if "paper" in shot:
            pagekey = shot["paper"]
            if pagekey not in self.pages:
                self.pages[pagekey] = self.skies[pagekey]
        elif pagekey not in self.pages:
            self.pages[pagekey] = stock(pagekey)
        # Distant cyclorama gets less parallax than any object on the book.
        c.drawPaint(self.table)
        seam = max(pt[1] for pt in lens.plane()[:2]) + h*.04
        skyh = max(h*.79, seam + h*.085, w*1.16*sky.height()/sky.width())
        skyw = skyh*sky.width()/sky.height()
        left = max(w-skyw, min(0, (w-skyw)*.5 + (lens.sa*.13-lens.x*.025)*skyw))
        c.drawImageRect(sky, sk.Rect.MakeXYWH(left, seam-skyh*.89, skyw, skyh), AA)
        c.drawRect(sk.Rect.MakeLTRB(0, seam-h*.02, w, seam+skyh*.111),
                   shade((0, seam-h*.02), (0, seam+skyh*.109), [0x00172e27, 0xff243f38]))
        c.drawOval(sk.Rect.MakeXYWH(-.08*w, seam, 1.16*w, h*.41), ink("1e201b", .32))
        book(c, lens, self.pages[pagekey])
        incoming = shot.get("turn", 0)
        outgoing = self.scenes[idx+1].get("turn", 0) if idx+1 < len(self.scenes) else 0
        phase, opened = None, 1
        if incoming and t < incoming/2:
            phase, opened = .5+t/incoming, 0
        if outgoing and remaining <= outgoing/2:
            phase, opened = .5-remaining/outgoing, 0
        elif outgoing and remaining < outgoing/2+.47:
            opened = ease((remaining-outgoing/2)/.47)
        pop = shot.get("pop", .67 if incoming else 0)
        cards = []
        for layer in shot["layers"]:
            begin, finish = anchor(layer.get("from", 0), shot), anchor(layer.get("to", 1), shot)
            if begin <= t < finish:
                elapsed = t-incoming/2-layer.get("delay", 0)
                progress = min(opened, ease(elapsed/pop) if pop else 1)
                if idx==0 and shot.get("title") and pop and not incoming:
                    # The first encoded frame is also the poster. Leave the paper
                    # figures recognizable, then let the remaining hinge travel play.
                    progress=min(opened,.68+.32*progress)
                card = Card(layer, self.images, shot, t, progress)
                if phase is not None:
                    card.alpha *= ease(abs(phase-.5)*2)
                cards.append(card)
        cards.sort(key=lambda a: a.depth)
        for card in cards:
            card.ground(c, lens)
        for card in cards:
            if card.rise < .65:
                edge = sk.Path()
                edge.addPoly(lens.plane(card.h*sin(card.rise))[:2] + lens.plane()[2:], True)
                c.save()
                c.clipPath(edge, True)
                card.draw(c, lens)
                c.restore()
            else:
                card.draw(c, lens)
        if phase is not None:
            turn(c, lens, self.verso, phase)
        if "tint" in shot:
            c.drawPaint(ink(shot["tint"][0], value(shot["tint"][1], t, shot)))
        # Motes of dust catch the key light.
        now = frame/fps
        for i in range(shot.get("dust", 21)):
            px = ((i*.61803+.012*now+.01*sin(now+i)) % 1)*w
            py = ((i*.372-.019*now+.018*cos(.68*now+i)) % 1)*h*.82
            c.drawCircle(px, py, min(w, h)*(.001 + i%3*.0008), ink("fff7c3", .38+.29*sin(1.5*now+i)))
    def paint(self, frame):
        c, (w,h), fps = self.c, self.size, self.fps
        idx = bisect.bisect_right(self.start, frame) - 1
        shot = self.scenes[idx]
        t = (frame-shot["_first"])/fps
        now = frame/fps
        opening=idx==0 and bool(shot.get("title"))
        title_time=min(shot["_seconds"],shot.get("titleSeconds",3.6))
        if shot.get("screen"):
            self.clips.paint(self,frame,idx,t,shot)
        elif self.trail:
            settle=min(shot["_seconds"],title_time+1.3)
            hold=min(settle*.52,max(0,title_time-1.0))
            lift=1-ease((t-hold)/max(.001,settle-hold)) if opening else 0
            self.trail.paint(c, frame, lift)
        else:
            self.paint_spread(frame, idx, t, shot)
        c.drawPaint(self.vignette)
        if shot.get("title"):
            length = title_time if opening else shot.get("titleSeconds", 3.6)
            alpha = (ease((length-t)/max(.001,min(.6,length*.36))) if opening
                     else min(ease((t+.28)/.42), ease((length-t)/.6)))
            if alpha > 0:
                fontname=self.spec.get("titleFont","")
                if opening:
                    title=" ".join(shot["title"].splitlines())
                    x,y,size=cover_type(w,h,title,fontname)
                    lettering(c,title,x,y,size,w,fontname,True,alpha)
                else:
                    baseline = h*(.214 if self.portrait else .222)
                    lettering(c, shot["title"], w/2, baseline-.025*h*(1-alpha),
                              min(w,h)*.163, w*.84, fontname, True, alpha)
        i = bisect.bisect_right(self.starts, now) - 1
        if i >= 0 and now < self.cues[i][1]:
            text = self.cues[i][2]
            size = min(w, h) * (.052 if self.portrait else .045)
            lines = text.splitlines()
            if self.portrait and len(text)>15 and len(lines)==1:
                j = min(range(5, len(text)-4), key=lambda k: (text[k-1] not in "，。！？、", abs(k-len(text)/2)))
                lines = [text[:j], text[j:]]
            c.drawRect(sk.Rect.MakeLTRB(0, h*.76, w, h), shade((0,h*.76), (0,h), [0x00180705,0x7f1f120e]))
            for j, msg in enumerate(lines):
                lettering(c, msg, w*.5, h*(.867 if self.portrait else .925) - size*1.34*(len(lines)-1-j),
                          size, w*(.85 if self.portrait else .88), self.spec.get("font", ""))
        fade = self.spec.get("fadeOut", .62)
        if fade and (self.total-1-frame) < fade*fps:
            c.drawPaint(ink("21170f", 1-ease((self.total-1-frame)/fps/fade)))
        if self.gpu and not self.surface.readPixels(self.info, self.pixels, w*4, 0, 0):
            raise RuntimeError("GPU readback failed. Use --cpu.")
        return self.pixels

    def save(self, target):
        self.surface.makeImageSnapshot().save(str(target), sk.kPNG)

    def preview(self, dest, mode):
        w, h = self.size
        frames = [s["_first"] + int((s["_frames"]-1)*u) for s in self.shots for u in (.26, .82)]
        cols = 6 if self.portrait else 3
        out = sk.Surface(cols*w, h*math.ceil(len(frames)/cols))
        out.getCanvas().clear(0xff1a221d)
        for i, f in enumerate(frames):
            self.paint(f)
            out.getCanvas().drawImage(self.surface.makeImageSnapshot().makeRasterImage(), i%cols*w, i//cols*h)
        out.makeImageSnapshot().save(str(dest / f"{mode}-board.jpg"), sk.kJPEG, 90)

    def movie(self, dest, mode, progress=None, fps=None):
        w, h = self.size
        fps = fps or self.fps
        frames = max(1, round(self.total * fps / self.fps))
        target = dest / f"{mode}.mp4"
        tmp = dest / f"{mode}.partial.mp4"
        pix = "bgra" if self.surface.imageInfo().colorType()==sk.kBGRA_8888_ColorType else "rgba"
        audio = "mix-tall.wav" if self.trail and self.spec["trail"].get("skipFx") else "mix.wav"
        args = [ffmpeg(), "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", pix,
                "-s", f"{w}x{h}", "-r", str(fps), "-i", "-", "-i", str(dest/audio),
                "-map", "0:v:0", "-map", "1:a:0", "-c:v", "libx264", "-preset", "veryfast",
                "-crf", "17", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k",
                "-movflags", "+faststart", str(tmp)]
        start = time.monotonic()
        with subprocess.Popen(args, stdin=subprocess.PIPE) as p:
            try:
                for frame in range(frames):
                    if progress:
                        progress(frame, frames)
                    pos = frame if fps == self.fps else min(self.total-1, frame*self.fps/fps)
                    p.stdin.write(memoryview(self.paint(pos)).cast("B"))
                    if not progress and frame % (5*fps) == 0:
                        print(f"{mode} {frame}/{frames}  {time.monotonic()-start:.1f}s", flush=True)
            finally:
                p.stdin.close()
        if p.returncode:
            raise RuntimeError(f"Encoding failed: {p.returncode}")
        tmp.replace(target)
        if self.scenes[0].get('title'):
            cover_proofs(target,w,h)
        print(target, flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("book", type=Path)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--short", type=int, help="Short side, a multiple of 18. Default 1080.")
    parser.add_argument("--mode", choices=["wide", "tall", "both"], default="both")
    parser.add_argument("--no-captions", action="store_true")
    parser.add_argument("--cpu", action="store_true", help="Skip optional hardware acceleration")
    task = parser.add_mutually_exclusive_group()
    task.add_argument("--preview", action="store_true")
    task.add_argument("--still", type=float, help="Seconds from start.")
    task.add_argument("--check", action="store_true")
    args = parser.parse_args()
    root = args.book.resolve().parent
    spec = json.loads(args.book.read_text(encoding="utf-8-sig"))
    output = args.out or root / ("checks" if args.preview or args.check or args.still is not None else "export")
    output.mkdir(parents=True, exist_ok=True)
    timeline = fps, total, _ = plan(spec, root)
    mix(spec, root, output, *timeline)
    if args.mode != "wide" and spec.get("trail", {}).get("skipFx"):
        mix(spec, root, output, *timeline, trail=True)
    for shot in spec["shots"]:
        print(f"{shot['_first']/fps:7.2f}s +{shot['_seconds']:.2f}s {shot.get('label','')}")
    gl, ctx = (None, None) if args.cpu else gpu_context()
    for mode in (["wide", "tall"] if args.mode == "both" else [args.mode]):
        short = args.short or (270 if args.preview or args.check else 1080)
        if short < 18 or short % 18:
            parser.error("--short must be a positive multiple of 18")
        size = (short*16//9, short)
        if mode == "tall":
            size = size[::-1]
        stage = Theatre(spec, root, timeline, size, not args.no_captions, ctx)
        print("Rendering on", "GPU" if stage.gpu else "CPU")
        if args.preview:
            stage.preview(output, mode)
        elif args.still is not None:
            frame = round(args.still*fps)
            if not 0 <= frame < total:
                parser.error("Still outside timeline")
            stage.paint(frame)
            stage.save(output / f"{mode}-{frame}.png")
        elif args.check:
            for shot in spec["shots"]:
                for f in (0, shot["_frames"]//2, shot["_frames"]-1):
                    stage.paint(shot["_first"] + f)
        else:
            stage.movie(output, mode)
        del stage
    if ctx:
        ctx.releaseResourcesAndAbandonContext()


if __name__ == "__main__":
    main()
