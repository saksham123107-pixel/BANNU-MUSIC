#!/usr/bin/env python3
"""Generate short, royalty-free instrumental loops for BANU MUSIC.

Pure stdlib: writes 22.05 kHz mono 16-bit WAV. Each file is a different
musical key/tempo/timbre so the player demo sounds distinct per genre.

Output: media/demo/demoNN.wav  (~18 s each, < 800 KB)
"""
import math, os, random, struct, wave

SR = 22050
DUR = 18.0
OUT = os.path.join(os.path.dirname(__file__), "..", "media", "demo")

SCALE_MAJOR = [0, 2, 4, 5, 7, 9, 11]
SCALE_MINOR = [0, 2, 3, 5, 7, 8, 10]

# (root midi, minor?, bpm, wave, mood)
TRACKS = [
    (57, True,  84, "saw",   "nightdrive"),
    (60, False, 100, "sine",  "sunrise"),
    (62, True,  92, "tri",    "monsoon"),
    (55, False, 110, "square", "arena"),
    (64, True,  76, "sine",   "lofi"),
    (59, False, 120, "saw",   "festival"),
    (65, True,  88, "tri",    "cinematic"),
    (52, False, 104, "square", "bounce"),
    (67, True,  80, "sine",   "haze"),
    (60, True,  116, "saw",   "club"),
    (58, False, 96, "tri",    "acoustic"),
    (63, True,  90, "sine",   "rainfall"),
]


def midi_hz(m):
    return 440.0 * (2 ** ((m - 69) / 12.0))


def osc(kind, phase):
    p = phase % 1.0
    if kind == "sine":
        return math.sin(2 * math.pi * p)
    if kind == "saw":
        return 2 * p - 1
    if kind == "square":
        return 1.0 if p < 0.5 else -1.0
    if kind == "tri":
        return 4 * abs(p - 0.5) - 1
    return math.sin(2 * math.pi * p)


def env(t, dur, a=0.01, d=0.15, s=0.6, r=0.12):
    if t < 0:
        return 0.0
    if t < a:
        return t / a
    if t < a + d:
        return 1 - (1 - s) * ((t - a) / d)
    if t < dur - r:
        return s
    if t < dur:
        return s * max(0.0, (dur - t) / r)
    return 0.0


def render(idx, root, minor, bpm, kind, mood):
    beat = 60.0 / bpm
    bar = beat * 4
    n = int(SR * DUR)
    buf = [0.0] * n
    rng = random.Random(idx * 7919)
    scale = SCALE_MINOR if minor else SCALE_MAJOR
    prog = [0, 5, 3, 4] if minor else [0, 4, 5, 3]

    # ---- pad + arpeggio + bass + percussion, all additive ----
    t = 0.0
    while t < DUR:
        b = int(t / bar)
        deg = prog[b % len(prog)]
        chord = [scale[(deg + k) % 7] + 12 * ((deg + k) // 7) for k in (0, 2, 4)]
        # pad (3 voices, soft)
        for v, off in enumerate(chord):
            f = midi_hz(root + off)
            seg = bar
            s0 = int(t * SR)
            for i in range(int(seg * SR)):
                if s0 + i >= n:
                    break
                tt = i / SR
                ph = f * tt + v * 0.13
                amp = 0.10 * env(tt, seg, a=0.08, d=0.4, s=0.8, r=0.5)
                buf[s0 + i] += amp * osc("sine" if kind == "saw" else kind, ph)
        # bass
        bf = midi_hz(root - 12 + chord[0])
        s0 = int(t * SR)
        for i in range(int(bar * SR)):
            if s0 + i >= n:
                break
            tt = i / SR
            buf[s0 + i] += 0.20 * env(tt, bar, a=0.005, d=0.2, s=0.4, r=0.2) * osc("tri", bf * tt)
        # arpeggio 16ths
        steps = 16
        step_len = bar / steps
        for k in range(steps):
            if rng.random() < 0.22:
                continue
            note = chord[k % len(chord)] + (12 if (k // 4) % 2 else 0)
            f = midi_hz(root + note + 12)
            st = t + k * step_len
            s0 = int(st * SR)
            ln = step_len * 0.9
            for i in range(int(ln * SR)):
                if s0 + i >= n:
                    break
                tt = i / SR
                a = 0.055 * env(tt, ln, a=0.004, d=0.08, s=0.35, r=0.05)
                buf[s0 + i] += a * osc(kind, f * tt)
        # kick + hat
        for k in range(4):
            st = t + k * beat
            s0 = int(st * SR)
            ln = 0.16
            for i in range(int(ln * SR)):
                if s0 + i >= n:
                    break
                tt = i / SR
                f = 120 * math.exp(-tt * 26) + 45
                buf[s0 + i] += 0.30 * math.exp(-tt * 18) * math.sin(2 * math.pi * f * tt)
            hs = int((st + beat / 2) * SR)
            for i in range(int(0.05 * SR)):
                if hs + i >= n:
                    break
                tt = i / SR
                buf[hs + i] += 0.06 * math.exp(-tt * 90) * (rng.random() * 2 - 1)
        t += bar

    # gentle limiter + fade
    peak = max(1e-6, max(abs(x) for x in buf))
    g = 0.86 / peak
    fade_n = int(0.6 * SR)
    out = []
    for i, x in enumerate(buf):
        v = x * g
        if i < fade_n:
            v *= i / fade_n
        if i > n - fade_n:
            v *= (n - i) / fade_n
        out.append(int(max(-1, min(1, v)) * 32767))
    return out


def main():
    os.makedirs(OUT, exist_ok=True)
    for idx, (root, minor, bpm, kind, mood) in enumerate(TRACKS, start=1):
        path = os.path.join(OUT, f"demo{idx:02d}.wav")
        samples = render(idx, root, minor, bpm, kind, mood)
        with wave.open(path, "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(2)
            w.setframerate(SR)
            w.writeframes(b"".join(struct.pack("<h", s) for s in samples))
        kb = os.path.getsize(path) / 1024
        print(f"{os.path.basename(path)}  {mood:11s} {bpm}bpm  {kb:6.0f} KB")


if __name__ == "__main__":
    main()
