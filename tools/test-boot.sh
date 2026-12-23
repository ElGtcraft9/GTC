#!/bin/bash
# Builds a small test ISO with the real boot chain (EFI stub kernel, initramfs,
# loop-mounted rootfs, overlay) and boots it in QEMU.
# INIT_MODE=smoke (default): the rootfs init prints a marker and powers off.
# INIT_MODE=shell: the rootfs init runs the HorizonOS shell.
set -euo pipefail
ROOT=/run/media/gt/ADATA/horizonos
BUILD=$ROOT/build
KSRC=/run/media/gt/ADATA/linux-master
KERNEL=$BUILD/kernel
TOOLS=$ROOT/tools
MODE=${INIT_MODE:-smoke}
export PATH=$TOOLS/bc/usr/bin:$PATH

echo "== test rootfs ($MODE) =="
rm -rf "$BUILD/test-rootfs"
cp -a "$BUILD/rootfs-check" "$BUILD/test-rootfs"
cp -a "$ROOT/rootfs-overlay/etc/." "$BUILD/test-rootfs/etc/"
mkdir -p "$BUILD/test-rootfs/usr/bin" "$BUILD/test-rootfs/var/lib/horizonos"
if [ "$MODE" = shell ]; then
    install -m 0755 "$ROOT/shell/target/release/horizonos-shell" "$BUILD/test-rootfs/usr/bin/horizonos-shell"
    cat > "$BUILD/test-rootfs/sbin/init" <<'EOF'
#!/bin/bash
mount -t proc proc /proc
mount -t sysfs sys /sys
mount -t devtmpfs dev /dev
echo "HORIZONOS SHELL TEST" > /dev/console
exec /usr/bin/horizonos-shell
EOF
else
    cat > "$BUILD/test-rootfs/sbin/init" <<'EOF'
#!/bin/bash
mount -t proc proc /proc
mount -t sysfs sys /sys
mount -t devtmpfs dev /dev
echo "HORIZONOS SMOKE OK" > /dev/console
echo "uname: $(uname -a)" > /dev/console
echo "bash: $(/usr/bin/bash --version | head -1)" > /dev/console
echo "cage: $(ls -l /usr/bin/cage)" > /dev/console
echo "HORIZONOS POWEROFF" > /dev/console
poweroff -f
EOF
fi
chmod +x "$BUILD/test-rootfs/sbin/init"
ldconfig -r "$BUILD/test-rootfs" 2>/dev/null || true

echo "== rootfs image =="
USED=$(du -sB1 "$BUILD/test-rootfs" | cut -f1)
SIZE=$((USED + USED / 3 + 256 * 1024 * 1024))
rm -f "$BUILD/test-rootfs.ext4"
truncate -s "$SIZE" "$BUILD/test-rootfs.ext4"
mkfs.ext4 -q -F -L HORIZONOSTEST -d "$BUILD/test-rootfs" "$BUILD/test-rootfs.ext4"

echo "== initramfs =="
rm -rf "$BUILD/test-initramfs"
mkdir -p "$BUILD/test-initramfs/dev"
gcc -static -nostdlib -ffreestanding -fno-stack-protector -fno-pic -no-pie -march=x86-64 -mtune=generic -O2 -o "$BUILD/test-initramfs/init" "$ROOT/initramfs/init.c"
(cd "$BUILD/test-initramfs" && find . | cpio -o -H newc 2>/dev/null | gzip -9) > "$BUILD/test-initramfs.cpio.gz"

echo "== kernel =="
cd "$KSRC"
scripts/config --file "$KERNEL/.config" --set-str INITRAMFS_SOURCE "$BUILD/test-initramfs.cpio.gz"
make O="$KERNEL" olddefconfig >/dev/null
make O="$KERNEL" -j"$(nproc)" bzImage 2>&1 | tail -1

echo "== EFI image =="
rm -rf "$BUILD/test-efi-root" "$BUILD/test-efi.img"
mkdir -p "$BUILD/test-efi-root/EFI/BOOT"
cp "$KERNEL/arch/x86/boot/bzImage" "$BUILD/test-efi-root/EFI/BOOT/BOOTX64.EFI"
truncate -s 48M "$BUILD/test-efi.img"
mkfs.vfat -F 32 -n HORIZONTEST "$BUILD/test-efi.img" >/dev/null
mcopy -i "$BUILD/test-efi.img" -s "$BUILD/test-efi-root/EFI" ::

echo "== ISO =="
rm -rf "$BUILD/test-iso"
mkdir -p "$BUILD/test-iso/horizonos"
cp "$BUILD/test-rootfs.ext4" "$BUILD/test-iso/horizonos/rootfs.ext4"
cp "$BUILD/test-efi.img" "$BUILD/test-iso/efi.img"
rm -f "$BUILD/HorizonOS-test.iso"
xorriso -as mkisofs -iso-level 3 -full-iso9660-filenames -volid HORIZONOSTEST \
    -eltorito-alt-boot -e efi.img -no-emul-boot -isohybrid-gpt-basdat \
    -o "$BUILD/HorizonOS-test.iso" "$BUILD/test-iso" 2>&1 | tail -1

echo "== QEMU =="
"$TOOLS/boot-test.sh" "$BUILD/HorizonOS-test.iso" 35 60
