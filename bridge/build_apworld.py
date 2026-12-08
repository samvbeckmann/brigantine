"""Builds brigantine_bridge.apworld (a zip of the package folder).

Usage: python bridge/build_apworld.py OUT_PATH
"""

import sys
import zipfile
from pathlib import Path

root = Path(__file__).parent / "brigantine_bridge"
out = Path(sys.argv[1])
out.parent.mkdir(parents=True, exist_ok=True)
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
    for f in sorted(root.rglob("*")):
        if f.is_file() and "__pycache__" not in f.parts:
            # Fixed timestamps keep the archive identical between builds.
            info = zipfile.ZipInfo(f"brigantine_bridge/{f.relative_to(root).as_posix()}", (2020, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(info, f.read_bytes())
print(out)
