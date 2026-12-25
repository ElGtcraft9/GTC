#!/bin/bash
# Builds GTC: the console root filesystem, the initramfs, the kernel with it
# embedded, and two bootable UEFI ISOs: the live console and the installer.
# Everything lands in /run/media/gt/ADATA/horizonos (and the ISOs in
# /run/media/gt/ADATA).
set -euo pipefail

ROOT=/run/media/gt/ADATA/horizonos
BUILD=${GTC_BUILD_DIR:-$ROOT/build}
KSRC=/run/media/gt/ADATA/linux-master
KERNEL=$BUILD/kernel
VERSION=${HORIZON_VERSION_DIR:-/run/media/gt/ADATA/horizon-launcher/versions/nightly-2026-12-06-11cd443}
GAME_BIN=${HORIZON_GAME_BIN:-/run/media/gt/ADATA/horizon-build/target/release/horizon-client}
GAME_FALLBACK_BIN=${HORIZON_GAME_FALLBACK_BIN:-/run/media/gt/ADATA/horizon-build/target/fast/horizon-client}
SHELL_BIN=$ROOT/shell/target/release/horizonos-shell
TRAILER=${GTC_TRAILER_SRC:-/run/media/gt/ADATA/assets/Official Minecraft Trailer.mp4}
PVZ_TRAILER=${GTC_PVZ_TRAILER_SRC:-/run/media/gt/ADATA/Plants vs. Zombies Game Trailer.mp4}
ROBLOX_TRAILER=${GTC_ROBLOX_TRAILER_SRC:-/run/media/gt/ADATA/Roblox _ Official Trailer (2019).mp4}
# Optional complete, pre-installed Cordial root (usr/bin, usr/share, etc.).
CORDIAL_ROOT=${GTC_CORDIAL_ROOT:-}
ROBLOX_LAUNCHER=${GTC_ROBLOX_LAUNCHER_BIN:-$BUILD/roblox-launcher/target/release/rust-launcher}
GAME_RESOURCES=${HORIZON_RESOURCES:-/run/media/gt/ADATA/mc-26.4.1/resources}
OUT=${GTC_OUTPUT_DIR:-/run/media/gt/ADATA}
CORDIAL_DEPS=${GTC_CORDIAL_DEPS:-$ROOT/build/cordial-deps}
LIVE_ISO=$OUT/GTC-Live-1.0-x86_64.iso
INSTALLER_ISO=$OUT/GTC-Installer-1.0-x86_64.iso

export PATH=$ROOT/tools/bc/usr/bin:$PATH

step() { echo; echo "== $* =="; }

mkdir -p "$BUILD"
mkdir -p "$OUT"

step "shell (release)"
if [ ! -x "$SHELL_BIN" ] || [ -n "$(find "$ROOT/shell/src" "$ROOT/shell/assets" "$ROOT/shell/Cargo.toml" -newer "$SHELL_BIN" -print -quit)" ]; then
    (cd "$ROOT/shell" && cargo build --release)
fi

step "game"
if [ ! -x "$GAME_BIN" ]; then
    echo "missing game binary: $GAME_BIN" >&2
    exit 1
fi
if [ ! -r "$TRAILER" ]; then
    echo "missing hero trailer: $TRAILER" >&2
    exit 1
fi
if [ ! -r "$PVZ_TRAILER" ]; then
    echo "missing PvZ trailer: $PVZ_TRAILER" >&2
    exit 1
fi
if [ ! -r "$ROBLOX_TRAILER" ]; then
    echo "missing Roblox trailer: $ROBLOX_TRAILER" >&2
    exit 1
fi
if [ -n "$CORDIAL_ROOT" ] && [ ! -x "$CORDIAL_ROOT/usr/bin/cordial-shell" ]; then
    echo "GTC_CORDIAL_ROOT must contain usr/bin/cordial-shell and its dependencies" >&2
    exit 1
fi
if [ -n "$CORDIAL_ROOT" ] && [ ! -x "$ROBLOX_LAUNCHER" ]; then
    echo "missing adapted Roblox launcher: $ROBLOX_LAUNCHER (run tools/build-roblox-launcher.sh)" >&2
    exit 1
