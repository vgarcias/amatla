"""Packages the builds made on this Windows computer:
   dist/Amatla-windows-portable.zip   and   dist/Amatla-linux-x86_64.tar.gz
Run from the app folder after `cargo build --release` and
`cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.28`.
"""
import io
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path

root = Path(__file__).resolve().parent.parent
pkg = root / "packaging"
dist = root / "dist"
dist.mkdir(exist_ok=True)

win_exe = root / "target" / "release" / "amatla.exe"
linux_bin = root / "target" / "x86_64-unknown-linux-gnu" / "release" / "amatla"

# Icon (made by the Windows program itself)
icon = dist / "amatla.png"
subprocess.run([str(win_exe), "--icon-png", str(icon)], check=True)

made = []
if win_exe.exists():
    out = dist / "Amatla-windows-portable.zip"
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        z.write(win_exe, "Amatla/Amatla.exe")
        z.write(pkg / "portable.txt", "Amatla/portable.txt")
        z.write(pkg / "README.txt", "Amatla/README.txt")
        z.writestr("Amatla/AmatlaData/", "")
    made.append(out)

if linux_bin.exists():
    out = dist / "Amatla-linux-x86_64.tar.gz"

    def add(t, src, name, mode=0o644):
        data = Path(src).read_bytes()
        if name.endswith(".sh") or name.endswith(".desktop") or name.endswith(".txt"):
            data = data.replace(b"\r\n", b"\n")
        info = tarfile.TarInfo("Amatla-linux-x86_64/" + name)
        info.size = len(data)
        info.mode = mode
        t.addfile(info, io.BytesIO(data))

    with tarfile.open(out, "w:gz") as t:
        add(t, linux_bin, "amatla", 0o755)
        add(t, pkg / "install-linux.sh", "install.sh", 0o755)
        add(t, pkg / "amatla.desktop", "amatla.desktop")
        add(t, pkg / "README.txt", "README.txt")
        add(t, pkg / "portable.txt", "portable.txt")
        add(t, icon, "amatla.png")
    made.append(out)

for m in made:
    print(f"{m.name}: {m.stat().st_size / 1e6:.1f} MB")
sys.exit(0 if made else 1)
