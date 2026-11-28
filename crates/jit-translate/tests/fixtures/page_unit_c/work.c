/* E4-T40c2 recorded block set: ordinary compiled code for the page-unit differential test.
 * Freestanding, no FP, no libc: integer work over a buffer the caller passes. Built by build.sh. */
typedef unsigned long u64;
typedef long i64;
typedef unsigned int u32;
typedef unsigned char u8;

/* Functions on their own pages: calls between them leave a unit's page. */
#define PAGED __attribute__((noinline, aligned(4096)))
#define OWN __attribute__((noinline))

PAGED static u32 crc32(const u8 *p, u64 n) {
    u32 c = 0xFFFFFFFFu;
    for (u64 i = 0; i < n; i++) {
        c ^= p[i];
        for (int k = 0; k < 8; k++) c = (c >> 1) ^ (0xEDB88320u & -(c & 1));
    }
    return ~c;
}

OWN static void isort(u32 *a, int n) {
    for (int i = 1; i < n; i++) {
        u32 v = a[i];
        int j = i - 1;
        while (j >= 0 && a[j] > v) { a[j + 1] = a[j]; j--; }
        a[j + 1] = v;
    }
}

OWN static int utoa(u64 v, char *out, unsigned base) {
    char tmp[24];
    int n = 0;
    do { u64 d = v % base; tmp[n++] = (char)(d < 10 ? '0' + d : 'a' + d - 10); v /= base; } while (v);
    for (int i = 0; i < n; i++) out[i] = tmp[n - 1 - i];
    out[n] = 0;
    return n;
}

OWN static i64 sdiv_mix(i64 a, i64 b) {
    if (b == 0) b = 7;
    return a / b + a % b + (i64)((unsigned __int128)(u64)a * (u64)b >> 64);
}

/* A tiny stack machine with a switch dispatch (the shape of a bytecode interpreter). */
PAGED static i64 vm(const u8 *code, int n, i64 *stack) {
    int sp = 0;
    for (int pc = 0; pc < n; pc++) {
        u8 op = code[pc];
        switch (op & 7) {
        case 0: stack[sp++] = op >> 3; break;
        case 1: if (sp > 1) { sp--; stack[sp - 1] += stack[sp]; } break;
        case 2: if (sp > 1) { sp--; stack[sp - 1] *= stack[sp] | 1; } break;
        case 3: if (sp > 0) stack[sp - 1] ^= stack[sp - 1] << 7; break;
        case 4: if (sp > 1) { sp--; stack[sp - 1] = sdiv_mix(stack[sp - 1], stack[sp]); } break;
        case 5: if (sp > 0) stack[sp - 1] = (i64)((u64)stack[sp - 1] >> 3); break;
        case 6: if (sp < 60) { stack[sp] = sp ? stack[sp - 1] : 1; sp++; } break;
        default: if (sp > 0) sp--; break;
        }
        if (sp >= 60) sp = 59;
    }
    return sp ? stack[sp - 1] : 0;
}

OWN static void bytecopy(u8 *d, const u8 *s, u64 n) {
    for (u64 i = 0; i < n; i++) d[i] = s[i];
}

/* buf: 12 KiB. Returns a checksum; leaves results in the buffer. */
u64 work(u8 *buf) {
    u32 *words = (u32 *)(buf + 4096);
    i64 *stack = (i64 *)(buf + 8192);
    u64 acc = crc32(buf, 1024);
    for (int i = 0; i < 48; i++) words[i] = (u32)(acc * (i + 1) ^ (acc >> (i & 31)));
    isort(words, 48);
    acc += words[0] + words[47];
    char *text = (char *)(buf + 6144);
    int len = utoa(acc, text, 10);
    len += utoa(acc * 2654435761u, text + len, 16);
    acc ^= vm(buf + 2048, 256, stack);
    bytecopy(buf + 1024, buf + 2048 + (acc & 255), 512);
    buf[acc & 1023] ^= (u8)len;
    return acc;
}