fi
if [ -n "$CORDIAL_ROOT" ] && [ -z "${GTC_ROBLOX_LAUNCHER_BIN:-}" ] && [ ! -f "$BUILD/roblox-launcher/target/release/.gtc-launcher-ready" ]; then
    echo "adapted Roblox launcher build is incomplete; run tools/build-roblox-launcher.sh" >&2
    exit 1
fi
if [ -n "$CORDIAL_ROOT" ] && { [ "$ROOT/tools/build-roblox-launcher.sh" -nt "$ROBLOX_LAUNCHER" ] || [ "$ROOT/roblox-launcher/linux.rs" -nt "$ROBLOX_LAUNCHER" ]; }; then
    echo "adapted Roblox launcher is older than its integration; rebuild it" >&2
    exit 1
fi
step "Plants vs. Zombies (Linux)"
if [ -n "${GTC_PVZ_RUNTIME:-}" ]; then
    [ -x "$GTC_PVZ_RUNTIME/PvZ-Linux" ] && [ -r "$GTC_PVZ_RUNTIME/main.pak" ] || {
        echo "GTC_PVZ_RUNTIME no contiene un PvZ válido" >&2
        exit 1
    }
    mkdir -p "$BUILD/pvz-runtime"
    cp -a "$GTC_PVZ_RUNTIME/." "$BUILD/pvz-runtime/"
else
    bash "$ROOT/tools/build-pvz.sh" "$BUILD/pvz-runtime"
fi

step "rootfs packages"
SEEDS="bash,coreutils,util-linux,cage,mesa,vulkan-radeon,vulkan-swrast,vulkan-icd-loader,libinput,libdrm,wayland,libxkbcommon,adwaita-cursors,sdl2-compat,fontconfig,freetype2,alsa-lib,alsa-utils,dhcpcd,iproute2,procps-ng,kmod,shadow,kbd,bluez,bluez-utils,pixman,dbus,e2fsprogs,findutils,grep,sed,gawk,systemd,ffmpeg,rsync,efibootmgr,dosfstools,libdisplay-info,seatd"
SEEDS="$SEEDS,iw,iwd,xkeyboard-config,libx11,wireless-regdb,linux-firmware-atheros,linux-firmware-broadcom,linux-firmware-intel,linux-firmware-mediatek,linux-firmware-realtek"
PKG_DIRS=(--pkg-dir "$ROOT/tools/pkgs")
if [ -n "$CORDIAL_ROOT" ]; then
    SEEDS="$SEEDS,gtk4,libadwaita,webkitgtk-6.0,pipewire,pipewire-pulse,wireplumber,ca-certificates,gsettings-desktop-schemas"
    if [ -f "$CORDIAL_DEPS/packages/webkitgtk.pkg.tar.zst" ]; then
        pacman-key --verify "$CORDIAL_DEPS/packages/webkitgtk.pkg.tar.zst.sig" "$CORDIAL_DEPS/packages/webkitgtk.pkg.tar.zst"
        PKG_DIRS+=(--pkg-dir "$CORDIAL_DEPS/packages")
    fi
    for binary in "$ROBLOX_LAUNCHER" "$CORDIAL_ROOT/usr/bin/cordial-shell" "$CORDIAL_ROOT/usr/bin/cordial-run" "$CORDIAL_ROOT/usr/bin/cordial-session" "$CORDIAL_ROOT/usr/bin/cordial-rosemary"; do
        [ -x "$binary" ] || { echo "missing Cordial binary: $binary" >&2; exit 1; }
        while IFS= read -r lib; do
            pkg=$(pacman -Qoq "$lib" 2>/dev/null | head -1 || true)
            [ -z "$pkg" ] || SEEDS="$SEEDS,$pkg"
        done < <(LD_LIBRARY_PATH="$CORDIAL_DEPS/sysroot/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" ldd "$binary" 2>/dev/null | awk '$3 ~ /^\// {print $3}')
    done
fi
# Every library the game links against gets its owning package.
LIBS=$(ldd "$GAME_BIN" 2>/dev/null | awk '{print $3}' | grep '^/' | sort -u)
for lib in $LIBS; do
    pkg=$(pacman -Qoq "$lib" 2>/dev/null | head -1)
    [ -n "$pkg" ] && SEEDS="$SEEDS,$pkg"
