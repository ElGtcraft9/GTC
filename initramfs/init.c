// Boot GTCROOT or mount the ISO's root image with a writable tmpfs overlay.

typedef unsigned long u64;
typedef long i64;

static i64 sys6(i64 n, i64 a, i64 b, i64 c, i64 d, i64 e, i64 f) {
    register i64 r10 __asm__("r10") = d;
    register i64 r8 __asm__("r8") = e;
    register i64 r9 __asm__("r9") = f;
    i64 ret;
    __asm__ volatile("syscall"
                     : "=a"(ret)
                     : "a"(n), "D"(a), "S"(b), "d"(c), "r"(r10), "r"(r8), "r"(r9)
                     : "rcx", "r11", "memory");
    return ret;
}

#define SYS_read 0
#define SYS_write 1
#define SYS_open 2
#define SYS_close 3
#define SYS_ioctl 16
#define SYS_pread64 17
#define SYS_access 21
#define SYS_nanosleep 35
#define SYS_mkdir 83
#define SYS_chdir 80
#define SYS_chroot 161
#define SYS_mount 165
#define SYS_umount2 166
#define SYS_execve 59

#define O_RDONLY 0
#define O_RDWR 2
#define X_OK 1

#define LOOP_SET_FD 0x4C00
#define LOOP_CTL_GET_FREE 0x4C82

// mount(2) flags
#define MS_RDONLY 1
#define MS_BIND 4096
#define MS_MOVE 8192

static void sleep_ms(i64 ms) {
    i64 ts[2];
    ts[0] = ms / 1000;
    ts[1] = (ms % 1000) * 1000000;
    sys6(SYS_nanosleep, (i64)ts, 0, 0, 0, 0, 0);
}

static u64 str_len(const char *s) {
    u64 n = 0;
    while (s[n])
        n++;
    return n;
}

static void copy_str(char *dst, const char *src, int max) {
    int i = 0;
    while (src[i] && i < max - 1) {
        dst[i] = src[i];
        i++;
    }
    dst[i] = 0;
}

static void append_str(char *dst, const char *src, int max) {
    int len = 0;
    while (dst[len] && len < max)
        len++;
    int i = 0;
    while (src[i] && len + i < max - 1) {
        dst[len + i] = src[i];
        i++;
    }
    dst[len + i] = 0;
}

static void append_num(char *dst, int n, int max) {
    char tmp[16];
    int i = 0;
    if (n == 0) {
        tmp[i++] = '0';
    } else {
        while (n > 0 && i < 15) {
            tmp[i++] = (char)('0' + n % 10);
            n /= 10;
        }
    }
    char rev[16];
    for (int j = 0; j < i; j++)
        rev[j] = tmp[i - 1 - j];
    rev[i] = 0;
    append_str(dst, rev, max);
}

// Where messages go: the console node, and the kernel log when possible, so a
// headless test sees the boot.
static i64 out_fd = 1;
static i64 kmsg_fd = -1;

static void write_str(const char *s) {
    i64 n = (i64)str_len(s);
    if (kmsg_fd >= 0)
        sys6(SYS_write, kmsg_fd, (i64)s, n, 0, 0, 0);
    sys6(SYS_write, out_fd, (i64)s, n, 0, 0, 0);
}

static void msg(const char *s) {
    write_str("GTC: ");
    write_str(s);
    write_str("\n");
}

static void msg_dev(const char *what, const char *dev) {
    write_str("GTC: ");
    write_str(what);
    write_str(dev);
    write_str("\n");
}

static int exists(const char *path) {
    i64 fd = sys6(SYS_open, (i64)path, O_RDONLY, 0, 0, 0, 0);
    if (fd < 0)
        return 0;
    sys6(SYS_close, fd, 0, 0, 0, 0, 0);
    return 1;
}

// The first mount error seen on a device that exists, for the exit code.
static i64 mount_errno;

static int try_mount(const char *dev, const char *where, const char *type) {
    if (!exists(dev))
        return 0;
    i64 ret = sys6(SYS_mount, (i64)dev, (i64)where, (i64)type, MS_RDONLY, 0, 0);
    if (ret == 0)
        return 1;
    if (mount_errno == 0)
        mount_errno = -ret;
    return 0;
}

