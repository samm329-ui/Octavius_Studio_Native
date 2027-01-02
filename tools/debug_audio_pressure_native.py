"""Capture native x64 exception stacks from an owned Windows stress process.

Uses the Windows debugging API and DbgHelp. No debugger installation is needed.
The job limit applies to the child and its descendants, not this controller.
Symbols are loaded locally from the executable and module directories.
"""
import argparse
import ctypes as c
from ctypes import wintypes as w
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

from run_memory_pressure_qualification import ExtendedLimit

U64 = c.c_uint64
PTR = c.c_void_p
DWORD = w.DWORD


class ExceptionRecord(c.Structure):
    _fields_ = [('code', DWORD), ('flags', DWORD), ('record', PTR), ('address', PTR),
                ('count', DWORD), ('info', c.c_size_t * 15)]


class ExceptionInfo(c.Structure):
    _fields_ = [('record', ExceptionRecord), ('first_chance', DWORD)]


class CreateInfo(c.Structure):
    _fields_ = [('file', w.HANDLE), ('process', w.HANDLE), ('thread', w.HANDLE),
                ('base', PTR), ('debug_offset', DWORD), ('debug_size', DWORD),
                ('tls', PTR), ('start', PTR), ('image_name', PTR), ('unicode', w.WORD)]


class LoadInfo(c.Structure):
    _fields_ = [('file', w.HANDLE), ('base', PTR), ('debug_offset', DWORD),
                ('debug_size', DWORD), ('image_name', PTR), ('unicode', w.WORD)]


class EventData(c.Union):
    _fields_ = [('exception', ExceptionInfo), ('create', CreateInfo), ('load', LoadInfo),
                ('exit_code', DWORD), ('padding', c.c_byte * 160)]


class DebugEvent(c.Structure):
    _fields_ = [('code', DWORD), ('pid', DWORD), ('tid', DWORD), ('data', EventData)]


class StartupInfo(c.Structure):
    _fields_ = [('cb', DWORD), ('reserved', w.LPWSTR), ('desktop', w.LPWSTR), ('title', w.LPWSTR),
                ('x', DWORD), ('y', DWORD), ('xsize', DWORD), ('ysize', DWORD),
                ('xchars', DWORD), ('ychars', DWORD), ('fill', DWORD), ('flags', DWORD),
                ('show', w.WORD), ('reserved_size', w.WORD), ('reserved_ptr', PTR),
                ('stdin', w.HANDLE), ('stdout', w.HANDLE), ('stderr', w.HANDLE)]


class ProcessInfo(c.Structure):
    _fields_ = [('process', w.HANDLE), ('thread', w.HANDLE), ('pid', DWORD), ('tid', DWORD)]


class Address(c.Structure):
    _fields_ = [('offset', U64), ('segment', w.WORD), ('mode', DWORD)]


class StackFrame(c.Structure):
    # Oversized trailing storage accommodates KDHELP64 across SDK versions.
    _fields_ = [('pc', Address), ('return_address', Address), ('frame', Address),
                ('stack', Address), ('backing', Address), ('function', PTR),
                ('params', U64 * 4), ('far', w.BOOL), ('virtual', w.BOOL),
                ('reserved', U64 * 3), ('help', c.c_byte * 256)]


class SymbolInfo(c.Structure):
    _fields_ = [('size_struct', DWORD), ('type_index', DWORD), ('reserved', U64 * 2),
                ('index', DWORD), ('size', DWORD), ('mod_base', U64), ('flags', DWORD),
                ('value', U64), ('address', U64), ('register', DWORD), ('scope', DWORD),
                ('tag', DWORD), ('name_len', DWORD), ('max_name_len', DWORD), ('name', c.c_char * 1)]


def bind(dll, name, result, args):
    fn = getattr(dll, name)
    fn.restype, fn.argtypes = result, args
    return fn