done
rm -rf "$BUILD/rootfs"
python3 "$ROOT/tools/mkrootfs.py" "$BUILD/rootfs" \
    "${PKG_DIRS[@]}" \
    --seeds "$SEEDS" \
    --keep-list "$BUILD/rootfs-packages.txt" 2>&1 | tail -3

step "overlay"
cp -a "$ROOT/rootfs-overlay/." "$BUILD/rootfs/"
if [ -n "$CORDIAL_ROOT" ]; then
    cp -a "$CORDIAL_ROOT/." "$BUILD/rootfs/"
    ln -sf cordial-shell "$BUILD/rootfs/usr/bin/cordial"
    install -m 0755 "$ROBLOX_LAUNCHER" "$BUILD/rootfs/usr/bin/gtc-roblox-launcher"
    install -D -m 0644 "${GTC_ROBLOX_LAUNCHER_SRC:-/run/media/gt/ADATA/Roblox-rust-Launcher-main (1)/Roblox-rust-Launcher-main}/LICENSE" "$BUILD/rootfs/usr/share/licenses/gtc-roblox-launcher/LICENSE"
else
    echo "Cordial no incluido: configura GTC_CORDIAL_ROOT para añadirlo." >&2
fi
install -m 0755 "$SHELL_BIN" "$BUILD/rootfs/usr/bin/horizonos-shell"
install -m 0755 "$ROOT/rootfs-overlay/usr/bin/gtc-install" "$BUILD/rootfs/usr/bin/gtc-install"
install -m 0755 "$ROOT/rootfs-overlay/usr/bin/pvz-session" "$BUILD/rootfs/usr/bin/pvz-session"
# A single-user appliance runs as root; setuid files owned by the build user
# would drop back to that uid when exec'ed.
find "$BUILD/rootfs" -type f -exec chmod a-s {} + 2>/dev/null || true

step "game install"
rm -rf "$BUILD/rootfs/usr/share/horizon"
mkdir -p "$BUILD/rootfs/usr/share/horizon/.local/horizon-client/26.4.1"
cp -a "$GAME_RESOURCES/." "$BUILD/rootfs/usr/share/horizon/.local/horizon-client/26.4.1/"
cp -a "$VERSION/horizon-wasm-std.wasm" "$BUILD/rootfs/usr/share/horizon/" 2>/dev/null || true
cp -a "$VERSION/mods" "$BUILD/rootfs/usr/share/horizon/mods" 2>/dev/null || true
install -m 0755 "$GAME_BIN" "$BUILD/rootfs/usr/share/horizon/horizon-client"
if [ -x "$GAME_FALLBACK_BIN" ]; then
    install -m 0755 "$GAME_FALLBACK_BIN" "$BUILD/rootfs/usr/share/horizon/horizon-client.fallback"
fi
install -D -m 0644 "$ROOT/LICENSE" "$BUILD/rootfs/usr/share/doc/gtc/LICENSE"

step "hero trailer"
install -D -m 0644 "$TRAILER" "$BUILD/rootfs/usr/share/gtc/trailer.mp4"
install -D -m 0644 "$PVZ_TRAILER" "$BUILD/rootfs/usr/share/gtc/pvz-trailer.mp4"
install -D -m 0644 "$ROBLOX_TRAILER" "$BUILD/rootfs/usr/share/gtc/roblox-trailer.mp4"
cp -a "$BUILD/pvz-runtime" "$BUILD/rootfs/usr/share/gtc/pvz"

step "rootfs fixes"
ldconfig -r "$BUILD/rootfs" 2>/dev/null || true
if [ -n "$CORDIAL_ROOT" ]; then
    # Pacman's schema cache is generated by an install hook, not in its file
    # database; rebuild it for GTK and the desktop portal in the new rootfs.
    glib-compile-schemas "$BUILD/rootfs/usr/share/glib-2.0/schemas"
    # Arch generates its CA bundle in a package hook, so it is not in pacman's
    # file list. Copy the host's current trusted bundle; never disable TLS
    # verification when the bundle is absent.
    install -Dm644 /etc/ca-certificates/extracted/tls-ca-bundle.pem \
        "$BUILD/rootfs/etc/ca-certificates/extracted/tls-ca-bundle.pem"
