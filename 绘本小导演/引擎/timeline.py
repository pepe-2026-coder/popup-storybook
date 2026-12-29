"""One measured timeline for both cameras. All times are seconds except normalized animation keys."""
from pathlib import Path
import math
import shutil
import subprocess
import wave

import numpy as np

SR = 48000


def ffmpeg():
    path = shutil.which("ffmpeg")
    if not path:
        import imageio_ffmpeg
        path = imageio_ffmpeg.get_ffmpeg_exe()
    return path


def decode(path, channels=2):
    if not path.is_file():
        raise FileNotFoundError(path)
    data = subprocess.check_output([ffmpeg(), "-v", "error", "-i", str(path), "-vn",
                                    "-ar", str(SR), "-ac", str(channels), "-f", "f32le", "-"])
    a = np.frombuffer(data, dtype="<f4").reshape(-1, channels).copy()
    if not a.size or not np.isfinite(a).all() or abs(a).max() < 0.0001:
        raise ValueError(f"Empty, corrupt or silent recording: {path}")
    return a


def gain(db):
    return 10 ** (db / 20)


def normalize(a, db):
    # Match active RMS. Count 50 ms windows, ignoring lead-ins and long silences.
    n = 2400
    power = np.mean(a ** 2, axis=1)
    windows = np.add.reduceat(power, np.arange(0, len(power), n)) / n
    rms = np.sqrt(windows[windows > windows.max() * .008].mean())
    return a * min(gain(db) / max(rms, 1e-6), .94 / abs(a).max())


def fade(a, head, tail):
    for b, t in ((a, head), (a[::-1], tail)):
        n = min(len(b), round(t * SR))
        if n:
            b[:n] *= np.linspace(0, 1, n, dtype=np.float32)[:, None]
    return a


def speech(root, line):
    path = root / line.get("file", "sound/" + line["id"] + ".wav")
    a = decode(path, 1)
    if line.get("trim", bool(line.get("local"))):
        active = np.flatnonzero(np.abs(a[:, 0]) > min(.00488, abs(a).max() * .035))
        a = a[max(0, active[0] - round(.06 * SR)):active[-1] + round(.14 * SR)]
    return fade(normalize(a, -18 + line.get("db", 0)), .005, .015)


def plan(book, root):
    fps = book.get("fps", 24)
    if type(fps) is not int or not 1 <= fps <= 120:
        raise ValueError("fps must be 1..120")
    cursor, ids, dialogue = 0, set(), []
    if not book["shots"]:
        raise ValueError("No shots")
    for shot in book["shots"]:
        shot["_first"] = cursor
        shot["_anchors"] = {}
        elapsed = 0
        for line in shot.get("lines", []):
            name = line["id"]
            if name in ids or not line.get("text"):
                raise ValueError(f"Duplicate id or missing caption: {name}")
            ids.add(name)
            start = line.get("at", elapsed + line.get("gap", .22))
            if start < elapsed - 1e-7:
                raise ValueError(f"Overlapping dialogue: {name}")
            if line.get("captionOnly") or ("end" in line and book.get("narration")):
                # Cue only: the continuous performance is mixed once, across shot boundaries.
                pcm = None
                end = line.get("end", 0)
                if "at" not in line or end <= start or "file" in line or line.get("local"):
                    raise ValueError(f"Expected a timed caption without a separate clip: {name}")
            else:
                pcm = speech(root, line)
                end = start + len(pcm) / SR
            shot["_anchors"][name] = start
            t = cursor / fps + start
            dialogue.append((t, cursor / fps + end, line, pcm))
            elapsed = end
        length = max(shot.get("duration", 0), elapsed + shot.get("tail", .4))
        if length <= 0:
            raise ValueError("Empty shot")
        shot["_frames"] = math.ceil(length * fps - 1e-8)
        shot["_seconds"] = shot["_frames"] / fps
        cursor += shot["_frames"]
    return fps, cursor, dialogue


def anchor(k, shot):
    if isinstance(k, str) and k.startswith("@"):
        name, _, offset = k[1:].partition(":")
        return shot["_anchors"][name] + float(offset or 0)
    return float(k) * shot["_seconds"]


def stamp(t):
    seconds, ms = divmod(round(t * 1000), 1000)
    minutes, s = divmod(seconds, 60)
    h, m = divmod(minutes, 60)
    return f"{h:02}:{m:02}:{s:02},{ms:03}"


