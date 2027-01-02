"""Measure the Windows default render endpoint during an isolated playback run.

Only per-packet levels and known test-tone strengths are written. No audio is
saved. Other applications share the endpoint, so measurements can be confounded.
Requires NumPy and Windows WASAPI.
"""
import argparse
import ctypes as c
import json
import os
from pathlib import Path
import time
import uuid

import numpy as np

P = c.c_void_p
U32 = c.c_uint32
HRESULT = c.c_long


class Guid(c.Structure):
    _fields_ = [('a', U32), ('b', c.c_uint16), ('d', c.c_uint16), ('tail', c.c_ubyte * 8)]

    @classmethod
    def parse(cls, value):
        return cls.from_buffer_copy(uuid.UUID(value).bytes_le)


class WaveFormat(c.Structure):
    _pack_ = 1
    _fields_ = [('tag', c.c_uint16), ('channels', c.c_uint16), ('rate', U32),
                ('bytes_per_second', U32), ('align', c.c_uint16), ('bits', c.c_uint16), ('extra', c.c_uint16)]


def method(obj, index, result, *args):
    table = c.cast(obj, c.POINTER(c.POINTER(P))).contents
    return c.WINFUNCTYPE(result, P, *args)(table[index])


def check(hr):
    if hr < 0:
        raise OSError(f'WASAPI HRESULT 0x{hr & 0xffffffff:08x}')


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--output', type=Path, required=True)
    p.add_argument('--seconds', type=float, required=True)
    p.add_argument('--ready-file', type=Path)
    p.add_argument('--stop-file', type=Path)
    p.add_argument('--tones', type=float, nargs='+', default=[330, 550, 770])
    a = p.parse_args()
    if os.name != 'nt' or a.seconds <= 0:
        p.error('requires Windows and a positive duration')
    ole = c.OleDLL('ole32')
    ole.CoInitializeEx.argtypes = [P, U32]
    ole.CoCreateInstance.argtypes = [c.POINTER(Guid), P, U32, c.POINTER(Guid), c.POINTER(P)]
    ole.CoTaskMemFree.argtypes = [P]
    check(ole.CoInitializeEx(None, 0))
    enum, device, client, capture, fmt = P(), P(), P(), P(), P()
    started = False
    try:
        cls = Guid.parse('bcde0395-e52f-467c-8e3d-c4579291692e')
        iid = Guid.parse('a95664d2-9614-4f35-a746-de8db63617e6')
        check(ole.CoCreateInstance(c.byref(cls), None, 1, c.byref(iid), c.byref(enum)))
        check(method(enum, 4, HRESULT, c.c_int, c.c_int, c.POINTER(P))(enum, 0, 0, c.byref(device)))
        iid = Guid.parse('1cb9ad4c-dbfa-4c32-b178-c2f568a703b2')
        check(method(device, 3, HRESULT, c.POINTER(Guid), U32, P, c.POINTER(P))(
            device, c.byref(iid), 1, None, c.byref(client)))
        check(method(client, 8, HRESULT, c.POINTER(P))(client, c.byref(fmt)))
        f = c.cast(fmt, c.POINTER(WaveFormat)).contents
        tag = f.tag
        if tag == 0xfffe and f.extra >= 22:
            subformat = c.cast(fmt.value + 24, c.POINTER(Guid)).contents
            tag = subformat.a
        if (tag, f.bits) not in ((3, 32), (1, 16), (1, 32)):
            raise ValueError(f'Unsupported endpoint format {tag}, {f.bits} bits')
        rate, channels, align, bits = f.rate, f.channels, f.align, f.bits
        check(method(client, 3, HRESULT, c.c_int, U32, c.c_int64, c.c_int64, P, P)(
            client, 0, 0x20000, 1_000_000, 0, fmt, None))
        iid = Guid.parse('c8adbd64-e71e-48a0-a4de-185c395cd317')
        check(method(client, 14, HRESULT, c.POINTER(Guid), c.POINTER(P))(client, c.byref(iid), c.byref(capture)))
        check(method(client, 10, HRESULT)(client))
        started = True
        a.output.parent.mkdir(parents=True, exist_ok=True)
        began = time.monotonic()
        with a.output.open('w', encoding='utf-8') as out:
            out.write(json.dumps(dict(event='start', rate=rate, channels=channels, bits=bits)) + '\n')
            out.flush()
            if a.ready_file: a.ready_file.touch()
            while time.monotonic() - began < a.seconds and not (a.stop_file and a.stop_file.exists()):
                count = U32()
                check(method(capture, 5, HRESULT, c.POINTER(U32))(capture, c.byref(count)))
                if not count.value:
                    time.sleep(0.005)
                    continue
                data, frames, flags = P(), U32(), U32()
                device_position, qpc = c.c_uint64(), c.c_uint64()
                check(method(capture, 3, HRESULT, c.POINTER(P), c.POINTER(U32), c.POINTER(U32), P, P)(
                    capture, c.byref(data), c.byref(frames), c.byref(flags),
                    c.byref(device_position), c.byref(qpc)))
                try:
                    if flags.value & 2 or not data.value:
                        mono = np.zeros(frames.value, dtype=np.float32)
                    else:
                        raw = c.string_at(data, frames.value * align)
                        dtype = np.float32 if tag == 3 else (np.int16 if bits == 16 else np.int32)
                        samples = np.frombuffer(raw, dtype=dtype).reshape(-1, channels).astype(np.float32)
                        if tag == 1:
                            samples /= float(2 ** (bits - 1))
                        mono = samples.mean(axis=1)
                    t = np.arange(len(mono), dtype=np.float64) / rate
                    tones = {str(hz): float(abs(np.dot(mono, np.exp(-2j * np.pi * hz * t))) / max(1, len(mono)))
                             for hz in a.tones}
                    out.write(json.dumps(dict(event='packet', elapsed_ms=round((time.monotonic()-began)*1000, 2),
                        unix_ns=time.time_ns(), device_position_frames=device_position.value,
                        qpc_100ns=qpc.value, timestamp_error=bool(flags.value & 4),
                        frames=frames.value, discontinuity=bool(flags.value & 1),
                        silent=bool(flags.value & 2), rms=float(np.sqrt(np.mean(mono * mono))) if len(mono) else 0,
                        tone_strength=tones)) + '\n')
                finally:
                    check(method(capture, 4, HRESULT, U32)(capture, frames.value))
    finally:
        if started: method(client, 11, HRESULT)(client)
        if fmt.value: ole.CoTaskMemFree(fmt)
        for obj in (capture, client, device, enum):
            if obj.value: method(obj, 2, U32)(obj)
        ole.CoUninitialize()


if __name__ == '__main__':
    main()
