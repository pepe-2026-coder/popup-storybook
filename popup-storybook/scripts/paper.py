"""Paper theatre primitives: hinge geometry, perspective projection and book stock."""
import math
from pathlib import Path
import random

import numpy as np
import skia as sk

from timeline import anchor

AA = sk.SamplingOptions(sk.FilterMode.kLinear)
PI = math.pi
sin, cos, rad = math.sin, math.cos, math.radians


def color(c):
    return 0xff000000 | int(c.lstrip("#"), 16)


def ink(c, opacity=1, pen=0):
    p = sk.Paint(Color=color(c), AntiAlias=True)
    p.setAlphaf(max(0, min(1, opacity)))
    if pen:
        p.setStyle(sk.Paint.kStroke_Style)
        p.setStrokeWidth(pen)
        p.setStrokeJoin(sk.Paint.kRound_Join)
        p.setStrokeCap(sk.Paint.kRound_Cap)
    return p


def shade(a, b, colors, stops=None):
    return sk.Paint(Shader=sk.GradientShader.MakeLinear([a, b], colors, stops), AntiAlias=True)


def poly(c, points, paint):
    path = sk.Path()
    path.addPoly(points, True)
    c.drawPath(path, paint)


def ease(v):
    u = min(1, max(0, v))
    return u * u * (3 - 2 * u)


def value(v, t, shot):
    if not isinstance(v, list):
        return v
    a, left = v[0]
    a = anchor(a, shot)
    for k, right in v[1:]:
        b = anchor(k, shot)
        if b <= a:
            raise ValueError(f"Animation keys out of order: {v}")
        if t <= b:
            return left + (right - left) * ease((t - a) / (b - a))
        a, left = b, right
    return left


def mapped(c, image, corners, opacity=1, tint=None):
    if opacity <= .001:
        return
    w, h = image.width(), image.height()
    transform = sk.Matrix()
    if not transform.setPolyToPoly([(0, 0), (w, 0), (w, h), (0, h)], corners):
        return
    c.save()
    c.concat(transform)
    paint = sk.Paint(AntiAlias=True)
    if tint is not None:
        paint.setColorFilter(sk.ColorFilters.Blend(color(tint), sk.BlendMode.kSrcIn))
    paint.setAlphaf(min(1, opacity))
    c.drawImage(image, 0, 0, AA, paint)
    c.restore()


def asset(root, spec, trim=True):
    if isinstance(spec, str):
        spec = {"file": spec}
    path = root / spec["file"]
    data = sk.Data.MakeWithCopy(path.read_bytes())
    image = sk.Image.MakeFromEncoded(data)
    if not image:
        raise ValueError(f"Cannot decode {path}")
    if "rect" in spec:
        rect = sk.IRect.MakeLTRB(*spec["rect"])
        if not image.bounds().contains(rect):
            raise ValueError(f"Invalid region on {path}")
        image = image.makeSubset(rect)
    if trim:
        alpha = image.toarray(colorType=sk.kRGBA_8888_ColorType)[:, :, 3]
        ys, xs = np.nonzero(alpha > 96)
        if len(xs) == 0:
            raise ValueError(f"No visible pixels on {path}")
        if np.mean(alpha < 16) < .01:
            print(f"Warning: no transparent margin on {path.name}")
        rect = sk.IRect.MakeLTRB(max(0, int(xs.min())-2), max(0, int(ys.min())-2),
                                 min(image.width(), int(xs.max())+3), min(image.height(), int(ys.max())+3))
        image = image.makeSubset(rect)
    return image.makeRasterImage()


