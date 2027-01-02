"""Stage a relocatable Windows x64 archive from a built EXE and MSYS2 UCRT64."""
import argparse
import hashlib
from pathlib import Path
import re
import shutil
import subprocess
import tempfile


def stage(app, args):
    prefix = args.prefix
    binary = app / "bin"
    models = binary / "models"
    models.mkdir(parents=True)
    exe = binary / "Tachygrophos.exe"
    shutil.copyfile(args.exe, exe)
    for line in Path("packaging/models.sha256").read_text().splitlines():
        digest, name = line.split()
        dest = models / name
        shutil.copyfile(args.models / name, dest)
        if hashlib.sha256(dest.read_bytes()).hexdigest() != digest:
            raise ValueError(f"Invalid model {name}")
    for name in ("README.md", "Cargo.lock", "packaging/models.sha256"):
        shutil.copy(name, app)
    shutil.copyfile("vendor/tinyasr/LICENSE", app / "LICENSE-TinyASR.txt")
    for name in ("share/licenses", "share/icons/Adwaita", "share/icons/hicolor",
                 "share/glib-2.0/schemas", "etc/fonts"):
        shutil.copytree(prefix / name, app / name)
    for locale in ("zh_CN", "zh_TW", "zh_HK"):
        for src in (prefix / "share/locale" / locale / "LC_MESSAGES").glob("*.mo"):
            if src.stem.startswith(("gtk", "glib", "gdk", "libadwaita")):
                out = app / src.relative_to(prefix)
                out.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy(src, out)
    subprocess.run(["glib-compile-schemas", app / "share/glib-2.0/schemas"], check=True)
    # GdkPixbuf loads image codecs dynamically. The Windows cache must use
    # paths relative to the installation prefix, never the build directory.
    codecs = Path("lib/gdk-pixbuf-2.0/2.10.0")
    shutil.copytree(prefix / codecs / "loaders", app / codecs / "loaders",
                    ignore=shutil.ignore_patterns("*.a"))
    cache = [s for s in args.cache.read_text(encoding="utf-8").splitlines()
             if not s.startswith("#")]
    modules = [s for s in cache if s.lower().endswith('.dll"')]
    if not any("svg" in s for s in modules) or any(not s.startswith('"lib\\') for s in modules):
        raise ValueError("Generate a relocatable Windows loaders.cache including SVG")
    (app / codecs / "loaders.cache").write_text("\n".join(cache)+"\n", encoding="utf-8")
    dlls = {p.name.lower(): p for p in (prefix / "bin").glob("*.dll")}
    pending = [exe, *(app / codecs / "loaders").glob("*.dll")]
    while pending:
        output = subprocess.check_output(["objdump", "-p", pending.pop()])
        for dep in re.findall(rb"DLL Name: ([^\s]+)", output):
            key = dep.decode().lower()
            if key in dlls:
                src = dlls.pop(key)
                shutil.copy(src, binary)
                pending.append(src)
            elif key.startswith("lib") and not any(p.name.lower()==key for p in binary.iterdir()):
                raise ValueError(f"Missing runtime dependency {key}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("exe", "prefix", "models", "cache"):
        parser.add_argument("--"+arg, type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        stage(Path(tmp) / "Tachygrophos", args)
        print(shutil.make_archive("Tachygrophos-Windows-x86_64", "zip", tmp))