// Reads the ext4 superblock of `dev` and checks its volume label.
static int has_label(const char *dev, const char *label) {
    i64 fd = sys6(SYS_open, (i64)dev, O_RDONLY, 0, 0, 0, 0);
    if (fd < 0)
        return 0;
    unsigned char sb[1024];
    i64 n = sys6(SYS_pread64, fd, (i64)sb, 1024, 1024, 0, 0);
    sys6(SYS_close, fd, 0, 0, 0, 0, 0);
    if (n != 1024)
        return 0;
    // s_magic at 0x38, s_volume_name (16 bytes) at 0x78.
    if (sb[0x38] != 0x53 || sb[0x39] != 0xEF)
        return 0;
    for (int i = 0; i < 16; i++) {
        unsigned char want = (unsigned char)label[i];
        if (sb[0x78 + i] != want)
            return 0;
        if (want == 0)
            return 1;
    }
    return 1;
}

// Tries every partition name for the whole disks (sda1, vda1, nvme0n1p1, ...).
typedef int (*DevFn)(const char *dev);

static int for_each_partition(DevFn fn) {
    char dev[32];
    static const char *letters[] = {"/dev/sd", "/dev/vd", "/dev/hd", 0};
    for (int p = 0; letters[p]; p++) {
        for (int disk = 0; disk < 16; disk++) {
            for (int part = 1; part <= 8; part++) {
                copy_str(dev, letters[p], 32);
                int len = 0;
                while (dev[len])
                    len++;
                dev[len++] = (char)('a' + disk);
                dev[len++] = (char)('0' + part);
                dev[len] = 0;
                if (fn(dev))
                    return 1;
            }
        }
    }
    for (int disk = 0; disk < 4; disk++) {
        for (int ns = 0; ns < 4; ns++) {
            for (int part = 1; part <= 8; part++) {
                copy_str(dev, "/dev/nvme", 32);
                append_num(dev, disk, 32);
                append_str(dev, "n", 32);
                append_num(dev, ns, 32);
                append_str(dev, "p", 32);
                append_num(dev, part, 32);
                if (fn(dev))
                    return 1;
            }
        }
    }
    for (int disk = 0; disk < 4; disk++) {
        for (int part = 1; part <= 8; part++) {
            copy_str(dev, "/dev/mmcblk", 32);
            append_num(dev, disk, 32);
            append_str(dev, "p", 32);
            append_num(dev, part, 32);
            if (fn(dev))
                return 1;
        }
    }
    return 0;
}

static int try_installed_dev(const char *dev) {
    if (!has_label(dev, "GTCROOT"))
        return 0;
    i64 ret = sys6(SYS_mount, (i64)dev, (i64)"/newroot", (i64)"ext4", 0, 0, 0);
    if (ret == 0) {
        // Older installers labelled the partition before copying the system.
        if (sys6(SYS_access, (i64)"/newroot/sbin/init", X_OK, 0, 0, 0, 0) != 0 ||
            sys6(SYS_access, (i64)"/newroot/usr/bin/horizonos-shell", X_OK, 0, 0, 0, 0) != 0) {
            msg_dev("ignoring incomplete GTC installation on ", dev);
            sys6(SYS_umount2, (i64)"/newroot", 0, 0, 0, 0, 0);
            return 0;
        }
        msg_dev("booting installed GTC from ", dev);
        return 1;
    }
    if (mount_errno == 0)
        mount_errno = -ret;
    return 0;
}

static int find_installed(void) {
    return for_each_partition(try_installed_dev);
}

static int try_iso_dev(const char *dev) {
    if (!try_mount(dev, "/mnt/iso", "iso9660"))
        return 0;
    if (!exists("/mnt/iso/gtc/rootfs.ext4")) {
        sys6(SYS_umount2, (i64)"/mnt/iso", 0, 0, 0, 0, 0);
        return 0;
    }
    msg_dev("booted from ", dev);
    return 1;
}

