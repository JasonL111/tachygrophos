"""Build the Windows launcher and payload without reinstalling a full MSYS2 SDK."""
import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import zipfile

# Only the redistributable GTK runtime, resources, licenses and verified models
# are reused. Both PE binaries are rebuilt from the current checkout.
RUNTIME = "https://github.com/JasonL111/tachygrophos/releases/download/v0.4.1/Tachygrophos-0.4.1-Windows-x86_64.zip"
RUNTIME_SHA = "80aadc7f40e10b2b4d77991ff9ea0d5ad5f672d0685fd89100927d4dbf7cae43"
TARGET = "x86_64-pc-windows-gnu"
LIBS = {
    "GLIB_2_0": "glib-2.0-0",
    "GOBJECT_2_0": "gobject-2.0-0",
    "GIO_2_0": "gio-2.0-0",
    "GDK_PIXBUF_2_0": "gdk_pixbuf-2.0-0",
    "PANGO": "pango-1.0-0",
    "CAIRO": "cairo-2",
    "CAIRO_GOBJECT": "cairo-gobject-2",
    "GRAPHENE_GOBJECT_1_0": "graphene-1.0-0",
    "GTK4": "gtk-4-1",
    "LIBADWAITA_1": "adwaita-1-0",
}


def download(url, dest, sha):
    if not dest.exists():
        subprocess.run(["curl.exe" if os.name == "nt" else "curl", "-q", "--proto", "=https", "-fsSL", "--retry", "3", url, "-o", dest], check=True)
    if hashlib.sha256(dest.read_bytes()).hexdigest() != sha:
        raise ValueError(f"Checksum mismatch: {dest}")


def prepare(cache, runtime):
    cache.mkdir(parents=True, exist_ok=True)
    package = cache / "runtime.zip"
    download(RUNTIME, package, RUNTIME_SHA)
    with zipfile.ZipFile(package) as archive:
        for file in archive.namelist():
            if file.startswith("Tachygrophos/") and not file.lower().endswith(".exe"):
                archive.extract(file, runtime.parent)
    for line in Path("packaging/models.sha256").read_text().splitlines():
        sha, name = line.split()
        if hashlib.sha256((runtime / "bin/models" / name).read_bytes()).hexdigest() != sha:
            raise ValueError(f"Invalid bundled model: {name}")


def build(runtime, link):
    link.mkdir(parents=True, exist_ok=True)
    if os.name == "nt":
        os.environ["PATH"] = str(runtime / "bin") + os.pathsep + os.environ["PATH"]
    # GNU ld links directly against the DLLs. Tell gtk-rs system-deps the
    # exact library names so it doesn't probe the host's GTK installation.
    for key, name in LIBS.items():
        dll = "lib" + name + ".dll"
        shutil.copyfile(runtime / "bin" / dll, link / dll)
        prefix = f"SYSTEM_DEPS_{key}_"
        os.environ[prefix+"NO_PKG_CONFIG"] = "1"
        os.environ[prefix+"LIB"] = name
        os.environ[prefix+"SEARCH_NATIVE"] = str(link)
    flags = ["--target", TARGET, "--release", "--locked", "--features", "portable"]
    subprocess.run(["cargo", "build", "--bins", "--tests", *flags], check=True)
    if os.name == "nt":
        subprocess.run(["cargo", "test", *flags], check=True)


def pack(runtime, dest):
    release = Path(os.getenv("CARGO_TARGET_DIR", "target")) / TARGET / "release"
    shutil.copyfile(release/"portable.exe", dest)
    shutil.copyfile(release/"tinyasr-gui.exe", runtime/"bin/Tachygrophos.exe")
    for name in ("README.md", "Cargo.lock", "packaging/models.sha256", "vendor/tinyasr/LICENSE"):
        shutil.copy(name, runtime/("LICENSE-TinyASR.txt" if name.endswith("LICENSE") else Path(name).name))
    manifests = {"runtime": [], "models": []}
    with zipfile.ZipFile(dest, "a", compression=zipfile.ZIP_DEFLATED, compresslevel=3) as archive:
        for path in sorted(runtime.rglob("*")):
            if not path.is_file():
                continue
            model = path.parent == runtime/"bin/models"
            group = "models" if model else "runtime"
            name = path.name if model else path.relative_to(runtime).as_posix()
            data = path.read_bytes()
            archive.writestr(group+"/"+name, data)
            manifests[group].append(f"{hashlib.sha256(data).hexdigest()}  {name}\n")
        for group, lines in manifests.items():
            archive.writestr(group+".sha256", "".join(lines))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--cache", type=Path, default=Path("target/portable-cache"))
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as work:
        app = Path(work)/"Tachygrophos"
        prepare(args.cache.resolve(), app)
        build(app, args.cache.resolve() / "link")
        pack(app, args.output)
