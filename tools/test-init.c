// Test-only initramfs init: boots /dev/root (9p share) and runs /sbin/init.
typedef unsigned long u64;
typedef long i64;
static i64 sys6(i64 n, i64 a, i64 b, i64 c, i64 d, i64 e, i64 f) {
    register i64 r10 __asm__("r10") = d;
    register i64 r8 __asm__("r8") = e;
    register i64 r9 __asm__("r9") = f;
    i64 ret;
    __asm__ volatile("syscall" : "=a"(ret) : "a"(n), "D"(a), "S"(b), "d"(c), "r"(r10), "r"(r8), "r"(r9) : "rcx", "r11", "memory");
    return ret;
}
static i64 out=1;
static void w(const char *s) { i64 n=0; while(s[n]) n++; sys6(1,out,(i64)s,n,0,0,0); }
static void wn(const char *label, i64 v) { char buf[64]; int i=0; while(label[i]){buf[i]=label[i];i++;} if(v<0)buf[i++]='-',v=-v; char t[24]; int j=0; if(v==0)t[j++]='0'; while(v>0){t[j++]=(char)('0'+v%10);v/=10;} while(j>0)buf[i++]=t[--j]; buf[i++]='\n'; buf[i]=0; w(buf); }
int main(void) {
    sys6(83, (i64)"/proc", 0755, 0,0,0,0); sys6(83, (i64)"/sys", 0755, 0,0,0,0);
    sys6(83, (i64)"/dev", 0755, 0,0,0,0); sys6(83, (i64)"/newroot", 0755, 0,0,0,0);
    sys6(165, (i64)"proc", (i64)"/proc", (i64)"proc", 0,0,0);
    sys6(165, (i64)"sysfs", (i64)"/sys", (i64)"sysfs", 0,0,0);
    sys6(165, (i64)"devtmpfs", (i64)"/dev", (i64)"devtmpfs", 0,0,0);
    i64 c = sys6(2, (i64)"/dev/console", 2, 0,0,0,0); if (c>=0) out=c;
    w("GTC TEST INIT\n");
    i64 r = sys6(165, (i64)"root", (i64)"/newroot", (i64)"9p", 0, (i64)"trans=virtio,version=9p2000.L,msize=512000,cache=loose", 0);
    if (r != 0) { w("9p mount failed\n"); return 1; }
    w("9p mounted\n");
    wn("mkdir dev ", sys6(83, (i64)"/newroot/dev", 0755, 0,0,0,0));
    sys6(83, (i64)"/newroot/proc", 0755, 0,0,0,0);
    sys6(83, (i64)"/newroot/sys", 0755, 0,0,0,0);
    sys6(83, (i64)"/newroot/run", 0755, 0,0,0,0);
    sys6(83, (i64)"/newroot/tmp", 0777, 0,0,0,0);
    wn("mount proc ", sys6(165, (i64)"proc", (i64)"/newroot/proc", (i64)"proc", 0, 0, 0));
    wn("mount sys ", sys6(165, (i64)"sysfs", (i64)"/newroot/sys", (i64)"sysfs", 0, 0, 0));
    wn("mount dev ", sys6(165, (i64)"devtmpfs", (i64)"/newroot/dev", (i64)"devtmpfs", 0, 0, 0));
    wn("mount run ", sys6(165, (i64)"tmpfs", (i64)"/newroot/run", (i64)"tmpfs", 0, (i64)"mode=0755", 0));
    wn("mount tmp ", sys6(165, (i64)"tmpfs", (i64)"/newroot/tmp", (i64)"tmpfs", 0, (i64)"mode=1777", 0));
    if (sys6(161, (i64)"/newroot", 0,0,0,0,0) != 0) { w("chroot failed\n"); return 2; }
    sys6(80, (i64)"/", 0,0,0,0,0);
    static const char *argv[] = {"/sbin/init", 0};
    static const char *envp[] = {"PATH=/usr/local/bin:/usr/bin:/usr/sbin:/bin:/sbin", "HOME=/root", "TERM=linux", "GTC_TEST=1", 0};
    sys6(59, (i64)argv[0], (i64)argv, (i64)envp, 0,0,0);
    w("exec failed\n");
    return 3;
}
__attribute__((naked,noreturn)) void _start(void) {
    __asm__ volatile("xor %rbp, %rbp\n and $-16, %rsp\n call main\n mov %eax, %edi\n mov $60, %eax\n syscall\n");
}
void *memset(void *d,int c,u64 n){unsigned char *p=d;while(n--)*p++=(unsigned char)c;return d;}
void *memcpy(void *d,const void *s,u64 n){unsigned char *a=d;const unsigned char *b=s;while(n--)*a++=*b++;return d;}