static int mount_iso(void) {
    // Whole optical/boot devices (sr0, or a virtio disk used as a CD-ROM).
    char dev[32];
    for (int n = 0; n < 16; n++) {
        copy_str(dev, "/dev/sr", 32);
        append_num(dev, n, 32);
        if (try_iso_dev(dev))
            return 1;
    }
    static const char *names[] = {"/dev/vda", "/dev/vdb", "/dev/vdc", "/dev/vdd", "/dev/sda",
                                  "/dev/sdb", "/dev/sdc", "/dev/sdd", "/dev/hda", 0};
    for (int i = 0; names[i]; i++) {
        if (try_iso_dev(names[i]))
            return 1;
    }
    return for_each_partition(try_iso_dev);
}

static int set_up_loop(const char *image, char *dev_out) {
    i64 img = sys6(SYS_open, (i64)image, O_RDONLY, 0, 0, 0, 0);
    if (img < 0) {
        msg("no rootfs image on the boot medium");
        return -1;
    }
    i64 ctl = sys6(SYS_open, (i64)"/dev/loop-control", O_RDWR, 0, 0, 0, 0);
    if (ctl < 0) {
        msg("no loop-control");
        return -1;
    }
    i64 n = sys6(SYS_ioctl, ctl, LOOP_CTL_GET_FREE, 0, 0, 0, 0);
    sys6(SYS_close, ctl, 0, 0, 0, 0, 0);
    if (n < 0) {
        msg("no free loop device");
        return -1;
    }
    copy_str(dev_out, "/dev/loop", 32);
    append_num(dev_out, (int)n, 32);
    i64 loop = sys6(SYS_open, (i64)dev_out, O_RDWR, 0, 0, 0, 0);
    if (loop < 0) {
        msg("cannot open the loop device");
        return -1;
    }
    if (sys6(SYS_ioctl, loop, LOOP_SET_FD, img, 0, 0, 0) < 0) {
        msg("LOOP_SET_FD failed");
        return -1;
    }
    sys6(SYS_close, img, 0, 0, 0, 0, 0);
    return 0;
}

