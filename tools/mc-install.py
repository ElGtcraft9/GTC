#!/usr/bin/env python3
"""Installs the pieces of one Minecraft version that horizon-prepare reads:
the version JSON, client and server jars, the asset objects and the Maven
libraries. Read-only on this machine's launcher data: objects are hardlinked
into a fresh store, and only what is missing is downloaded.

Usage: mc-install.py VERSION_JSON DEST_DIR [--assets-from DIR]
"""

import json
import os
import sys
import urllib.request


def get(url, path):
    if os.path.exists(path) and os.path.getsize(path) > 0:
        return
    os.makedirs(os.path.dirname(path), exist_ok=True)
    print("get ", url.split("/v1/")[-1][:60])
    tmp = path + ".part"
    urllib.request.urlretrieve(url, tmp)
    os.replace(tmp, path)


def main():
    vj_path, base = sys.argv[1], sys.argv[2]
    assets_from = None
    if "--assets-from" in sys.argv:
        assets_from = sys.argv[sys.argv.index("--assets-from") + 1]
    vj = json.load(open(vj_path))
    os.makedirs(base, exist_ok=True)

    for kind in ("client", "server"):
        d = vj["downloads"][kind]
        get(d["url"], os.path.join(base, f"{kind}.jar"))

    for lib in vj["libraries"]:
        art = lib.get("downloads", {}).get("artifact")
        if not art:
            continue
        rules = lib.get("rules")
        if rules:
            allow = False
            for rule in rules:
                os_name = rule.get("os", {}).get("name")
                if rule["action"] == "allow" and os_name in (None, "linux"):
                    allow = True
                if rule["action"] == "disallow" and os_name == "linux":
                    allow = False
            if not allow:
                continue
        get(art["url"], os.path.join(base, "libraries", art["path"]))

    ai = vj["assetIndex"]
    assets = os.path.join(base, "assets")
    index_path = os.path.join(assets, "indexes", f"{ai['id']}.json")
    get(ai["url"], index_path)
    index = json.load(open(index_path))["objects"]
    linked = 0
    for name, obj in index.items():
        h = obj["hash"]
        dest = os.path.join(assets, "objects", h[:2], h)
        if os.path.exists(dest):
            continue
        if assets_from:
            src = os.path.join(assets_from, "objects", h[:2], h)
            if os.path.exists(src):
                os.makedirs(os.path.dirname(dest), exist_ok=True)
                try:
                    os.link(src, dest)
                    linked += 1
                    continue
                except OSError:
                    pass
        get(f"https://resources.download.minecraft.net/{h[:2]}/{h}", dest)
    print(f"assets: {len(index)} objects, {linked} linked from the existing store")


if __name__ == "__main__":
    main()
