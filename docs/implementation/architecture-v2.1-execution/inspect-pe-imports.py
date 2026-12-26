"""Read the PE import table without executing the release candidate."""
import json
from pathlib import Path
import struct
import sys


def imports(path: Path) -> list[str]:
    data = path.read_bytes()
    u16 = lambda offset: struct.unpack_from("<H", data, offset)[0]
    u32 = lambda offset: struct.unpack_from("<I", data, offset)[0]
    pe = u32(0x3C)
    if data[pe:pe + 4] != b"PE\0\0":
        raise ValueError("Not a PE file")
    count = u16(pe + 6)
    optional_size = u16(pe + 20)
    optional = pe + 24
    magic = u16(optional)
    if magic not in (0x10B, 0x20B):
        raise ValueError("Unsupported optional header")
    directories = optional + (112 if magic == 0x20B else 96)
    import_rva = u32(directories + 8)
    sections = optional + optional_size

    def offset(rva: int) -> int:
        for index in range(count):
            section = sections + index * 40
            size, address, raw_size, raw_offset = struct.unpack_from("<IIII", data, section + 8)
            if address <= rva < address + max(size, raw_size):
                return raw_offset + rva - address
        raise ValueError(f"Unmapped RVA {rva:#x}")

    result = []
    if not import_rva:
        return result
    descriptor = offset(import_rva)
    while any(data[descriptor:descriptor + 20]):
        name_rva = u32(descriptor + 12)
        start = offset(name_rva)
        result.append(data[start:data.index(b"\0", start)].decode("ascii"))
        descriptor += 20
    return sorted(result, key=str.lower)


if __name__ == "__main__":
    print(json.dumps({"path": sys.argv[1], "direct_imports": imports(Path(sys.argv[1]))}, indent=2))