int main(void) {
    sys6(SYS_mkdir, (i64)"/proc", 0755, 0, 0, 0, 0);
    sys6(SYS_mkdir, (i64)"/sys", 0755, 0, 0, 0, 0);
    sys6(SYS_mkdir, (i64)"/dev", 0755, 0, 0, 0, 0);
    sys6(SYS_mount, (i64)"proc", (i64)"/proc", (i64)"proc", 0, 0, 0);
    sys6(SYS_mount, (i64)"sysfs", (i64)"/sys", (i64)"sysfs", 0, 0, 0);
    sys6(SYS_mount, (i64)"devtmpfs", (i64)"/dev", (i64)"devtmpfs", 0, 0, 0);
    // The kernel may hand us no stdio at all: talk to the console directly.
    i64 console = sys6(SYS_open, (i64)"/dev/console", O_RDWR, 0, 0, 0, 0);
    if (console >= 0)
        out_fd = console;
    kmsg_fd = sys6(SYS_open, (i64)"/dev/kmsg", O_RDWR, 0, 0, 0, 0);
    sys6(SYS_mkdir, (i64)"/mnt", 0755, 0, 0, 0, 0);
    sys6(SYS_mkdir, (i64)"/mnt/iso", 0755, 0, 0, 0, 0);
    sys6(SYS_mkdir, (i64)"/lower", 0755, 0, 0, 0, 0);
    sys6(SYS_mkdir, (i64)"/run", 0755, 0, 0, 0, 0);
    sys6(SYS_mkdir, (i64)"/newroot", 0755, 0, 0, 0, 0);

    static const char *argv_live[] = {"/sbin/init", 0};
    const char *installer = 0;
    const char *media = 0;

    // An installed GTC disk boots straight from its GTCROOT partition, even
    // when the installation medium is still attached. USB storage may take a
    // moment to enumerate after the kernel starts init, so retry for up to 15 s.
    int installed = 0;
    int mounted = 0;
    for (int attempt = 0; attempt < 150; attempt++) {
        mount_errno = 0;
        if (find_installed()) {
            installed = 1;
            break;
        }
        if (mount_iso()) {
            mounted = 1;
            break;
        }
        if (attempt != 149)
            sleep_ms(100);
    }
    if (!installed) {
        if (!mounted) {
            msg("no installed GTC root and no boot medium found");
            // 100 + errno names the kernel's reason in the panic line.
            return mount_errno ? 100 + (int)(mount_errno & 0x7f) : 11;
        }
        char loop_dev[32];
        if (set_up_loop("/mnt/iso/gtc/rootfs.ext4", loop_dev) < 0)
            return 12;
        if (sys6(SYS_mount, (i64)loop_dev, (i64)"/lower", (i64)"ext4", MS_RDONLY, 0, 0) != 0) {
            msg_dev("cannot mount ", loop_dev);
            return 13;
        }

        // A writable overlay in RAM: the live system can write, the ISO stays
        // read-only.
        if (sys6(SYS_mount, (i64)"tmpfs", (i64)"/run", (i64)"tmpfs", 0, (i64)"mode=0755", 0) != 0) {
            msg("tmpfs /run failed");
            return 14;
        }
        sys6(SYS_mkdir, (i64)"/run/upper", 0755, 0, 0, 0, 0);
        sys6(SYS_mkdir, (i64)"/run/work", 0755, 0, 0, 0, 0);
        if (sys6(SYS_mount, (i64)"overlay", (i64)"/newroot", (i64)"overlay", 0,
                 (i64)"lowerdir=/lower,upperdir=/run/upper,workdir=/run/work", 0) != 0) {
            msg("overlay mount failed");
            return 15;
        }
        sys6(SYS_mkdir, (i64)"/newroot/media", 0755, 0, 0, 0, 0);
        sys6(SYS_mkdir, (i64)"/newroot/media/gtc-install", 0755, 0, 0, 0, 0);
        // The installer reads rootfs.ext4 and BOOTX64.EFI from the medium.
        if (sys6(SYS_mount, (i64)"/mnt/iso", (i64)"/newroot/media/gtc-install", 0, MS_BIND, 0, 0) ==
            0)
            media = "/media/gtc-install";
        if (exists("/mnt/iso/gtc/INSTALLER"))
            installer = "1";
    }

    sys6(SYS_mkdir, (i64)"/newroot/proc", 0555, 0, 0, 0, 0);
    sys6(SYS_mkdir, (i64)"/newroot/sys", 0555, 0, 0, 0, 0);
    sys6(SYS_mkdir, (i64)"/newroot/dev", 0755, 0, 0, 0, 0);
    sys6(SYS_mount, (i64)"/proc", (i64)"/newroot/proc", 0, MS_MOVE, 0, 0);
    sys6(SYS_mount, (i64)"/sys", (i64)"/newroot/sys", 0, MS_MOVE, 0, 0);
    sys6(SYS_mount, (i64)"/dev", (i64)"/newroot/dev", 0, MS_MOVE, 0, 0);

    if (sys6(SYS_chroot, (i64)"/newroot", 0, 0, 0, 0, 0) != 0 ||
        sys6(SYS_chdir, (i64)"/", 0, 0, 0, 0, 0) != 0) {
        msg("chroot failed");
        return 16;
    }
    const char *env_use[8];
    int e = 0;
    env_use[e++] = "PATH=/usr/local/bin:/usr/bin:/usr/sbin:/bin:/sbin";
    env_use[e++] = "HOME=/root";
    env_use[e++] = "TERM=linux";
    char env_media[96];
    if (installer)
        env_use[e++] = "GTC_INSTALLER=1";
    if (media) {
        copy_str(env_media, "GTC_INSTALL_MEDIA=", 96);
        append_str(env_media, media, 96);
        env_use[e++] = env_media;
    }
    env_use[e] = 0;
    sys6(SYS_execve, (i64)"/sbin/init", (i64)argv_live, (i64)env_use, 0, 0, 0);
    msg("/sbin/init failed");
    return 17;
}

__attribute__((naked, noreturn)) void _start(void) {
    __asm__ volatile(
        "xor %rbp, %rbp\n"
        "and $-16, %rsp\n"
        "call main\n"
        "mov %eax, %edi\n"
        "mov $60, %eax\n" // exit
        "syscall\n");
}

// GCC may still emit these for small initialisations.
void *memset(void *d, int c, u64 n) {
    unsigned char *p = d;
    while (n--)
        *p++ = (unsigned char)c;
    return d;
}
void *memcpy(void *d, const void *s, u64 n) {
    unsigned char *a = d;
    const unsigned char *b = s;
    while (n--)
        *a++ = *b++;
    return d;
}
