"""Inventory extension routing and the bundled FFmpeg build without claiming decode support."""
import hashlib
import json
import re
import subprocess
from pathlib import Path

root = Path(__file__).resolve().parents[2]
binary = root / 'apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin/ffmpeg.exe'
source = root / 'rust/export/crates/decoder/src/formats.rs'
text = source.read_text(encoding='utf-8')


def ff(*args):
    return subprocess.run([str(binary), '-hide_banner', *args], check=True, capture_output=True,
                          text=True, encoding='utf-8').stdout


tables = {}
for family in ('VIDEO', 'AUDIO', 'IMAGE', 'TEXT', 'PROJECT'):
    body = re.search(rf'pub const {family}_EXTENSIONS:.*?= &\[(.*?)\];', text, re.S).group(1)
    body = re.sub(r'//[^\n]*', '', body)
    tables[family.lower()] = re.findall(r'"([a-z0-9]+)"', body)

demux = {}
for line in ff('-demuxers').splitlines():
    match = re.match(r'^\s*D\s+(\S+)\s+(.+)', line)
    if match:
        for name in match[1].split(','):
            demux[name] = match[2]
decoders = {}
for line in ff('-decoders').splitlines():
    match = re.match(r'^\s*([VAS][A-Z.]{5})\s+(\S+)\s+(.+)', line)
    if match:
        decoders[match[2]] = {'flags': match[1], 'description': match[3]}

# These are demuxer names, not proof that a specific file or codec is decodable.
container_hints = {'mp4':'mov', 'm4v':'mov', 'm4b':'mov', 'mov':'mov', 'qt':'mov',
    '3gp':'mov', '3g2':'mov', 'mkv':'matroska', 'mka':'matroska', 'webm':'webm',
    'mxf':'mxf', 'r3d':'r3d', 'cine':'cine', 'osq':'osq', 'gxf':'gxf', 'lxf':'lxf',
    'apv':'apv', 'braw':'braw', 'h264':'h264', 'hevc':'hevc', 'wav':'wav',
    'flac':'flac', 'ogg':'ogg', 'opus':'ogg', 'dpx':'dpx_pipe', 'exr':'exr_pipe',
    'tif':'tiff_pipe', 'tiff':'tiff_pipe'}
codec_names = ('h264','hevc','av1','vvc','prores','prores_raw','apv','cfhd','ffv1',
               'mpeg2video','dvvideo','vp9','dpx','exr','tiff','png','pcm_s24le','aac','flac')
result = {'scope':'Build inventory only. Demuxer and decoder presence do not certify a workflow.',
          'binary_sha256':hashlib.file_digest(binary.open('rb'), 'sha256').hexdigest(),
          'version':ff('-version').splitlines()[0], 'extension_tables':tables,
          'demuxer_hints':{ext:{'demuxer':name,'listed':name in demux,
                                'description':demux.get(name)} for ext,name in container_hints.items()},
          'decoder_inventory':{name:decoders.get(name) for name in codec_names},
          'demuxers':demux, 'decoders':decoders}
out = Path(__file__).with_name('pinned-media-inventory.json')
out.write_text(json.dumps(result, indent=2, ensure_ascii=False)+'\n', encoding='utf-8')
print(result['version'])
print('extensions', {k:len(v) for k,v in tables.items()}, 'demuxer names',len(demux), 'decoders',len(decoders))
print('unlisted demuxer hints', [k for k,v in result['demuxer_hints'].items() if not v['listed']])
