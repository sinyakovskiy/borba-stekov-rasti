#!/usr/bin/env python3
"""Генерация мягких звуков операций «Дела» (WAV, 44.1 kHz, mono, 16-bit).
Только вспомогательный скрипт: результат лежит в sounds/ и вшит в приложение."""
import math, struct, wave, os

SR = 44100

def render(notes, duration_ms, peak, tau=0.055):
    n = int(SR * duration_ms / 1000)
    out = [0.0] * n
    for (start_ms, dur_ms, f0, f1, amp) in notes:
        s = int(SR * start_ms / 1000)
        m = int(SR * dur_ms / 1000)
        ph = 0.0
        for i in range(m):
            if s + i >= n: break
            t = i / SR
            u = i / max(1, m - 1)
            f = f0 + (f1 - f0) * u
            ph += 2 * math.pi * f / SR
            attack = min(1.0, t / 0.006)
            env = attack * math.exp(-t / tau)
            rel = min(1.0, (m - i) / (0.018 * SR))
            out[s + i] += amp * env * rel * math.sin(ph)
    # общий хвостовой фейд 4 мс до точного нуля, чтобы не было щелчка
    tail = int(SR * 0.004)
    for i in range(min(tail, n)):
        out[n - 1 - i] *= i / tail
    mx = max(1e-9, max(abs(x) for x in out))
    gain = peak / mx
    frames = bytearray()
    for x in out:
        v = int(max(-1.0, min(1.0, x * gain)) * 32767)
        frames += struct.pack('<h', v)
    return frames, n

SOUNDS = {
    'add':        ([(0, 140, 523.25, 523.25, 0.55), (42, 130, 783.99, 783.99, 0.38), (0, 140, 261.63, 261.63, 0.10)], 170, 0.24, 0.050),
    'complete':   ([(0, 200, 659.25, 659.25, 0.50), (68, 190, 987.77, 987.77, 0.42), (68, 190, 493.88, 493.88, 0.10)], 230, 0.25, 0.060),
    'reactivate': ([(0, 160, 392.00, 392.00, 0.50), (52, 150, 523.25, 523.25, 0.40), (0, 160, 196.00, 196.00, 0.08)], 185, 0.22, 0.050),
    'delete':     ([(0, 140, 233.08, 155.56, 0.60), (0, 140, 116.54, 87.31, 0.25)], 150, 0.20, 0.040),
}

os.makedirs('sounds', exist_ok=True)
for name, (notes, dur, peak, tau) in SOUNDS.items():
    frames, n = render(notes, dur, peak, tau)
    path = f'sounds/{name}.wav'
    with wave.open(path, 'wb') as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(SR)
        w.writeframes(bytes(frames))
    vals = struct.unpack('<%dh' % n, frames)
    print(f'{name}: {dur} ms, peak={max(abs(v) for v in vals)/32767:.3f}, end={vals[-1]}, {os.path.getsize(path)} bytes')
