"""Compare GStreamer seek admission before and after appsink preroll."""
import ctypes as c
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

root = Path(__file__).resolve().parents[2]
gst = Path(os.environ['LOCALAPPDATA']) / 'Programs/gstreamer/1.0/msvc_x86_64'
ffmpeg = root / 'apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin/ffmpeg.exe'
os.environ['PATH'] = str(gst / 'bin') + os.pathsep + os.environ['PATH']
os.environ['GST_PLUGIN_PATH'] = str(gst / 'lib/gstreamer-1.0')
os.environ['GST_PLUGIN_SCANNER_1_0'] = str(gst / 'libexec/gstreamer-1.0/gst-plugin-scanner.exe')


def child(path, asynchronous, preroll, extra_sink, target_sink):
    dll_dir = os.add_dll_directory(str(gst / 'bin'))
    lib = c.CDLL(str(gst / 'bin/gstreamer-1.0-0.dll'))
    app = c.CDLL(str(gst / 'bin/gstapp-1.0-0.dll'))

    def bind(dll, name, result, *args):
        fn = getattr(dll, name)
        fn.restype, fn.argtypes = result, list(args)
        return fn

    ptr, integer, clock = c.c_void_p, c.c_int, c.c_uint64
    bind(lib, 'gst_init', None, ptr, ptr)(None, None)
    parse = bind(lib, 'gst_parse_launch', ptr, c.c_char_p, c.POINTER(ptr))
    set_state = bind(lib, 'gst_element_set_state', integer, ptr, integer)
    get_state = bind(lib, 'gst_element_get_state', integer, ptr, c.POINTER(integer), c.POINTER(integer), clock)
    get_by_name = bind(lib, 'gst_bin_get_by_name', ptr, ptr, c.c_char_p)
    pull = bind(app, 'gst_app_sink_try_pull_preroll', ptr, ptr, clock)
    seek = bind(lib, 'gst_element_seek_simple', integer, ptr, integer, integer, c.c_int64)
    unref = bind(lib, 'gst_object_unref', None, ptr)
    sample_unref = bind(lib, 'gst_sample_unref', None, ptr)
    quoted = path.replace('\\', '/').replace('"', '\\"')
    error = ptr()
    pipeline = parse((f'filesrc location="{quoted}" ! decodebin ! queue ! videoscale ! '
                      'video/x-raw,width=640,height=360 ! videoconvert ! '
                      'video/x-raw,format=RGBA64_LE ! '
                      f'appsink name=sink sync=false async={str(asynchronous).lower()} max-buffers=4 '
                      + ('fakesink name=unused sync=false async=false' if extra_sink else '')).encode(), c.byref(error))
    if error.value or not pipeline:
        raise RuntimeError('parse failed')
    sink = get_by_name(pipeline, b'sink')
    try:
        start = set_state(pipeline, 3)  # PAUSED
        state, pending = integer(), integer()
        deadline = time.monotonic() + 3
        while True:
            wait = get_state(pipeline, c.byref(state), c.byref(pending), 0)
            if state.value == 3 or time.monotonic() >= deadline:
                break
            time.sleep(.01)
        sample = pull(sink, 3_000_000_000) if preroll else None
        if sample:
            sample_unref(sample)
        before = (state.value, pending.value)
        # GST_FORMAT_TIME=3; FLUSH|ACCURATE|KEY_UNIT=7, as in build_window_path.
        accepted = seek(sink if target_sink else pipeline, 3, 7, 1_500_000_000)
        after = get_state(pipeline, c.byref(state), c.byref(pending), 3_000_000_000)
        print('seek_probe', dict(async_sink=asynchronous, waited_for_preroll=preroll, unused_sink=extra_sink,
              target='appsink' if target_sink else 'pipeline',
              set_state=start, wait=wait, before=before, preroll_received=bool(sample),
              seek_accepted=bool(accepted), after_wait=after,
              after=(state.value, pending.value)), flush=True)
    finally:
        set_state(pipeline, 1)  # NULL
        unref(sink)
        unref(pipeline)
        dll_dir.close()


if __name__ == '__main__':
    if len(sys.argv) > 1:
        child(sys.argv[1], sys.argv[2] == '1', sys.argv[3] == '1', sys.argv[4] == '1', sys.argv[5] == '1')
    else:
        with tempfile.TemporaryDirectory(prefix='octavius-cold-seek-') as tmp:
            path = Path(tmp) / 'source.mp4'
            subprocess.run([str(ffmpeg), '-v', 'error', '-f', 'lavfi', '-i',
                            'testsrc2=size=640x360:rate=30', '-t', '2', '-c:v', 'libx264',
                            '-profile:v', 'high10', '-pix_fmt', 'yuv420p10le', '-threads', '2', str(path)], check=True)
            for extra_sink in (False, True):
                for asynchronous in (False, True):
                    for preroll in (False, True):
                        for target_sink in ((False, True) if extra_sink else (False,)):
                            result = subprocess.run([sys.executable, __file__, str(path),
                                                     str(int(asynchronous)), str(int(preroll)),
                                                     str(int(extra_sink)), str(int(target_sink))], timeout=20)
                            print('child_exit', result.returncode, flush=True)
