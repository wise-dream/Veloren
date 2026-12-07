#!/usr/bin/env python3
"""Deterministic zip of a directory: sorted entries, fixed timestamps, Unix permissions kept.

    mkzip.py <dir> <out.zip> <unix-time>

Files at the archive root (no top-level folder). Executable bits are stored, so `unzip` and
file managers on Linux restore them; Windows ignores them.
"""
import os
import stat
import sys
import time
import zipfile


def main():
    src, out, ts = sys.argv[1], sys.argv[2], int(sys.argv[3])
    date_time = time.gmtime(max(ts, 315532800))[:6]  # zip can't store dates before 1980
    entries = []
    for dirpath, dirnames, filenames in os.walk(src):
        for name in dirnames + filenames:
            full = os.path.join(dirpath, name)
            entries.append((os.path.relpath(full, src).replace(os.sep, "/"), full))
    entries.sort()
    tmp = out + ".part"
    with zipfile.ZipFile(tmp, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for rel, full in entries:
            st = os.lstat(full)
            if stat.S_ISLNK(st.st_mode):
                sys.exit(f"symlinks are not allowed in the package: {rel}")
            if stat.S_ISDIR(st.st_mode):
                info = zipfile.ZipInfo(rel + "/", date_time)
                info.external_attr = (0o40755 << 16) | 0x10
                info.create_system = 3
                z.writestr(info, b"")
                continue
            info = zipfile.ZipInfo(rel, date_time)
            mode = 0o755 if st.st_mode & 0o111 else 0o644
            info.external_attr = (stat.S_IFREG | mode) << 16
            info.create_system = 3
            info.compress_type = zipfile.ZIP_DEFLATED
            with open(full, "rb") as f, z.open(info, "w", force_zip64=st.st_size > 0x7FFFFFFF) as dst:
                while chunk := f.read(1 << 20):
                    dst.write(chunk)
    os.replace(tmp, out)


if __name__ == "__main__":
    main()