fi
mkdir -p "$BUILD/rootfs/var/lib/horizon/game" "$BUILD/rootfs/var/lib/gtc" \
    "$BUILD/rootfs/var/log/gtc" "$BUILD/rootfs/media" "$BUILD/rootfs/efi"
rm -rf "$BUILD/rootfs/var/lib/horizonos"
echo "name:Gtc9355" > "$BUILD/rootfs/var/lib/horizon/game/horizon-player.txt"
cat > "$BUILD/rootfs/var/lib/gtc/settings.conf" <<EOF
username=Gtc9355
volume=70
EOF
# An empty fstab is fine on the live system; the installer writes the disk's.
: > "$BUILD/rootfs/etc/fstab"
# A host resolver may point to its own 127.0.0.53 stub, which does not exist in
# GTC. DHCP fills this regular file with the network-provided DNS servers.
rm -f "$BUILD/rootfs/etc/resolv.conf"
: > "$BUILD/rootfs/etc/resolv.conf"
cat > "$BUILD/rootfs/etc/nsswitch.conf" <<EOF
passwd: files
group: files
hosts: files dns
EOF
mkdir -p "$BUILD/rootfs/etc/fonts"
printf '<?xml version="1.0"?>\n<!DOCTYPE fontconfig SYSTEM "fonts.dtd">\n<fontconfig><cachedir>/var/cache/fontconfig</cachedir></fontconfig>\n' > "$BUILD/rootfs/etc/fonts/local.conf"
dbus-uuidgen > "$BUILD/rootfs/etc/machine-id"

step "initramfs"
rm -rf "$BUILD/initramfs"
mkdir -p "$BUILD/initramfs/dev"
gcc -static -nostdlib -ffreestanding -fno-stack-protector -fno-pic -no-pie -march=x86-64 -mtune=generic -O2 -Wall -Wextra -o "$BUILD/initramfs/init" "$ROOT/initramfs/init.c"
(cd "$BUILD/initramfs" && find . | cpio -o -H newc 2>/dev/null | gzip -9) > "$BUILD/initramfs.cpio.gz"
ls -l "$BUILD/initramfs.cpio.gz"

step "kernel with the initramfs"
cd "$KSRC"
scripts/config --file "$KERNEL/.config" --set-str INITRAMFS_SOURCE "$BUILD/initramfs.cpio.gz"
# Let the startup video be the first GTC graphic displayed.
scripts/config --file "$KERNEL/.config" -d LOGO
scripts/config --file "$KERNEL/.config" -e POWER_SUPPLY -e ACPI_AC -e ACPI_BATTERY
# VirtualBox's default VMSVGA adapter needs vmwgfx; simpledrm is a safe
# fallback for firmware framebuffers on other UEFI machines.
scripts/config --file "$KERNEL/.config" -e DRM_VMWGFX -e SYSFB_SIMPLEFB -e FUSE_FS
# Sound: HDA controllers without their codec parsers enumerate no PCM at all,
# which is why games saw no output device. Cover every common HDA codec,
# AC'97 (older VirtualBox) and USB audio, and keep plenty of PCM minors.
scripts/config --file "$KERNEL/.config" \
    -e SND -e SND_PCM -e SND_DYNAMIC_MINORS \
    -e SND_HDA -e SND_HDA_INTEL -e SND_HDA_GENERIC -e SND_HDA_RECONFIG \
    -e SND_HDA_CODEC_ANALOG -e SND_HDA_CODEC_SIGMATEL -e SND_HDA_CODEC_VIA \
    -e SND_HDA_CODEC_CONEXANT -e SND_HDA_CODEC_SENARYTECH \
    -e SND_HDA_CODEC_CA0110 -e SND_HDA_CODEC_CA0132 \
    -e SND_HDA_CODEC_CMEDIA -e SND_HDA_CODEC_CM9825 -e SND_HDA_CODEC_SI3054 \
    -e SND_HDA_CODEC_REALTEK -e SND_HDA_CODEC_CIRRUS -e SND_HDA_CODEC_HDMI \
    -e SND_HDA_CODEC_HDMI_GENERIC -e SND_HDA_CODEC_HDMI_SIMPLE \
    -e SND_HDA_CODEC_HDMI_INTEL -e SND_HDA_CODEC_HDMI_ATI \
    -e SND_HDA_CODEC_HDMI_NVIDIA -e SND_HDA_CODEC_HDMI_NVIDIA_MCP \
    -e SND_INTEL8X0 -e SND_AC97_CODEC -e SND_USB_AUDIO