def image_size(path):
    try:
        with open(path, 'rb') as f:
            f.seek(0x3c)
            pe = int.from_bytes(f.read(4), 'little')
            f.seek(pe + 24 + 56)
            return int.from_bytes(f.read(4), 'little')
    except OSError:
        return 0


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--exe', type=Path, required=True)
    p.add_argument('--runtime', type=Path, required=True)
    p.add_argument('--registry', type=Path, required=True)
    p.add_argument('--sources', nargs='+', type=Path, required=True)
    p.add_argument('--output', type=Path, required=True)
    p.add_argument('--limit-mib', type=int, default=64)
    p.add_argument('--timeout', type=float, default=60)
    a = p.parse_args()
    if os.name != 'nt' or c.sizeof(PTR) != 8 or a.limit_mib <= 0:
        p.error('requires x64 Windows and a positive memory limit')
    if not all(x.is_file() for x in [a.exe, a.registry, *a.sources]) or not a.runtime.is_dir():
        p.error('missing input')
    a.output.mkdir(parents=True, exist_ok=True)
    k = c.WinDLL('kernel32', use_last_error=True)
    d = c.WinDLL('dbghelp', use_last_error=True)
    H = w.HANDLE
    close = bind(k, 'CloseHandle', w.BOOL, [H])
    std_handle = bind(k, 'GetStdHandle', H, [DWORD])
    create_job = bind(k, 'CreateJobObjectW', H, [PTR, w.LPCWSTR])
    set_job = bind(k, 'SetInformationJobObject', w.BOOL, [H, c.c_int, PTR, DWORD])
    assign = bind(k, 'AssignProcessToJobObject', w.BOOL, [H, H])
    create = bind(k, 'CreateProcessW', w.BOOL, [w.LPCWSTR, w.LPWSTR, PTR, PTR, w.BOOL,
                  DWORD, PTR, w.LPCWSTR, c.POINTER(StartupInfo), c.POINTER(ProcessInfo)])
    resume = bind(k, 'ResumeThread', DWORD, [H])
    wait = bind(k, 'WaitForDebugEvent', w.BOOL, [c.POINTER(DebugEvent), DWORD])
    cont = bind(k, 'ContinueDebugEvent', w.BOOL, [DWORD, DWORD, DWORD])
    terminate = bind(k, 'TerminateProcess', w.BOOL, [H, w.UINT])
    open_thread = bind(k, 'OpenThread', H, [DWORD, w.BOOL, DWORD])
    context = bind(k, 'GetThreadContext', w.BOOL, [H, PTR])
    read_memory = bind(k, 'ReadProcessMemory', w.BOOL, [H, PTR, PTR, c.c_size_t, c.POINTER(c.c_size_t)])
    file_name = bind(k, 'GetFinalPathNameByHandleW', DWORD, [H, w.LPWSTR, DWORD, DWORD])
    sym_init = bind(d, 'SymInitializeW', w.BOOL, [H, w.LPCWSTR, w.BOOL])
    sym_load = bind(d, 'SymLoadModuleExW', U64, [H, H, w.LPCWSTR, w.LPCWSTR, U64, DWORD, PTR, DWORD])
    sym_from = bind(d, 'SymFromAddr', w.BOOL, [H, U64, c.POINTER(U64), PTR])
    walk = bind(d, 'StackWalk64', w.BOOL, [DWORD, H, H, PTR, PTR, PTR, PTR, PTR, PTR])
    sym_clean = bind(d, 'SymCleanup', w.BOOL, [H])
    modules, captures = {}, []
    result = {'limit_mib': a.limit_mib, 'captures': captures, 'exit_code': None, 'timed_out': False}
    job = create_job(None, None)
    if not job:
        raise c.WinError(c.get_last_error())
    pi = ProcessInfo()
    initialized = False
    old_env = os.environ.copy()

    def module(base, handle=None, fallback=None):
        path = fallback
        if handle:
            buf = c.create_unicode_buffer(32768)
            n = file_name(handle, buf, len(buf), 0)
            if 0 < n < len(buf):
                path = buf.value.removeprefix('\\\\?\\')
            close(handle)
        if base and path:
            modules[int(base)] = (path, image_size(path))

    def capture(tid, address, chance):
        nonlocal initialized
        if not initialized:
            initialized = bool(sym_init(pi.process, str(a.exe.resolve().parent), False))
            if initialized:
                for base, (path, size) in modules.items():
                    sym_load(pi.process, None, path, None, base, size, None, 0)
        thread = open_thread(0x48, False, tid)
        frames = []
        try:
            if not thread:
                return {'thread': tid, 'error': 'OpenThread failed'}
            storage = c.create_string_buffer(1232 + 16)
            aligned = (c.addressof(storage) + 15) & ~15
            c.c_uint32.from_address(aligned + 48).value = 0x10001f
            if not context(thread, aligned):
                return {'thread': tid, 'error': f'GetThreadContext: {c.get_last_error()}'}
            frame = StackFrame()
            for field in (frame.pc, frame.return_address, frame.frame, frame.stack, frame.backing):
                field.mode = 3
            for field, offset in ((frame.pc, 248), (frame.stack, 152), (frame.frame, 160)):
                field.offset = c.c_uint64.from_address(aligned + offset).value
                field.mode = 3
            seen = set()
            def add(pc):
                match = next(((base, path) for base, (path, size) in modules.items()
                              if base <= pc < base + size), None)
                row = {'address': hex(pc)}
                if match:
                    row.update(module=match[1], rva=hex(pc - match[0]))
                if initialized:
                    buf = c.create_string_buffer(2048)
                    info = c.cast(buf, c.POINTER(SymbolInfo)).contents
                    info.size_struct, info.max_name_len = c.sizeof(SymbolInfo), 1024
                    displacement = U64()
                    if sym_from(pi.process, pc, c.byref(displacement), buf):
                        name = c.string_at(c.addressof(info) + SymbolInfo.name.offset, info.name_len)
                        row.update(symbol=name.decode('utf-8', 'replace'), displacement=hex(displacement.value))
                frames.append(row)
            walk_error = None
            repeats = 0
            for _ in range(96):
                pc = frame.pc.offset
                if not pc:
                    break
                key = (pc, frame.stack.offset)
                if key in seen:
                    # The first StackWalk64 call can return the seed frame.
                    repeats += 1
                    if repeats > 1:
                        break
                else:
                    repeats = 0
                    seen.add(key)
                    add(pc)
                if not walk(0x8664, pi.process, thread, c.byref(frame), aligned, None,
                            c.cast(d.SymFunctionTableAccess64, PTR), c.cast(d.SymGetModuleBase64, PTR), None):
                    walk_error = c.get_last_error()
                    break
            # Preserve candidate return addresses when Windows cannot unwind a
            # frame. These are explicitly unverified stack words, not a call stack.
            candidates = []
            if len(frames) < 3:
                rsp = c.c_uint64.from_address(aligned + 152).value
                for offset in range(0, 64 * 1024, 4096):
                    block, size = c.create_string_buffer(4096), c.c_size_t()
                    if not read_memory(pi.process, rsp + offset, block, 4096, c.byref(size)):
                        break
                    for pos in range(0, size.value - 7, 8):
                        pc = int.from_bytes(block.raw[pos:pos + 8], 'little')
                        if any(base <= pc < base + length for base, (_, length) in modules.items()):
                            add(pc)
                            row = frames.pop()
                            row['stack_offset'] = hex(offset + pos)
                            candidates.append(row)
                            if len(candidates) >= 96:
                                break
                    if len(candidates) >= 96:
                        break
            return {'thread': tid, 'exception_address': hex(address or 0), 'first_chance': bool(chance),
                    'symbols_initialized': initialized, 'frames': frames,
                    'walk_error': walk_error, 'unverified_stack_words': candidates}
        finally:
            if thread:
                close(thread)

    try:
        limits = ExtendedLimit()
        limits.BasicLimitInformation.LimitFlags = 0x200 | 0x2000
        limits.JobMemoryLimit = a.limit_mib * 1024**2
        if not set_job(job, 9, c.byref(limits), c.sizeof(limits)):
            raise c.WinError(c.get_last_error())
        with tempfile.TemporaryDirectory(prefix='octavius-debug-') as td:
            temp = Path(td)
            shutil.copy2(a.registry, temp / 'registry.bin')
            os.environ.update(PATH=str(a.runtime.resolve() / 'bin') + os.pathsep + old_env.get('PATH', ''),
                GST_PLUGIN_PATH=str(a.runtime.resolve() / 'lib/gstreamer-1.0'),
                GST_PLUGIN_PATH_1_0=str(a.runtime.resolve() / 'lib/gstreamer-1.0'),
                GST_PLUGIN_SYSTEM_PATH='', GST_PLUGIN_SYSTEM_PATH_1_0='',
                GST_PLUGIN_SCANNER_1_0=str(a.runtime.resolve() / 'libexec/gstreamer-1.0/gst-plugin-scanner.exe'),
                GST_REGISTRY=str(temp / 'registry.bin'), OCTAVIUS_LIVE_AUDIO_READER='gstreamer',
                OCTAVIUS_STRESS_SOURCES=json.dumps([str(s.resolve()) for s in a.sources]))
            for name in ('OCTAVIUS_AUDIO_DIAGNOSTICS', 'OCTAVIUS_GST_AUDIO_DIAGNOSTICS'):
                os.environ.pop(name, None)
            import msvcrt
            with (a.output / 'child.log').open('wb') as log:
                handle = msvcrt.get_osfhandle(log.fileno())
                os.set_handle_inheritable(handle, True)
                si = StartupInfo()
                si.cb, si.flags = c.sizeof(si), 0x100
                si.stdin, si.stdout, si.stderr = std_handle(0xfffffff6), handle, handle
                command = c.create_unicode_buffer(subprocess.list2cmdline([str(a.exe.resolve()), '10', '4']))
                if not create(str(a.exe.resolve()), command, None, None, True, 2 | 4 | 0x400,
                              None, None, c.byref(si), c.byref(pi)):
                    raise c.WinError(c.get_last_error())
                if not assign(job, pi.process):
                    terminate(pi.process, 1)
                    raise c.WinError(c.get_last_error())
                if resume(pi.thread) == 0xffffffff:
                    raise c.WinError(c.get_last_error())
                deadline = time.monotonic() + a.timeout
                event = DebugEvent()
                while time.monotonic() < deadline:
                    if not wait(c.byref(event), 100):
                        if c.get_last_error() == 121:  # ERROR_SEM_TIMEOUT
                            continue
                        raise c.WinError(c.get_last_error())
                    status = 0x10002  # DBG_CONTINUE
                    if event.code == 3:  # CREATE_PROCESS_DEBUG_EVENT
                        module(event.data.create.base, event.data.create.file, str(a.exe.resolve()))
                    elif event.code == 6:  # LOAD_DLL_DEBUG_EVENT
                        module(event.data.load.base, event.data.load.file)
                    elif event.code == 1:
                        exc = event.data.exception
                        fatal = exc.record.code in (0xC00000FD, 0xC0000409, 0xC0000374)
                        fatal = fatal or (exc.record.code in (0xC0000005, 0xC0000008) and not exc.first_chance)
                        if fatal and not captures:
                            captured = capture(event.tid, exc.record.address, exc.first_chance)
                            captured['exception_code'] = hex(exc.record.code)
                            captured['exception_info'] = [hex(exc.record.info[i]) for i in range(min(exc.record.count, 15))]
                            captures.append(captured)
                        if exc.record.code not in (0x80000003, 0x80000004):
                            status = 0x80010001  # DBG_EXCEPTION_NOT_HANDLED
                    elif event.code == 5:
                        result['exit_code'] = event.data.exit_code
                        cont(event.pid, event.tid, status)
                        break
                    if not cont(event.pid, event.tid, status):
                        raise c.WinError(c.get_last_error())
                else:
                    result['timed_out'] = True
                    terminate(pi.process, 1)
    finally:
        if initialized:
            sym_clean(pi.process)
        if pi.thread:
            close(pi.thread)
        if pi.process:
            close(pi.process)
        close(job)
        os.environ.clear()
        os.environ.update(old_env)
        (a.output / 'native-stack.json').write_text(json.dumps(result, indent=2), encoding='utf-8')
    print(f"captured {len(captures)} fatal exception(s), exit={result['exit_code']}")
    return 0 if captures else 1


if __name__ == '__main__':
    raise SystemExit(main())
