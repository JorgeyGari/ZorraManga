"""CBR (RAR) -> CBZ next to the source, via a system extractor."""
import os
import shutil
import subprocess
import tempfile
import zipfile

TOOLS = (['bsdtar', '-xf', '{src}', '-C', '{out}'], ['unrar', 'x', '-idq', '-y', '{src}', '{out}/'],
         ['7z', 'x', '-y', '-o{out}', '{src}'])
IMG_EXT = ('.jpg', '.jpeg', '.png', '.webp', '.gif')


def to_cbz(src):
    dst = os.path.splitext(src)[0] + '.cbz'
    if os.path.exists(dst):
        return dst
    with tempfile.TemporaryDirectory() as out:
        for cmd in TOOLS:
            if shutil.which(cmd[0]) and subprocess.run([a.format(src=src, out=out) for a in cmd],
                                                       capture_output=True).returncode == 0:
                break
        else:
            raise RuntimeError('cannot extract %s: need bsdtar, unrar or 7z' % os.path.basename(src))
        tmp = dst + '.part'
        try:
            with zipfile.ZipFile(tmp, 'w') as z:
                for d, _, fs in sorted(os.walk(out)):
                    for f in sorted(fs):
                        if f.lower().endswith(IMG_EXT):
                            p = os.path.join(d, f)
                            z.write(p, os.path.relpath(p, out), zipfile.ZIP_STORED)
            os.replace(tmp, dst)
        finally:
            if os.path.exists(tmp):
                os.unlink(tmp)
    return dst
