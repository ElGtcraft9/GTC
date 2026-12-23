#!/usr/bin/env python3
"""Builds a HorizonOS root filesystem from this machine's installed Arch packages.

No root needed: it reads pacman's local database, resolves the dependency
closure of a seed package list, and copies the files of every package into a
directory. The kernel mounts that directory as an ext4 image.

Usage: mkrootfs.py <rootfs-dir> [--seeds pkg,pkg,...] [--with-file PATH ...]
"""

import argparse
import os
import shutil
import stat
import sys
import tarfile

DB = "/var/lib/pacman/local"

# What a console never needs: headers, docs, locales, man pages, static libs.
SKIP_PREFIXES = (
    "usr/include/",
    "usr/share/doc/",
    "usr/share/man/",
    "usr/share/info/",
    "usr/share/locale/",
    "usr/share/gtk-doc/",
    "usr/share/help/",
    "usr/lib/pkgconfig/",
    "usr/lib/cmake/",
    "usr/lib/debug/",
    "usr/share/gir-1.0/",
    "usr/share/vala/",
    "usr/share/aclocal/",
    "var/cache/",
    "var/log/",
    "var/lib/pacman/",
)
SKIP_SUFFIXES = (".a", ".o", ".h", ".gir")


def parse_desc(path):
    out = {}
    key = None
    for line in open(path, encoding="utf-8", errors="replace"):
        line = line.rstrip("\n")
        if line.startswith("%") and line.endswith("%"):
            key = line.strip("%")
            out.setdefault(key, [])
        elif line and key:
            out[key].append(line)
    return out


class Package:
    def __init__(self, folder):
        self.folder = folder
        desc = parse_desc(os.path.join(folder, "desc"))
        self.name = desc.get("NAME", [""])[0]
        self.version = desc.get("VERSION", [""])[0]
        self.depends = desc.get("DEPENDS", [])
        self.provides = desc.get("PROVIDES", [])
        files_path = os.path.join(folder, "files")
        self.files = []
        if os.path.exists(files_path):
            for line in open(files_path, encoding="utf-8", errors="surrogateescape"):
                line = line.rstrip("\n")
                if line and not line.startswith("%"):
                    self.files.append(line)

    def __repr__(self):
        return f"<{self.name} {self.version}>"


def load_db():
    db = {}
    provides = {}
    for folder in os.listdir(DB):
        path = os.path.join(DB, folder)
        if not os.path.isdir(path):
            continue
        pkg = Package(path)
        if not pkg.name:
            continue
        db[pkg.name] = pkg
        for p in pkg.provides:
            name = p.split("=")[0]
            provides.setdefault(name, pkg.name)
    return db, provides


def dep_name(dep):
    for sep in (">=", "<=", "=", ">", "<"):
        if sep in dep:
            return dep.split(sep)[0]
    return dep


def closure(seeds, db, provides):
    have = {}
    todo = list(seeds)
    missing = []
    while todo:
        dep = todo.pop()
        if dep in have:
            continue
        name = dep_name(dep)
        pkg_name = name if name in db else provides.get(name)
        if not pkg_name:
            missing.append(dep)
            continue
        pkg = db[pkg_name]
        have[pkg.name] = pkg
        todo.extend(pkg.depends)
    return have, missing


def copy_tarball(path, root, log):
    copied = 0
    with tarfile.open(path, "r:zst") as tar:
        for member in tar:
            name = member.name
            if not member.isfile() and not member.issym():
                continue
            if name.startswith("."):
                continue
            if name.startswith(SKIP_PREFIXES) or name.endswith(SKIP_SUFFIXES):
                continue
            dst = os.path.join(root, name)
            if os.path.lexists(dst):
                continue
            os.makedirs(os.path.dirname(dst), exist_ok=True)
            if member.issym():
                os.symlink(member.linkname, dst)
            else:
                data = tar.extractfile(member)
                with open(dst, "wb") as out:
                    shutil.copyfileobj(data, out)
                os.chmod(dst, member.mode)
                copied += 1
    return copied


def copy_pkg(pkg, root, log):
    if hasattr(pkg, "tarball"):
        return copy_tarball(pkg.tarball, root, log)
    copied = 0
    for f in pkg.files:
        if f.endswith("/"):
            continue
        if f.startswith(SKIP_PREFIXES) or f.endswith(SKIP_SUFFIXES):
            continue
        src = os.path.join("/", f)
        dst = os.path.join(root, f)
        if not os.path.lexists(src):
            continue
        if os.path.lexists(dst):
            continue
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        st = os.lstat(src)
        try:
            if stat.S_ISLNK(st.st_mode):
                os.symlink(os.readlink(src), dst)
            elif stat.S_ISREG(st.st_mode):
                shutil.copy2(src, dst)
                copied += 1
            elif stat.S_ISDIR(st.st_mode):
                os.makedirs(dst, exist_ok=True)
        except OSError as e:
            log.append(f"{f}: {e}")
    return copied


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("root")
    ap.add_argument("--seeds", default="")
    ap.add_argument("--seeds-file")
    ap.add_argument("--with-file", action="append", default=[])
    ap.add_argument("--pkg-dir", action="append", default=[], help="folders of downloaded .pkg.tar.zst")
    ap.add_argument("--keep-list", default=None, help="write the package list here")
    args = ap.parse_args()

    seeds = [s for s in args.seeds.split(",") if s]
    if args.seeds_file:
        for line in open(args.seeds_file):
            line = line.split("#")[0].strip()
            if line:
                seeds.extend(line.split())

    db, provides = load_db()
    # Packages downloaded from a mirror: their metadata comes from .PKGINFO.
    downloaded = {}
    for folder in args.pkg_dir:
        for name in sorted(os.listdir(folder)):
            if not name.endswith(".pkg.tar.zst"):
                continue
            path = os.path.join(folder, name)
            with tarfile.open(path, "r:zst") as tar:
                info = tar.extractfile(".PKGINFO")
                meta = {}
                for line in info.read().decode().splitlines():
                    if " = " in line:
                        k, v = line.split(" = ", 1)
                        meta.setdefault(k, []).append(v)
            pkg = Package.__new__(Package)
            pkg.folder = path
            pkg.name = meta["pkgname"][0]
            pkg.version = meta.get("pkgver", [""])[0]
            pkg.depends = meta.get("depend", [])
            pkg.provides = meta.get("provides", [])
            pkg.tarball = path
            downloaded[pkg.name] = pkg
            for p in pkg.provides:
                provides.setdefault(p.split("=")[0], pkg.name)
            db[pkg.name] = pkg

    have, missing = closure(seeds, db, provides)
    if missing:
        print("missing packages:", " ".join(sorted(set(missing))), file=sys.stderr)
        sys.exit(2)
    print(f"{len(have)} packages, {len(seeds)} seeds")
    if args.keep_list:
        with open(args.keep_list, "w") as f:
            for name in sorted(have):
                f.write(f"{name} {have[name].version}\n")

    root = args.root
    os.makedirs(root, exist_ok=True)
    log = []
    total = 0
    for i, name in enumerate(sorted(have)):
        pkg = have[name]
        total += copy_pkg(pkg, root, log)
        if i % 50 == 0:
            print(f"  [{i}/{len(have)}] {name}", flush=True)
    for path in args.with_file:
        dst = os.path.join(root, "raw", os.path.basename(path))
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        shutil.copy2(path, dst)
    print(f"copied {total} files into {root}")
    for line in log[:20]:
        print("  warning:", line, file=sys.stderr)


if __name__ == "__main__":
    main()