def stock(palette, verso=False):
    # Print a deterministic meadow, deckle border, crease and gilt fillets on a single spread.
    w, h = 2048, 1120
    s = sk.Surface(w, h)
    c = s.getCanvas()
    c.clear(color("f9e9bf"))
    rnd = random.Random(32)
    if not verso:
        c.save()
        c.clipRRect(sk.RRect.MakeRectXY(sk.Rect.MakeLTRB(29, 27, w-29, h-44), 28, 28), True)
        c.drawPaint(shade((0, 0), (0, h), [color(x) for x in palette]))
        for _ in range(190):
            x, y = rnd.uniform(0, w), rnd.uniform(0, h)
            c.drawOval(sk.Rect.MakeXYWH(x-150, y-30, rnd.uniform(60, 365), rnd.uniform(12, 60)),
                       ink(rnd.choice(["fff4bb", "364e31"]), .045))
        path = sk.Path()
        path.moveTo(1480, -5)
        path.cubicTo(1600, 255, 800, 396, 1220, 636)
        path.cubicTo(1430, 780, 1600, 845, 1340, 1160)
        path.lineTo(1070, 1160)
        path.cubicTo(1580, 722, 868, 750, 946, 458)
        path.cubicTo(978, 227, 1510, 190, 1434, -5)
        path.close()
        c.drawPath(path, ink("f3d497", .83))
        c.drawPath(path, ink("fff5bb", .85, 4))
        for _ in range(760):
            x, y = rnd.uniform(34, w-32), rnd.uniform(24, h-48)
            p = ink(rnd.choice(["283e29", "fbef94", "ffebc1"]), .35, rnd.uniform(1, 3.7))
            c.drawLine(x, y, x + rnd.uniform(-10, 12), y-rnd.uniform(3, 19), p)
            if rnd.random() < .18:
                c.drawCircle(x, y, rnd.uniform(2, 6), ink(rnd.choice(["fff4bd", "f39343", "fffdf3"]), .75))
        c.restore()
        c.drawRect(sk.Rect.MakeLTRB(w/2-76, 0, w/2+76, h),
                   shade((w/2-76, 0), (w/2+76, 0), [0x00482b10, 0x3b482b10, 0x88482b10,
                        0x36ffe8bb, 0x00ffe8bb], [0, .42, .497, .54, 1]))
    else:
        for y in range(0, h, 94):
            for x in range(0, w, 94):
                xx = x + (y//94 % 2)*47
                poly(c, [(xx-9, y), (xx, y-18), (xx+9, y), (xx, y+18)], ink("c99548", .38))
                c.drawCircle(xx+22, y, 3, ink("af6a34", .34))
    for d in [10, 17]:
        c.drawRoundRect(sk.Rect.MakeLTRB(d, d, w-d, h-d), 23, 23, ink("ac702d", .87, 2))
    a = s.makeImageSnapshot().toarray(colorType=sk.kRGBA_8888_ColorType)
    grain = np.random.default_rng(42).normal(0, 6, (h, w, 1)).astype(np.int16)
    a[:, :, :3] = np.clip(a[:, :, :3] + grain, 0, 255)
    return sk.Image.fromarray(a, colorType=sk.kRGBA_8888_ColorType)


class Lens:
    def __init__(self, size, settings, t, shot):
        self.w, self.h = size
        def get(key, default):
            return value(settings.get(key, default), t, shot)
        self.x, self.y, self.z = get("x", 0), get("y", 1.32), get("z", 0)
        self.d = get("distance", 13)
        self.span = get("span", 6.65)
        self.f = self.d * self.h / self.span
        self.angle, self.pitch = rad(get("angle", 0)), rad(get("pitch", 19))
        self.ca, self.sa = cos(self.angle), sin(self.angle)
        self.cp, self.sp = cos(self.pitch), sin(self.pitch)

    def point(self, x, y, z):
        x, y, z = x-self.x, y-self.y, z-self.z
        lateral = x*self.ca - z*self.sa
        depth = z*self.ca + x*self.sa
        scale = self.f / max(.1, self.d - depth*self.cp - y*self.sp)
        return (self.w/2 + scale*lateral, self.h/2 - scale*(y*self.cp - depth*self.sp))

    def plane(self, y=0, x=5.28, z=2.85):
        return [self.point(i*x, y, j*z) for i, j in [(-1,-1), (1,-1), (1,1), (-1,1)]]


def book(c, lens, page):
    project = lens.point
    # A cloth case and individual leaves remain visible from the front and side.
    for y, w, d, fill in [(-.28, 5.44, 3.01, "502524"), (-.22, 5.44, 3.01, "a3462c"),
                          (-.20, 5.40, 2.97, "d49646"), (-.18, 5.4, 2.97, "7f3525")]:
        poly(c, lens.plane(y, w, d), ink(fill))
    for i in range(9):
        poly(c, lens.plane(-.17 + i*.02, 5.278 + sin(i*9)*.018, 2.85+cos(i*5)*.016),
             ink(["aa7941", "e0b36f", "ffedbf"][i % 3]))
    mapped(c, page, lens.plane())
    pts = [project(x, y, z) for x, y, z in [(-.14, -.015, 2.85), (.14, -.015, 2.85),
           (.19, -.38, 3.20), (.045, -.31, 3.13), (-.11, -.4, 3.21)]]
    poly(c, pts, ink("b33b24"))
    c.drawLine(pts[0], pts[-1], ink("fda455", 1, lens.h/860))


class Card:
    def __init__(self, spec, images, shot, t, opened):
        def get(key, default):
            return value(spec.get(key, default), t, shot)
        self.alpha = get("opacity", 1)
        self.image = images[spec["asset"]]
        self.x = get("x", 0)
        self.y = get("y", 0)
        self.z = get("z", 0)
        self.h = get("h", 2)
        self.w = self.h * self.image.width()/self.image.height()
        self.flip = spec.get("flip", False)
        self.shadow = spec.get("shadow", .85)
        self.angle = rad(get("angle", 0))
        self.lean = rad(get("lean", 0))
        self.rise = rad(get("hinge", 90) * opened)
        self.depth = spec.get("order", self.z)
        # Rigid pivot at the foot. A hop moves the whole assembly.
        if "hop" in spec:
            start, end, steps, height = spec["hop"]
            a, b = anchor(start, shot), anchor(end, shot)
            if a < t < b:
                phase = (t-a)/(b-a)*steps
                u = phase % 1
                self.y += 4*height*u*(1-u)
                self.lean += rad(3.5)*sin(PI*phase)

    def vertices(self):
        for i, j in [(-.5, 1), (.5, 1), (.5, 0), (-.5, 0)]:
            u = self.w * (-i if self.flip else i)
            v = self.h * j
            x, v = u*cos(self.lean) + v*sin(self.lean), v*cos(self.lean) - u*sin(self.lean)
            z = -v*cos(self.rise)
            yield (self.x + x*cos(self.angle)+z*sin(self.angle), self.y + v*sin(self.rise),
                   self.z + z*cos(self.angle)-x*sin(self.angle))

    def ground(self, c, lens):
        if self.alpha < .002 or not self.shadow:
            return
        strength = self.shadow*self.alpha
        pts = [lens.point(x+.34*y, .002, z-.44*y) for x, y, z in self.vertices()]
        mapped(c, self.image, pts, strength*.24, "48311e")
        x, y = lens.point(self.x, .002, self.z)
        r = abs(lens.point(self.x+self.w*.48, 0, self.z)[0] - x)
        c.save()
        c.translate(x, y)
        c.scale(max(r, 1), max(lens.h*.008, r*.12))
        g = sk.GradientShader.MakeRadial((0, 0), 1, [0x90442713, 0x00442713])
        p = sk.Paint(Shader=g)
        p.setAlphaf(min(1, strength / (1+4*max(0, self.y))))
        c.drawCircle(0, 0, 1, p)
        c.restore()

    def draw(self, c, lens):
        if self.alpha < .002:
            return
        pts = [lens.point(*p) for p in self.vertices()]
        d = lens.h / 430
        mapped(c, self.image, [(x+d, y+d*1.45) for x, y in pts], self.alpha*.88, "874e29")
        mapped(c, self.image, [(x-d*.46, y-d*.7) for x, y in pts], self.alpha, "fff1c2")
        mapped(c, self.image, pts, self.alpha)


def turn(c, lens, verso, u):
    # A segmented cylindrical bend turns around the spine; front and back share the same mesh.
    n = 32
    points = []
    for i in range(n+1):
        q = i / n
        angle = PI*ease(u) + .32*sin(PI*u)*(1-q)
        x, y = 5.3*q*cos(angle), 5.3*q*sin(angle)
        points.append((lens.point(x, y, -2.85), lens.point(x, y, 2.85)))
    for i in range(n):
        a, b = points[i], points[i+1]
        x0, x1 = int(verso.width()*i/n), int(verso.width()*(i+1)/n)
        strip = verso.makeSubset(sk.IRect.MakeLTRB(x0, 0, x1, verso.height()))
        quad = [a[0], b[0], b[1], a[1]]
        mapped(c, strip, quad)
        poly(c, quad, ink("6a381c", .25*sin(PI*u)*(1-i/n)))