# Input: generic HID covers standard USB keyboards and mice; the vendor
# drivers add the special keys, high-resolution wheels and touchpads that
# otherwise look dead. vmmouse helps VirtualBox's PS/2 pointer.
scripts/config --file "$KERNEL/.config" \
    -e HID_GENERIC -e HID_LOGITECH -e HID_LOGITECH_DJ -e HID_LOGITECH_HIDPP \
    -e HID_MICROSOFT -e HID_APPLE -e HID_CHERRY -e HID_CORSAIR \
    -e HID_RAZER -e HID_MULTITOUCH -e HID_ELAN -e HID_WACOM \
    -e HID_PLAYSTATION -e HID_SONY -e HID_NINTENDO -e HID_STEAM \
    -e MOUSE_PS2_VMMOUSE
# Bluetooth HID over GATT needs /dev/uhid. Load the radio drivers after
# switching to the real root so their firmware is available at probe time.
scripts/config --file "$KERNEL/.config" \
    -e BT -e BT_BREDR -e BT_LE -e BT_HIDP -e UHID \
    -m BT_HCIBTUSB -e BT_HCIBTUSB_RTL -e BT_HCIBTUSB_BCM \
    -e BT_HCIBTUSB_MTK -m BT_INTEL_PCIE
# Load Wi-Fi through udev once the real root (with firmware and regdb) is mounted.
scripts/config --file "$KERNEL/.config" --keep-case \
    -e MODULES -e WLAN -e RFKILL -e FW_LOADER -e FW_LOADER_COMPRESS \
    -e FW_LOADER_COMPRESS_XZ -e FW_LOADER_COMPRESS_ZSTD \
    -e CRYPTO_USER_API_HASH -e CRYPTO_USER_API_SKCIPHER -e CRYPTO_SHA1 \
    -e CRYPTO_SHA256 -e CRYPTO_SHA512 -e CRYPTO_MD5 -e CRYPTO_HMAC \
    -e CRYPTO_AES -e CRYPTO_CMAC -e CRYPTO_ECB -e CRYPTO_CBC -e CRYPTO_DES \
    -m CFG80211 -m MAC80211 \
    -e WLAN_VENDOR_INTEL -m IWLWIFI -m IWLDVM -m IWLMVM -m IWLMLD \
    -e WLAN_VENDOR_REALTEK -m RTL8XXXU -m RTW88 \
    -m RTW88_8822BE -m RTW88_8822BU -m RTW88_8822CE -m RTW88_8822CU \
    -m RTW88_8723DE -m RTW88_8723DU -m RTW88_8821CE -m RTW88_8821CU \
    -m RTW88_8812AU -m RTW89 -m RTW89_8851BE -m RTW89_8851BU \
    -m RTW89_8852AE -m RTW89_8852AU -m RTW89_8852BE -m RTW89_8852BU \
    -m RTW89_8852BTE -m RTW89_8852CE -m RTW89_8852CU -m RTW89_8922AE \
    -e WLAN_VENDOR_ATH -m ATH9K -e ATH9K_PCI -m ATH9K_HTC \
    -m ATH10K -m ATH10K_PCI -m MHI_BUS -m QRTR -m QRTR_MHI -m ATH11K -m ATH11K_PCI \
    -m ATH12K \
    -e WLAN_VENDOR_MEDIATEK -m MT7601U -m MT76x0U -m MT76x2U \
    -m MT7615E -m MT7663U -m MT7921E -m MT7921U -m MT7925E -m MT7925U \
    -e WLAN_VENDOR_BROADCOM -m BRCMFMAC -e BRCMFMAC_PCIE -e BRCMFMAC_USB
