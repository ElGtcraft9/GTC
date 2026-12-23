#!/usr/bin/env python3
"""Downloads an Arch package (with its .sig skipped) from the official mirror.

Reads the repo databases once and caches them, so repeated calls are cheap.
Usage: fetchpkg.py NAME [NAME...] [--dest DIR]
"""

import os
import sys
import tarfile
import urllib.request

MIRROR = "https://geo.mirror.pkgbuild.com"
CACHE = os.path.join(os.path.dirname(os.path.abspath(__file__)), ".mirror")
DEST = os.path.join(os.path.dirname(os.path.abspath(__file__)), "pkgs")
REPOS = ["core", "extra"]


def db_path(repo):
    os.makedirs(CACHE, exist_ok=True)
    path = os.path.join(CACHE, f"{repo}.db")
    if not os.path.exists(path):
        url = f"{MIRROR}/{repo}/os/x86_64/{repo}.db"
        print(f"  fetching {url}")
        urllib.request.urlretrieve(url, path)
    return path


def find(name):
    for repo in REPOS:
        with tarfile.open(db_path(repo), "r:gz") as tar:
            for member in tar.getmembers():
                if not member.name.endswith("/desc"):
                    continue
                desc = tar.extractfile(member).read().decode()
                fields = {}
                key = None
                for line in desc.splitlines():
                    if line.startswith("%") and line.endswith("%"):
                        key = line.strip("%")
                    elif line and key:
                        fields.setdefault(key, []).append(line)
                if fields.get("NAME", [""])[0] == name:
                    return repo, fields
    return None, None


def installed():
    """Names and provides of this machine's packages, from pacman's local DB."""
    names = set()
    base = "/var/lib/pacman/local"
    for folder in os.listdir(base):
        desc = os.path.join(base, folder, "desc")
        if not os.path.exists(desc):
            continue
        fields = {}
        key = None
        for line in open(desc, encoding="utf-8", errors="replace"):
            line = line.rstrip("\n")
            if line.startswith("%") and line.endswith("%"):
                key = line.strip("%")
            elif line and key:
                fields.setdefault(key, []).append(line)
        if fields.get("NAME"):
            names.add(fields["NAME"][0])
        for p in fields.get("PROVIDES", []):
            names.add(p.split("=")[0])
    return names


def dep_name(dep):
    for sep in (">=", "<=", "=", ">", "<"):
        if sep in dep:
            return dep.split(sep)[0]
    return dep


def download(name, done):
    if name in done:
        return
    done.add(name)
    repo, fields = find(name)
    if not repo:
        print(f"not found: {name}", file=sys.stderr)
        return
    filename = fields["FILENAME"][0]
    url = f"{MIRROR}/{repo}/os/x86_64/{filename}"
    out = os.path.join(DEST, filename)
    if os.path.exists(out):
        print(f"have {filename}")
    else:
        print(f"get  {url}")
        urllib.request.urlretrieve(url, out)
    for dep in fields.get("DEPENDS", []):
        n = dep_name(dep)
        if n in done or n in HAVE_LOCAL:
            continue
        download(n, done)


HAVE_LOCAL = set()


def main():
    global DEST, HAVE_LOCAL
    names = []
    closure = False
    args = sys.argv[1:]
    while args:
        a = args.pop(0)
        if a == "--dest":
            DEST = args.pop(0)
        elif a == "--closure":
            closure = True
        else:
            names.append(a)
    os.makedirs(DEST, exist_ok=True)
    if closure:
        HAVE_LOCAL = installed()
        done = set()
        for name in names:
            download(name, done)
        return
    for name in names:
        download(name, set())


if __name__ == "__main__":
    main()