def storyboard(book, dest, fps, dialogue):
    timings = {line["id"]: (a, b) for a, b, line, _ in dialogue}
    parts = ["# " + book.get("title", "分镜脚本")]
    for i, shot in enumerate(book["shots"], 1):
        start = shot["_first"] / fps
        end = start + shot["_seconds"]
        label = shot.get("label", f"镜头 {i}")
        parts.append(f"## {label}　{start:.2f} – {end:.2f} 秒")
        if shot.get("note"):
            parts.append(shot["note"])
        lines = []
        for line in shot.get("lines", []):
            a, b = timings[line["id"]]
            who = line.get("speaker", line.get("local", "旁白"))
            if line.get("captionOnly"):
                who += "（仅字幕）"
            lines.append(f"- {a:.2f} – {b:.2f} 秒　**{who}**　{line['text']}")
        if lines:
            parts.append("\n".join(lines))
    if book.get("trail"):
        parts.append("## 竖屏探险路线")
        for leg in book["trail"]["legs"]:
            at = book["shots"][leg["start"]-1]["_first"] / fps
            parts.append(f"- {at:.2f} 秒　" + leg.get("note", f"从第 {leg['start']} 镜出发"))
    (dest / "storyboard.md").write_text("\n\n".join(parts)+"\n", encoding="utf-8")


def mix(book, root, dest, fps, frames, dialogue, *, trail=False):
    if not trail:
        storyboard(book, dest, fps, dialogue)
    count = round(frames * SR / fps)
    mixdown = np.zeros((count, 2), np.float32)
    subs = []
    # A coarse 100 Hz envelope avoids a full-size buffer per dialogue line.
    time = np.arange(0, count, 480) / SR
    duck = np.zeros_like(time)
    narration = book.get("narration", [])
    intervals = []
    for item in ([narration] if isinstance(narration, dict) else narration):
        k = round(item.get("at", 0) * SR)
        source = decode(root / item["file"], 1)
        a = round(item.get("start", 0) * SR)
        b = round(item.get("stop", len(source) / SR) * SR)
        if not 0 <= a < b <= len(source) or k < 0 or k+b-a > count:
            raise ValueError(f"Narration outside source or movie: {item['file']}")
        track = normalize(source[a:b], -18 + item.get("db", 0))
        mixdown[k:k+len(track)] += fade(track, item.get("in", .025), item.get("out", .045))
        intervals.append((k / SR, (k+len(track)) / SR))
    if intervals and not dialogue:
        for a, b in intervals:
            duck = np.maximum(duck, np.interp(time, [a - .23, a, b, b + .46], [0, 1, 1, 0]))
    for i, (start, end, line, pcm) in enumerate(dialogue):
        k = round(start * SR)
        if pcm is not None:
            mixdown[k:k + len(pcm)] += pcm
        elif not line.get("captionOnly") and not any(a-.05 <= start and end <= b+.05 for a,b in intervals):
            raise ValueError(f"No narration covers cue: {line['id']}")
        if not line.get("captionOnly"):
            duck = np.maximum(duck, np.interp(time, [start - .23, start, end, end + .46], [0, 1, 1, 0]))
        subs.append(f"{i+1}\n{stamp(start)} --> {stamp(end)}\n{line['text']}\n\n")
    if not trail:
        (dest / "captions.srt").write_text("".join(subs), encoding="utf-8-sig")
    music = book.get("music", [])
    for item in ([music] if isinstance(music, dict) else music):
        k = round(item.get("at", 0) * SR)
        if not 0 <= k < count:
            raise ValueError("Music starts outside timeline")
        pcm = decode(root / item["file"])
        n = min(len(pcm), count - k)
        bed = fade(normalize(pcm[:n], item.get("db", -23)), item.get("in", .25), item.get("out", 1.1))
        envelope = np.interp((k + np.arange(n)) / SR, time, duck)
        mixdown[k:k+n] += bed * gain(-item.get("duck", 7) * envelope[:, None])
    for shot in book["shots"]:
        for fx in shot.get("fx", []):
            if trail and fx["file"] in book["trail"].get("skipFx", []):
                continue
            k = round((shot["_first"] / fps + anchor(fx.get("at", 0), shot)) * SR)
            if not 0 <= k < count:
                raise ValueError("Effect starts outside timeline")
            pcm = decode(root / fx["file"])
            n = min(len(pcm), count - k)
            mixdown[k:k+n] += fade(normalize(pcm[:n], fx.get("db", -29)), .005, .08)
    peak = abs(mixdown).max()
    mixdown *= min(1, .89 / max(peak, .001))
    filename = "mix-tall.wav" if trail else "mix.wav"
    with wave.open(str(dest / filename), "wb") as f:
        f.setparams((2, 2, SR, 0, "NONE", "NONE"))
        f.writeframes((mixdown * 32767).astype("<i2").tobytes())
    print(f"{frames} frames @ {fps} fps, {count / SR:.3f}s, {len(dialogue)} cues, peak {abs(mixdown).max():.3f}")