make O="$KERNEL" olddefconfig >/dev/null
make O="$KERNEL" -j"${GTC_KERNEL_JOBS:-$(nproc)}" bzImage modules
make O="$KERNEL" INSTALL_MOD_PATH="$BUILD/rootfs" INSTALL_MOD_STRIP=1 modules_install
KERNEL_RELEASE=$(make -s O="$KERNEL" kernelrelease)
rm -f "$BUILD/rootfs/lib/modules/$KERNEL_RELEASE/build"

step "rootfs image"
USED=$(du -sB1 "$BUILD/rootfs" | cut -f1)
SIZE=$((USED + USED / 3 + 512 * 1024 * 1024))
SIZE=$(( (SIZE / (64 * 1024 * 1024) + 1) * 64 * 1024 * 1024 ))
rm -f "$BUILD/rootfs.ext4"
truncate -s "$SIZE" "$BUILD/rootfs.ext4"
# mkrootfs copies files as the host user (no root here), so the image would
# store that uid/gid and setuid tools would break for root. unshare -r maps
# the host user to uid 0 inside the namespace, so the image gets root:root.
unshare -r mkfs.ext4 -q -F -L GTCROOT -d "$BUILD/rootfs" "$BUILD/rootfs.ext4"
echo "rootfs.ext4: $(du -h "$BUILD/rootfs.ext4" | cut -f1), $(du -sh "$BUILD/rootfs" | cut -f1) used"


step "EFI boot image"
rm -rf "$BUILD/efi-root" "$BUILD/efi.img"
mkdir -p "$BUILD/efi-root/EFI/BOOT"
cp "$KERNEL/arch/x86/boot/bzImage" "$BUILD/efi-root/EFI/BOOT/BOOTX64.EFI"
truncate -s 64M "$BUILD/efi.img"
mkfs.vfat -F 32 -n GTCESP "$BUILD/efi.img" >/dev/null
mcopy -i "$BUILD/efi.img" -s "$BUILD/efi-root/EFI" ::

step "ISO tree"
rm -rf "$BUILD/iso"
mkdir -p "$BUILD/iso/gtc"
cp "$BUILD/rootfs.ext4" "$BUILD/iso/gtc/"
cp "$KERNEL/arch/x86/boot/bzImage" "$BUILD/iso/gtc/BOOTX64.EFI"
cp "$BUILD/efi.img" "$BUILD/iso/efi.img"
mkdir -p "$BUILD/iso/EFI/BOOT"
cp "$KERNEL/arch/x86/boot/bzImage" "$BUILD/iso/EFI/BOOT/BOOTX64.EFI"
cat > "$BUILD/iso/gtc/README.txt" <<EOF
GTC 1.0 - a console OS for the PC.
Built $(date -u +%Y-%m-%dT%H:%MZ).
Boots UEFI. Local account: Gtc9355 (change it in Ajustes > Cuenta).
EOF

build_iso() {
    local out=$1 volid=$2 extra=$3
    rm -f "$out"
    touch "$BUILD/iso/gtc/INSTALLER"
    if [ "$extra" != "installer" ]; then
        rm -f "$BUILD/iso/gtc/INSTALLER"
    fi
    # Create a real GPT with an EFI System Partition instead of only an
    # El Torito entry: USB image writers require a partition table, and UEFI
    # firmware boots the FAT32 ESP directly when the ISO is written to a stick.
    xorriso -as mkisofs \
        -iso-level 3 -full-iso9660-filenames \
        -volid "$volid" \
        -eltorito-alt-boot -e efi.img -no-emul-boot \
        -efi-boot-part --efi-boot-image \
        -o "$out" "$BUILD/iso" 2>&1 | tail -2
    ls -lh "$out"
}

step "live ISO"
build_iso "$LIVE_ISO" GTCLIVE live

step "installer ISO"
build_iso "$INSTALLER_ISO" GTCINSTALL installer

step "done"
ls -lh "$LIVE_ISO" "$INSTALLER_ISO"
