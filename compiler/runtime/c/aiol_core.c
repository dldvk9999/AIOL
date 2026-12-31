/* AIOL C runtime: values, reference counting, collections, strings, show.
 * The compiler emits this file, the platform layer and the program as one
 * translation unit. Values are 16-byte `AV`s; heap values are reference
 * counted and copied on write, which gives AIOL its value semantics. */
#if defined(__linux__) && !defined(_GNU_SOURCE)
#define _GNU_SOURCE
#endif
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <setjmp.h>
#include <errno.h>
#include <time.h>

/* K_TOMB marks a removed map slot (never a value; see map_del). */
/* K_BYTES is an AStr that holds any bytes (Str holds valid UTF-8). */
enum { K_UNIT, K_BOOL, K_INT, K_FLOAT, K_NONE, K_TOMB, K_STR, K_LIST, K_MAP, K_SET, K_REC, K_CLO, K_DEC, K_BYTES };
#define ADT_TUPLE (-1)
#define ADT_RESULT (-2)
#define ADT_NET (-3)

typedef struct AObj { int64_t rc; } AObj;
typedef struct AV { int32_t k; int32_t pad; union { int64_t i; double f; AObj* o; } u; } AV;
typedef struct AStr { int64_t rc; int64_t len; char d[]; } AStr;
typedef struct AList { int64_t rc; int64_t len, cap; AV* items; } AList;
/* Insertion-ordered hash map; a set has vals == NULL. */
/* `len` slots, `dead` of them removed (K_TOMB keys) until the next compaction: removing is O(1)
   amortized and keeps the insertion order. MAP() gives a compacted map; MAP_RAW() is for the few
   operations that work around removed slots (find, put, remove, len). */
typedef struct AMap { int64_t rc; int64_t len, cap; AV* keys; AV* vals; int64_t* idx; int64_t icap; int64_t dead; } AMap;
typedef struct ARec { int64_t rc; int32_t adt, tag; int64_t n; AV f[]; } ARec;
typedef AV (*AFnPtr)(AV* caps, AV* args);
typedef struct AClo { int64_t rc; AFnPtr fn; int64_t n; AV caps[]; } AClo;

#define AV_UNIT ((AV){.k = K_UNIT})
#define AV_NONE ((AV){.k = K_NONE})
#define AV_INT(x) ((AV){.k = K_INT, .u.i = (int64_t)(x)})
#define AV_FLOAT(x) ((AV){.k = K_FLOAT, .u.f = (double)(x)})
#define AV_BOOL(x) ((AV){.k = K_BOOL, .u.i = (x) ? 1 : 0})
#define IS_HEAP(v) ((v).k >= K_STR)
#define STR(v) ((AStr*)(v).u.o)
#define LIST(v) ((AList*)(v).u.o)
#define MAP_RAW(v) ((AMap*)(v).u.o)
static AMap* map_live(AMap* m);
#define MAP(v) map_live(MAP_RAW(v))
#define REC(v) ((ARec*)(v).u.o)
#define CLO(v) ((AClo*)(v).u.o)
#define IMMORTAL ((int64_t)1 << 60)

/* ---- type descriptors and ADT tables (emitted by the compiler) ---- */
enum { TD_INT, TD_FLOAT, TD_BOOL, TD_STR, TD_BYTES, TD_DECIMAL, TD_UNIT, TD_DYN, TD_OPT, TD_LIST, TD_SET, TD_MAP, TD_TUPLE, TD_RESULT, TD_FN, TD_RECORD, TD_ENUM, TD_OPAQUE, TD_UNION };
typedef struct ATd { int k; int a, b; int n; const int* ts; int adt; } ATd;
typedef struct AAdtVar { const char* name; int n; const char* const* fields; } AAdtVar;
typedef struct AAdt { const char* name; const char* qual; int is_enum; int nfields; const char* const* fields; int nvars; const AAdtVar* vars; } AAdt;

static const ATd* g_tds;
static const AAdt* g_adts;
static int g_nadts;
static int g_argc;
static char** g_argv;

static void aiol_free(AV v);
static void aiol_panic(const char* msg);
static AV aiol_show(AV v, int td);

static inline AV aiol_rt(AV v) {
  if (IS_HEAP(v)) v.u.o->rc++;
  return v;
}
/* Move a value out of a temporary (it is not read again): no reference is added, so a
   value taken out of its container stays uniquely owned and is changed in place. */
static inline AV aiol_take(AV* p) {
  AV v = *p;
  *p = AV_UNIT;
  return v;
}
static inline void aiol_release(AV v) {
  if (IS_HEAP(v) && --v.u.o->rc == 0) aiol_free(v);
}

static void* xmalloc(size_t n) {
  void* p = malloc(n ? n : 1);
  if (!p) { fputs("panic: out of memory\n", stderr); exit(101); }
  return p;
}
static void* xrealloc(void* p, size_t n) {
  p = realloc(p, n ? n : 1);
  if (!p) { fputs("panic: out of memory\n", stderr); exit(101); }
  return p;
}

static void aiol_free(AV v) {
  switch (v.k) {
    case K_STR: break;
    case K_LIST: {
      AList* l = LIST(v);
      for (int64_t i = 0; i < l->len; i++) aiol_release(l->items[i]);
      free(l->items);
      break;
    }
    case K_MAP: case K_SET: {
      AMap* m = MAP_RAW(v);
      for (int64_t i = 0; i < m->len; i++) {
        aiol_release(m->keys[i]);
        if (m->vals) aiol_release(m->vals[i]);
      }
      free(m->keys); free(m->vals); free(m->idx);
      break;
    }
    case K_REC: {
      ARec* r = REC(v);
      for (int64_t i = 0; i < r->n; i++) aiol_release(r->f[i]);
      break;
    }
    case K_CLO: {
      AClo* c = CLO(v);
      for (int64_t i = 0; i < c->n; i++) aiol_release(c->caps[i]);
      break;
    }
  }
  free(v.u.o);
}

/* ---------------------------------------------------------------- strings */
static AV aiol_str_new(const char* s, int64_t len) {
  AStr* p = xmalloc(sizeof(AStr) + (size_t)len + 1);
  p->rc = 1;
  p->len = len;
  if (len) memcpy(p->d, s, (size_t)len);
  p->d[len] = 0;
  return (AV){.k = K_STR, .u.o = (AObj*)p};
}
static AV aiol_str_lit(const char* s, int64_t len) {
  AV v = aiol_str_new(s, len);
  v.u.o->rc = IMMORTAL;
  return v;
}
static AV aiol_cstr(const char* s) { return aiol_str_new(s, (int64_t)strlen(s)); }
static AV aiol_bytes_new(const char* s, int64_t len) {
  AV v = aiol_str_new(s, len);
  v.k = K_BYTES;
  return v;
}

typedef struct SB { char* d; int64_t len, cap; } SB;
static void sb_grow(SB* b, int64_t extra) {
  if (b->len + extra + 1 > b->cap) {
    int64_t c = b->cap ? b->cap * 2 : 64;
    while (c < b->len + extra + 1) c *= 2;
    b->d = xrealloc(b->d, (size_t)c);
    b->cap = c;
  }
}
static void sb_add(SB* b, const char* s, int64_t n) {
  sb_grow(b, n);
  memcpy(b->d + b->len, s, (size_t)n);
  b->len += n;
}
static void sb_puts(SB* b, const char* s) { sb_add(b, s, (int64_t)strlen(s)); }
static void sb_putc(SB* b, char c) { sb_add(b, &c, 1); }
static AV sb_done(SB* b) {
  AV v = aiol_str_new(b->d ? b->d : "", b->len);
  free(b->d);
  return v;
}
static void sb_utf8(SB* b, uint32_t c) {
  char t[4];
  if (c < 0x80) { t[0] = (char)c; sb_add(b, t, 1); }
  else if (c < 0x800) { t[0] = (char)(0xC0 | (c >> 6)); t[1] = (char)(0x80 | (c & 0x3F)); sb_add(b, t, 2); }
  else if (c < 0x10000) { t[0] = (char)(0xE0 | (c >> 12)); t[1] = (char)(0x80 | ((c >> 6) & 0x3F)); t[2] = (char)(0x80 | (c & 0x3F)); sb_add(b, t, 3); }
  else { t[0] = (char)(0xF0 | (c >> 18)); t[1] = (char)(0x80 | ((c >> 12) & 0x3F)); t[2] = (char)(0x80 | ((c >> 6) & 0x3F)); t[3] = (char)(0x80 | (c & 0x3F)); sb_add(b, t, 4); }
}
/* A Str from outside bytes (stdin, files, args, env): every ill-formed UTF-8 sequence becomes
   U+FFFD, the way the JS runtime (WHATWG decoding) does, so Str is always valid UTF-8. */
static AV aiol_text(const char* s, int64_t len) {
  const unsigned char* u = (const unsigned char*)s;
  int64_t i = 0;
  while (i < len && u[i] < 0x80) i++;
  if (i == len) return aiol_str_new(s, len);
  SB b = {0};
  sb_add(&b, s, i);
  while (i < len) {
    unsigned c = u[i];
    if (c < 0x80) { sb_putc(&b, (char)c); i++; continue; }
    int need = 0;
    unsigned lo = 0x80, hi = 0xBF;
    if (c >= 0xC2 && c <= 0xDF) need = 1;
    else if (c >= 0xE0 && c <= 0xEF) { need = 2; if (c == 0xE0) lo = 0xA0; if (c == 0xED) hi = 0x9F; }
    else if (c >= 0xF0 && c <= 0xF4) { need = 3; if (c == 0xF0) lo = 0x90; if (c == 0xF4) hi = 0x8F; }
    int64_t j = i + 1;
    int k = 0;
    while (k < need && j < len && u[j] >= lo && u[j] <= hi) { lo = 0x80; hi = 0xBF; j++; k++; }
    if (need && k == need) sb_add(&b, s + i, j - i);
    else sb_utf8(&b, 0xFFFD);
    i = j; /* a byte that broke a sequence starts the next one */
  }
  return sb_done(&b);
}
static AV sb_done_bytes(SB* b) {
  AV v = aiol_bytes_new(b->d ? b->d : "", b->len);
  free(b->d);
  return v;
}
static AV sb_done_text(SB* b) {
  AV v = aiol_text(b->d ? b->d : "", b->len);
  free(b->d);
  return v;
}
/* Decode one code point at s[*i]; advances *i. */
static uint32_t utf8_next(const char* s, int64_t len, int64_t* i) {
  const unsigned char* u = (const unsigned char*)s;
  uint32_t c = u[*i];
  int n = c < 0x80 ? 1 : c < 0xE0 ? 2 : c < 0xF0 ? 3 : 4;
  if (*i + n > len) n = 1;
  if (n == 1) { *i += 1; return c; }
  c &= n == 2 ? 0x1F : n == 3 ? 0x0F : 0x07;
  for (int k = 1; k < n; k++) c = (c << 6) | (u[*i + k] & 0x3F);
  *i += n;
  return c;
}
static int64_t utf8_count(const char* s, int64_t len) {
  int64_t n = 0;
  for (int64_t i = 0; i < len; i++) if (((unsigned char)s[i] & 0xC0) != 0x80) n++;
  return n;
}
/* Byte offset of code point index `ci` (clamped). */
static int64_t utf8_offset(const char* s, int64_t len, int64_t ci) {
  int64_t i = 0, n = 0;
  while (i < len && n < ci) { utf8_next(s, len, &i); n++; }
  return i;
}

/* ---------------------------------------------------------------- numbers */
static void fmt_float(double f, char* out, size_t cap) {
  if (isnan(f)) { snprintf(out, cap, "NaN"); return; }
  if (isinf(f)) { snprintf(out, cap, f > 0 ? "inf" : "-inf"); return; }
  if (f == floor(f) && fabs(f) < 1e21) {
    if (f == 0 && signbit(f)) snprintf(out, cap, "-0.0");
    else snprintf(out, cap, "%.0f.0", f);
    return;
  }
  char buf[64];
  int p;
  for (p = 1; p <= 17; p++) {
    snprintf(buf, sizeof buf, "%.*e", p - 1, f);
    if (strtod(buf, NULL) == f) break;
  }
  /* buf: [-]d[.ddd]e[+-]xx → JS Number.prototype.toString layout */
  char digits[32];
  int nd = 0, neg = 0;
  const char* q = buf;
  if (*q == '-') { neg = 1; q++; }
  while (*q && *q != 'e') { if (*q != '.') digits[nd++] = *q; q++; }
  digits[nd] = 0;
  int exp = atoi(q + 1);
  while (nd > 1 && digits[nd - 1] == '0') digits[--nd] = 0;
  char* o = out;
  size_t left = cap;
#define PUT(...) do { int w_ = snprintf(o, left, __VA_ARGS__); if (w_ > 0 && (size_t)w_ < left) { o += w_; left -= (size_t)w_; } } while (0)
  if (neg) PUT("-");
  int n = exp + 1;
  if (n > 0 && n <= 21) {
    if (nd <= n) { PUT("%s", digits); for (int i = nd; i < n; i++) PUT("0"); }
    else { PUT("%.*s.%s", n, digits, digits + n); }
  } else if (n <= 0 && n > -6) {
    PUT("0.");
    for (int i = 0; i < -n; i++) PUT("0");
    PUT("%s", digits);
  } else {
    if (nd == 1) PUT("%c", digits[0]);
    else PUT("%c.%s", digits[0], digits + 1);
    PUT("e%d", n - 1);
  }
#undef PUT
}

static AV aiol_iadd(AV a, AV b) { int64_t r; if (__builtin_add_overflow(a.u.i, b.u.i, &r)) aiol_panic("integer overflow"); return AV_INT(r); }
static AV aiol_isub(AV a, AV b) { int64_t r; if (__builtin_sub_overflow(a.u.i, b.u.i, &r)) aiol_panic("integer overflow"); return AV_INT(r); }
static AV aiol_imul(AV a, AV b) { int64_t r; if (__builtin_mul_overflow(a.u.i, b.u.i, &r)) aiol_panic("integer overflow"); return AV_INT(r); }
static AV aiol_idiv(AV a, AV b) {
  if (b.u.i == 0) aiol_panic("division by zero");
  if (a.u.i == INT64_MIN && b.u.i == -1) aiol_panic("integer overflow");
  return AV_INT(a.u.i / b.u.i);
}
static AV aiol_irem(AV a, AV b) {
  if (b.u.i == 0) aiol_panic("division by zero");
  if (b.u.i == -1) return AV_INT(0);
  return AV_INT(a.u.i % b.u.i);
}
static AV aiol_ineg(AV a) { if (a.u.i == INT64_MIN) aiol_panic("integer overflow"); return AV_INT(-a.u.i); }

/* ---------------------------------------------------------------- lists */
static AV aiol_list_new(int64_t cap) {
  AList* l = xmalloc(sizeof(AList));
  l->rc = 1;
  l->len = 0;
  l->cap = cap;
  l->items = xmalloc(sizeof(AV) * (size_t)(cap ? cap : 1));
  return (AV){.k = K_LIST, .u.o = (AObj*)l};
}
/* Takes ownership of x. */
static void list_push_owned(AV l, AV x) {
  AList* p = LIST(l);
  if (p->len == p->cap) {
    p->cap = p->cap ? p->cap * 2 : 4;
    p->items = xrealloc(p->items, sizeof(AV) * (size_t)p->cap);
  }
  p->items[p->len++] = x;
}
static AV aiol_list_of(int64_t n, const AV* xs) {
  AV l = aiol_list_new(n);
  for (int64_t i = 0; i < n; i++) list_push_owned(l, aiol_rt(xs[i]));
  return l;
}

/* ---------------------------------------------------------------- records */
static AV aiol_rec(int32_t adt, int32_t tag, int64_t n, const AV* fs) {
  ARec* r = xmalloc(sizeof(ARec) + sizeof(AV) * (size_t)n);
  r->rc = 1;
  r->adt = adt;
  r->tag = tag;
  r->n = n;
  for (int64_t i = 0; i < n; i++) r->f[i] = aiol_rt(fs[i]);
  return (AV){.k = K_REC, .u.o = (AObj*)r};
}
static AV aiol_ok(AV v) { return aiol_rec(ADT_RESULT, 0, 1, &v); }
static AV aiol_err(AV v) { return aiol_rec(ADT_RESULT, 1, 1, &v); }
static AV ok_owned(AV v) { AV r = aiol_ok(v); aiol_release(v); return r; }
static AV err_owned(AV v) { AV r = aiol_err(v); aiol_release(v); return r; }
static AV aiol_field(AV r, int64_t i) { return aiol_rt(REC(r)->f[i]); }
static int aiol_is_variant(AV v, int32_t adt, int32_t tag) { return v.k == K_REC && REC(v)->adt == adt && REC(v)->tag == tag; }
static int aiol_is_ok(AV v) { return REC(v)->tag == 0; }

static int find_adt(const char* qual) {
  for (int i = 0; i < g_nadts; i++) if (strcmp(g_adts[i].qual, qual) == 0) return i;
  return -100;
}
static int find_variant(int adt, const char* name) {
  if (adt < 0) return 0;
  for (int i = 0; i < g_adts[adt].nvars; i++) if (strcmp(g_adts[adt].vars[i].name, name) == 0) return i;
  return 0;
}
/* A runtime-built value of a std record / variant; takes ownership of fields. */
static AV std_rec(const char* qual, const char* variant, int64_t n, AV* fs) {
  int a = find_adt(qual);
  int t = variant ? find_variant(a, variant) : 0;
  AV r = aiol_rec(a, t, n, fs);
  for (int64_t i = 0; i < n; i++) aiol_release(fs[i]);
  return r;
}
static AV std_msg_err(const char* qual, AV msg) { return err_owned(std_rec(qual, NULL, 1, &msg)); }

/* ---------------------------------------------------------------- closures */
static AV aiol_closure(AFnPtr fn, int64_t n, const AV* caps) {
  AClo* c = xmalloc(sizeof(AClo) + sizeof(AV) * (size_t)n);
  c->rc = 1;
  c->fn = fn;
  c->n = n;
  for (int64_t i = 0; i < n; i++) c->caps[i] = aiol_rt(caps[i]);
  return (AV){.k = K_CLO, .u.o = (AObj*)c};
}
static AV aiol_call(AV f, AV* args) { return CLO(f)->fn(CLO(f)->caps, args); }
static AV call1(AV f, AV a) { return aiol_call(f, &a); }
static AV call2(AV f, AV a, AV b) { AV xs[2] = {a, b}; return aiol_call(f, xs); }

/* ---------------------------------------------------------------- Decimal
 * Exact decimal numbers: (-1)^neg × m × 10^-scale. The magnitude m is in
 * base-10^9 limbs, least significant first; n == 0 is zero. The JavaScript
 * runtime implements the same rules with BigInt. */
#define DEC_BASE 1000000000u
#define DEC_MAX_SCALE 30
#define DEC_DIV_SCALE 20
typedef struct ADec { int64_t rc; int32_t neg, scale, n, pad; uint32_t d[]; } ADec;
#define DEC(v) ((ADec*)(v).u.o)
static const uint32_t P10S[10] = {1u, 10u, 100u, 1000u, 10000u, 100000u, 1000000u, 10000000u, 100000000u, 1000000000u};

static uint32_t* limbs(int64_t n) { return xmalloc(sizeof(uint32_t) * (size_t)(n > 0 ? n : 1)); }
static int mag_trim(const uint32_t* a, int n) {
  while (n > 0 && a[n - 1] == 0) n--;
  return n;
}
static int mag_cmp(const uint32_t* a, int an, const uint32_t* b, int bn) {
  an = mag_trim(a, an);
  bn = mag_trim(b, bn);
  if (an != bn) return an < bn ? -1 : 1;
  for (int i = an - 1; i >= 0; i--) if (a[i] != b[i]) return a[i] < b[i] ? -1 : 1;
  return 0;
}
/* o: max(an, bn) + 1 limbs */
static int mag_add(const uint32_t* a, int an, const uint32_t* b, int bn, uint32_t* o) {
  int n = an > bn ? an : bn;
  uint64_t c = 0;
  for (int i = 0; i < n; i++) {
    uint64_t s = c + (i < an ? a[i] : 0) + (i < bn ? b[i] : 0);
    o[i] = (uint32_t)(s % DEC_BASE);
    c = s / DEC_BASE;
  }
  o[n] = (uint32_t)c;
  return mag_trim(o, n + 1);
}
/* a >= b; o: an limbs (may be a) */
static int mag_sub(const uint32_t* a, int an, const uint32_t* b, int bn, uint32_t* o) {
  int64_t br = 0;
  for (int i = 0; i < an; i++) {
    int64_t s = (int64_t)a[i] - (i < bn ? b[i] : 0) - br;
    br = s < 0;
    o[i] = (uint32_t)(s < 0 ? s + DEC_BASE : s);
  }
  return mag_trim(o, an);
}
/* o: an + bn limbs */
static int mag_mul(const uint32_t* a, int an, const uint32_t* b, int bn, uint32_t* o) {
  memset(o, 0, sizeof(uint32_t) * (size_t)(an + bn));
  for (int i = 0; i < an; i++) {
    uint64_t c = 0;
    for (int j = 0; j < bn; j++) {
      uint64_t cur = o[i + j] + (uint64_t)a[i] * b[j] + c;
      o[i + j] = (uint32_t)(cur % DEC_BASE);
      c = cur / DEC_BASE;
    }
    o[i + bn] = (uint32_t)c;
  }
  return mag_trim(o, an + bn);
}
/* a = a * k + add in place; a has room for n + 1 limbs */
static int mag_muladd_small(uint32_t* a, int n, uint32_t k, uint32_t add) {
  uint64_t c = add;
  for (int i = 0; i < n; i++) {
    uint64_t cur = (uint64_t)a[i] * k + c;
    a[i] = (uint32_t)(cur % DEC_BASE);
    c = cur / DEC_BASE;
  }
  a[n] = (uint32_t)c;
  return mag_trim(a, n + 1);
}
/* a × 10^k; o: an + k / 9 + 1 limbs */
static int mag_shift10(const uint32_t* a, int an, int k, uint32_t* o) {
  int w = k / 9;
  memset(o, 0, sizeof(uint32_t) * (size_t)w);
  memcpy(o + w, a, sizeof(uint32_t) * (size_t)an);
  int hi = mag_muladd_small(o + w, an, P10S[k % 9], 0);
  return hi ? w + hi : 0;
}
/* floor(a / 10^k); o: an limbs (may be a when k < 9) */
static int mag_unshift10(const uint32_t* a, int an, int k, uint32_t* o) {
  int w = k / 9;
  if (w >= an) return 0;
  uint32_t m = P10S[k % 9];
  uint64_t r = 0;
  int n = an - w;
  for (int i = n - 1; i >= 0; i--) {
    uint64_t cur = r * DEC_BASE + a[w + i];
    o[i] = (uint32_t)(cur / m);
    r = cur % m;
  }
  return mag_trim(o, n);
}
/* a / 10^k (k >= 1), rounded half away from zero; o: an + 1 limbs */
static int mag_round10(const uint32_t* a, int an, int k, uint32_t* o) {
  int n = mag_unshift10(a, an, k - 1, o);
  uint32_t last = n ? o[0] % 10 : 0;
  n = mag_unshift10(o, n, 1, o);
  return last >= 5 ? mag_muladd_small(o, n, 1, 1) : n;
}
/* Decimal digits of a, no leading zeros ("0" for zero); caller frees. */
static char* mag_digits(const uint32_t* a, int an, int64_t* len) {
  an = mag_trim(a, an);
  char* s = xmalloc((size_t)an * 9 + 2);
  if (an == 0) { strcpy(s, "0"); *len = 1; return s; }
  int64_t k = snprintf(s, 12, "%u", a[an - 1]);
  for (int i = an - 2; i >= 0; i--) k += snprintf(s + k, 11, "%09u", a[i]);
  *len = k;
  return s;
}
/* Limbs from a string of decimal digits. */
static int mag_from_digits(const char* s, int64_t len, uint32_t* o) {
  int n = 0;
  for (int64_t end = len; end > 0; end -= 9) {
    int64_t st = end > 9 ? end - 9 : 0;
    uint32_t v = 0;
    for (int64_t i = st; i < end; i++) v = v * 10 + (uint32_t)(s[i] - '0');
    o[n++] = v;
  }
  return mag_trim(o, n);
}
/* q = floor(a / b), returns the remainder's limb count in r; b != 0.
 * q: an + 1 limbs, r: bn + 2 limbs. Digit-by-digit long division. */
static int mag_divmod(const uint32_t* a, int an, const uint32_t* b, int bn, uint32_t* q, int* qn, uint32_t* r) {
  int64_t len;
  char* ds = mag_digits(a, an, &len);
  int rn = 0, nq = 0;
  bn = mag_trim(b, bn);
  for (int64_t i = 0; i < len; i++) {
    rn = mag_muladd_small(r, rn, 10, (uint32_t)(ds[i] - '0'));
    uint32_t qd = 0;
    while (mag_cmp(r, rn, b, bn) >= 0) { rn = mag_sub(r, rn, b, bn, r); qd++; }
    nq = mag_muladd_small(q, nq, 10, qd);
  }
  free(ds);
  *qn = nq;
  return rn;
}

static AV dec_new(int neg, int scale, const uint32_t* d, int n) {
  n = mag_trim(d, n);
  ADec* p = xmalloc(sizeof(ADec) + sizeof(uint32_t) * (size_t)n);
  p->rc = 1;
  p->neg = n ? neg : 0;
  p->scale = scale;
  p->n = n;
  p->pad = 0;
  if (n) memcpy(p->d, d, sizeof(uint32_t) * (size_t)n);
  return (AV){.k = K_DEC, .u.o = (AObj*)p};
}
static AV dec_of_int(int64_t i) {
  uint64_t u = i < 0 ? (uint64_t)0 - (uint64_t)i : (uint64_t)i;
  uint32_t d[3] = {(uint32_t)(u % DEC_BASE), (uint32_t)(u / DEC_BASE % DEC_BASE), (uint32_t)(u / DEC_BASE / DEC_BASE)};
  return dec_new(i < 0, 0, d, 3);
}
/* |x| scaled to `to` (>= x->scale) decimals; caller frees. */
static uint32_t* dec_aligned(const ADec* x, int to, int* n) {
  int k = to - x->scale;
  uint32_t* o = limbs(x->n + k / 9 + 2);
  *n = mag_shift10(x->d, x->n, k, o);
  return o;
}
static int dec_cmp(const ADec* a, const ADec* b) {
  int sa = a->n ? (a->neg ? -1 : 1) : 0, sb = b->n ? (b->neg ? -1 : 1) : 0;
  if (sa != sb) return sa < sb ? -1 : 1;
  if (sa == 0) return 0;
  int s = a->scale > b->scale ? a->scale : b->scale, an, bn;
  uint32_t *x = dec_aligned(a, s, &an), *y = dec_aligned(b, s, &bn);
  int c = mag_cmp(x, an, y, bn);
  free(x);
  free(y);
  return sa > 0 ? c : -c;
}
static uint64_t dec_hash(const ADec* x) {
  /* Equal values hash equally: 2.5 and 2.50 drop their trailing zeros first. */
  uint32_t* d = limbs(x->n);
  int n = x->n, s = x->scale;
  memcpy(d, x->d, sizeof(uint32_t) * (size_t)n);
  while (s > 0 && n > 0 && d[0] % 10 == 0) { n = mag_unshift10(d, n, 1, d); s--; }
  uint64_t h = n ? (uint64_t)(x->neg + 1) * 31 + (uint64_t)s : 0;
  for (int i = 0; i < n; i++) h = h * 1000000007ULL + d[i];
  free(d);
  return h;
}
static void dec_into(SB* b, const ADec* x) {
  int64_t len;
  char* s = mag_digits(x->d, x->n, &len);
  if (x->neg) sb_putc(b, '-');
  if (x->scale == 0) sb_add(b, s, len);
  else {
    int64_t sc = x->scale;
    if (len <= sc) {
      sb_puts(b, "0.");
      for (int64_t i = len; i < sc; i++) sb_putc(b, '0');
      sb_add(b, s, len);
    } else {
      sb_add(b, s, len - sc);
      sb_putc(b, '.');
      sb_add(b, s + len - sc, sc);
    }
  }
  free(s);
}
/* `[+-]digits[.digits][(e|E)[+-]digits]`, rounded to at most 30 decimals. */
static int dec_parse(const char* p, int64_t n, AV* out) {
  int64_t i = 0;
  int neg = 0;
  if (i < n && (p[i] == '+' || p[i] == '-')) neg = p[i++] == '-';
  int64_t is = i;
  while (i < n && p[i] >= '0' && p[i] <= '9') i++;
  int64_t ie = i, fs = i, fe = i;
  if (ie == is) return 0;
  if (i < n && p[i] == '.') {
    fs = ++i;
    while (i < n && p[i] >= '0' && p[i] <= '9') i++;
    fe = i;
    if (fe == fs) return 0;
  }
  int64_t exp = 0;
  if (i < n && (p[i] == 'e' || p[i] == 'E')) {
    i++;
    int en = 0;
    if (i < n && (p[i] == '+' || p[i] == '-')) en = p[i++] == '-';
    int64_t es = i;
    while (i < n && p[i] >= '0' && p[i] <= '9') { if (exp <= 100000) exp = exp * 10 + (p[i] - '0'); i++; }
    if (i == es || exp > 1000) return 0;
    if (en) exp = -exp;
  }
  if (i != n) return 0;
  int64_t scale = (fe - fs) - exp, nd = (ie - is) + (fe - fs);
  char* ds = xmalloc((size_t)(nd + (scale < 0 ? -scale : 0) + 2));
  memcpy(ds, p + is, (size_t)(ie - is));
  memcpy(ds + (ie - is), p + fs, (size_t)(fe - fs));
  for (; scale < 0; scale++) ds[nd++] = '0';
  int round_up = 0;
  if (scale > DEC_MAX_SCALE) {
    int64_t drop = scale - DEC_MAX_SCALE, keep = nd - drop;
    round_up = keep >= 0 && ds[keep] >= '5';
    nd = keep > 0 ? keep : 0;
    scale = DEC_MAX_SCALE;
  }
  uint32_t* d = limbs(nd / 9 + 2);
  int dn = mag_from_digits(ds, nd, d);
  if (round_up) dn = mag_muladd_small(d, dn, 1, 1);
  *out = dec_new(neg, (int)scale, d, dn);
  free(ds);
  free(d);
  return 1;
}
static AV dec_lit(const char* s) {
  AV v;
  if (!dec_parse(s, (int64_t)strlen(s), &v)) aiol_panic("invalid Decimal literal");
  return v;
}

/* ---------------------------------------------------------------- equality, order, hash */
static uint64_t aiol_hash(AV v);
static int64_t map_find(AMap* m, AV k);

static int aiol_eq(AV a, AV b) {
  if (a.k != b.k) return 0;
  switch (a.k) {
    case K_UNIT: case K_NONE: return 1;
    case K_BOOL: case K_INT: return a.u.i == b.u.i;
    case K_FLOAT: return a.u.f == b.u.f;
    case K_STR: case K_BYTES: return STR(a) == STR(b) || (STR(a)->len == STR(b)->len && memcmp(STR(a)->d, STR(b)->d, (size_t)STR(a)->len) == 0);
    case K_LIST: {
      AList *x = LIST(a), *y = LIST(b);
      if (x == y) return 1;
      if (x->len != y->len) return 0;
      for (int64_t i = 0; i < x->len; i++) if (!aiol_eq(x->items[i], y->items[i])) return 0;
      return 1;
    }
    case K_MAP: case K_SET: {
      AMap *x = MAP(a), *y = MAP(b);
      if (x == y) return 1;
      if (x->len != y->len) return 0;
      for (int64_t i = 0; i < x->len; i++) {
        int64_t j = map_find(y, x->keys[i]);
        if (j < 0) return 0;
        if (x->vals && !aiol_eq(x->vals[i], y->vals[j])) return 0;
      }
      return 1;
    }
    case K_REC: {
      ARec *x = REC(a), *y = REC(b);
      if (x == y) return 1;
      if (x->adt != y->adt || x->tag != y->tag || x->n != y->n) return 0;
      for (int64_t i = 0; i < x->n; i++) if (!aiol_eq(x->f[i], y->f[i])) return 0;
      return 1;
    }
    case K_CLO: return a.u.o == b.u.o;
    case K_DEC: return dec_cmp(DEC(a), DEC(b)) == 0;
  }
  return 0;
}
static int aiol_cmp(AV a, AV b) {
  if (a.k == K_NONE || b.k == K_NONE) return a.k == b.k ? 0 : a.k == K_NONE ? -1 : 1;
  switch (a.k) {
    case K_BOOL: case K_INT: return a.u.i < b.u.i ? -1 : a.u.i > b.u.i;
    case K_FLOAT: return a.u.f < b.u.f ? -1 : a.u.f > b.u.f;
    case K_STR: case K_BYTES: {
      int64_t n = STR(a)->len < STR(b)->len ? STR(a)->len : STR(b)->len;
      int c = memcmp(STR(a)->d, STR(b)->d, (size_t)n);
      if (c) return c < 0 ? -1 : 1;
      return STR(a)->len < STR(b)->len ? -1 : STR(a)->len > STR(b)->len;
    }
    case K_LIST: {
      AList *x = LIST(a), *y = LIST(b);
      int64_t n = x->len < y->len ? x->len : y->len;
      for (int64_t i = 0; i < n; i++) { int c = aiol_cmp(x->items[i], y->items[i]); if (c) return c; }
      return x->len < y->len ? -1 : x->len > y->len;
    }
    case K_DEC: return dec_cmp(DEC(a), DEC(b));
    case K_REC: {
      ARec *x = REC(a), *y = REC(b);
      if (x->tag != y->tag) return x->tag < y->tag ? -1 : 1;
      for (int64_t i = 0; i < x->n && i < y->n; i++) { int c = aiol_cmp(x->f[i], y->f[i]); if (c) return c; }
      return 0;
    }
  }
  return 0;
}
static uint64_t mix(uint64_t h, uint64_t x) {
  h ^= x + 0x9e3779b97f4a7c15ULL + (h << 6) + (h >> 2);
  return h;
}
static uint64_t aiol_hash(AV v) {
  switch (v.k) {
    case K_BOOL: case K_INT: { uint64_t x = (uint64_t)v.u.i; x ^= x >> 33; x *= 0xff51afd7ed558ccdULL; x ^= x >> 33; return x; }
    case K_FLOAT: { double f = v.u.f == 0 ? 0 : v.u.f; uint64_t x; memcpy(&x, &f, 8); return mix(7, x); }
    case K_STR: case K_BYTES: { uint64_t h = 1469598103934665603ULL; AStr* s = STR(v); for (int64_t i = 0; i < s->len; i++) { h ^= (unsigned char)s->d[i]; h *= 1099511628211ULL; } return h; }
    case K_LIST: { uint64_t h = 3; for (int64_t i = 0; i < LIST(v)->len; i++) h = mix(h, aiol_hash(LIST(v)->items[i])); return h; }
    case K_REC: { uint64_t h = mix((uint64_t)REC(v)->adt, (uint64_t)REC(v)->tag); for (int64_t i = 0; i < REC(v)->n; i++) h = mix(h, aiol_hash(REC(v)->f[i])); return h; }
    case K_MAP: case K_SET: { uint64_t h = 5; for (int64_t i = 0; i < MAP(v)->len; i++) h += aiol_hash(MAP(v)->keys[i]); return h; }
    case K_DEC: return dec_hash(DEC(v));
    default: return (uint64_t)v.k;
  }
}

/* ---------------------------------------------------------------- maps and sets */
static AV aiol_map_new(int is_set) {
  AMap* m = xmalloc(sizeof(AMap));
  m->rc = 1;
  m->len = 0;
  m->cap = 4;
  m->keys = xmalloc(sizeof(AV) * 4);
  m->vals = is_set ? NULL : xmalloc(sizeof(AV) * 4);
  m->idx = NULL;
  m->icap = 0;
  m->dead = 0;
  return (AV){.k = is_set ? K_SET : K_MAP, .u.o = (AObj*)m};
}
static void map_reindex(AMap* m) {
  free(m->idx);
  int64_t c = 16;
  while (c < m->len * 2 + 2) c *= 2;
  m->icap = c;
  m->idx = xmalloc(sizeof(int64_t) * (size_t)c);
  for (int64_t i = 0; i < c; i++) m->idx[i] = -1;
  for (int64_t i = 0; i < m->len; i++) {
    if (m->keys[i].k == K_TOMB) continue;
    uint64_t h = aiol_hash(m->keys[i]) & (uint64_t)(c - 1);
    while (m->idx[h] >= 0) h = (h + 1) & (uint64_t)(c - 1);
    m->idx[h] = i;
  }
}
static void map_compact(AMap* m) {
  int64_t j = 0;
  for (int64_t i = 0; i < m->len; i++) {
    if (m->keys[i].k == K_TOMB) continue;
    m->keys[j] = m->keys[i];
    if (m->vals) m->vals[j] = m->vals[i];
    j++;
  }
  m->len = j;
  m->dead = 0;
  free(m->idx);
  m->idx = NULL;
  m->icap = 0;
}
static AMap* map_live(AMap* m) {
  if (m->dead) map_compact(m);
  return m;
}
static int64_t map_find(AMap* m, AV k) {
  if (m->len <= 8) {
    for (int64_t i = 0; i < m->len; i++) if (aiol_eq(m->keys[i], k)) return i;
    return -1;
  }
  if (!m->idx) map_reindex(m);
  uint64_t h = aiol_hash(k) & (uint64_t)(m->icap - 1);
  while (m->idx[h] >= 0) {
    if (aiol_eq(m->keys[m->idx[h]], k)) return m->idx[h];
    h = (h + 1) & (uint64_t)(m->icap - 1);
  }
  return -1;
}
/* Insert or replace; borrows k and v. */
static void map_put(AMap* m, AV k, AV v) {
  int64_t i = map_find(m, k);
  if (i >= 0) {
    if (m->vals) { AV old = m->vals[i]; m->vals[i] = aiol_rt(v); aiol_release(old); }
    return;
  }
  if (m->len == m->cap && m->dead * 4 >= m->len) map_compact(m);
  if (m->len == m->cap) {
    m->cap *= 2;
    m->keys = xrealloc(m->keys, sizeof(AV) * (size_t)m->cap);
    if (m->vals) m->vals = xrealloc(m->vals, sizeof(AV) * (size_t)m->cap);
  }
  m->keys[m->len] = aiol_rt(k);
  if (m->vals) m->vals[m->len] = aiol_rt(v);
  m->len++;
  if (m->idx) {
    if (m->len * 2 + 2 > m->icap) map_reindex(m);
    else {
      uint64_t h = aiol_hash(k) & (uint64_t)(m->icap - 1);
      while (m->idx[h] >= 0) h = (h + 1) & (uint64_t)(m->icap - 1);
      m->idx[h] = m->len - 1;
    }
  }
}
/* Leave a K_TOMB in the slot (the index still points at it and probing goes past it); compact
   once half the slots are removed. */
static void map_del(AMap* m, AV k) {
  int64_t i = map_find(m, k);
  if (i < 0) return;
  aiol_release(m->keys[i]);
  m->keys[i] = (AV){.k = K_TOMB};
  if (m->vals) { aiol_release(m->vals[i]); m->vals[i] = AV_UNIT; }
  m->dead++;
  if (m->dead * 2 > m->len) map_compact(m);
}
static AV aiol_map_of(int64_t n, const AV* kv) {
  AV m = aiol_map_new(0);
  for (int64_t i = 0; i < n; i++) map_put(MAP(m), kv[2 * i], kv[2 * i + 1]);
  return m;
}
static AV aiol_map_get(AV m, AV k) {
  int64_t i = map_find(MAP_RAW(m), k);
  return i < 0 ? AV_NONE : aiol_rt(MAP_RAW(m)->vals[i]);
}

/* ---------------------------------------------------------------- copy on write */
static AV shallow_clone(AV v) {
  switch (v.k) {
    case K_LIST: return aiol_list_of(LIST(v)->len, LIST(v)->items);
    case K_MAP: case K_SET: {
      AMap* s = MAP(v);
      AV c = aiol_map_new(v.k == K_SET);
      AMap* d = MAP(c);
      d->cap = s->len > 4 ? s->len : 4;
      d->keys = xrealloc(d->keys, sizeof(AV) * (size_t)d->cap);
      if (d->vals) d->vals = xrealloc(d->vals, sizeof(AV) * (size_t)d->cap);
      for (int64_t i = 0; i < s->len; i++) {
        d->keys[i] = aiol_rt(s->keys[i]);
        if (d->vals) d->vals[i] = aiol_rt(s->vals[i]);
      }
      d->len = s->len;
      return c;
    }
    case K_REC: return aiol_rec(REC(v)->adt, REC(v)->tag, REC(v)->n, REC(v)->f);
    default: return aiol_rt(v);
  }
}
static void make_unique(AV* p) {
  if (!IS_HEAP(*p) || p->u.o->rc == 1) return;
  AV c = shallow_clone(*p);
  aiol_release(*p);
  *p = c;
}
static void aiol_set_field(AV* p, int64_t i, AV x) {
  make_unique(p);
  AV old = REC(*p)->f[i];
  REC(*p)->f[i] = aiol_rt(x);
  aiol_release(old);
}
static void index_check(int64_t i, int64_t len) {
  if (i < 0 || i >= len) {
    char m[96];
    snprintf(m, sizeof m, "index %lld out of range for list of length %lld", (long long)i, (long long)len);
    aiol_panic(m);
  }
}
static void aiol_set_index(AV* p, AV i, AV x) {
  make_unique(p);
  AList* l = LIST(*p);
  index_check(i.u.i, l->len);
  AV old = l->items[i.u.i];
  l->items[i.u.i] = aiol_rt(x);
  aiol_release(old);
}
static void aiol_map_set(AV* p, AV k, AV x) {
  make_unique(p);
  map_put(MAP_RAW(*p), k, x);
}
static AV aiol_index(AV c, AV i) {
  if (c.k == K_MAP) {
    int64_t j = map_find(MAP_RAW(c), i);
    if (j < 0) {
      AV s = aiol_show(i, -1);
      char m[256];
      snprintf(m, sizeof m, "key not found: %s", STR(s)->d);
      aiol_panic(m);
    }
    return aiol_rt(MAP_RAW(c)->vals[j]);
  }
  if (c.k == K_BYTES) {
    if (i.u.i < 0 || i.u.i >= STR(c)->len) {
      char m[96];
      snprintf(m, sizeof m, "index %lld out of range for bytes of length %lld", (long long)i.u.i, (long long)STR(c)->len);
      aiol_panic(m);
    }
    return AV_INT((unsigned char)STR(c)->d[i.u.i]);
  }
  index_check(i.u.i, LIST(c)->len);
  return aiol_rt(LIST(c)->items[i.u.i]);
}

/* ---------------------------------------------------------------- show */
static void show_into(SB* b, AV v, int nested);
static void quote_into(SB* b, const char* s, int64_t len) {
  sb_putc(b, '"');
  int64_t i = 0;
  while (i < len) {
    int64_t st = i;
    uint32_t c = utf8_next(s, len, &i);
    switch (c) {
      case '"': sb_puts(b, "\\\""); break;
      case '\\': sb_puts(b, "\\\\"); break;
      case '\n': sb_puts(b, "\\n"); break;
      case '\t': sb_puts(b, "\\t"); break;
      case '\r': sb_puts(b, "\\r"); break;
      default:
        if (c < 0x20) { char t[16]; snprintf(t, sizeof t, "\\u{%x}", c); sb_puts(b, t); }
        else sb_add(b, s + st, i - st);
    }
  }
  sb_putc(b, '"');
}
static void show_fields(SB* b, const char* const* names, ARec* r, int named_always) {
  for (int64_t i = 0; i < r->n; i++) {
    if (i) sb_puts(b, ", ");
    if (names && (named_always || names[i][0] != '_')) { sb_puts(b, names[i]); sb_puts(b, ": "); }
    show_into(b, r->f[i], 1);
  }
}
static void show_into(SB* b, AV v, int nested) {
  char t[64];
  switch (v.k) {
    case K_UNIT: sb_puts(b, "()"); break;
    case K_NONE: sb_puts(b, "none"); break;
    case K_BOOL: sb_puts(b, v.u.i ? "true" : "false"); break;
    case K_INT: snprintf(t, sizeof t, "%lld", (long long)v.u.i); sb_puts(b, t); break;
    case K_FLOAT: fmt_float(v.u.f, t, sizeof t); sb_puts(b, t); break;
    case K_STR: if (nested) quote_into(b, STR(v)->d, STR(v)->len); else sb_add(b, STR(v)->d, STR(v)->len); break;
    case K_LIST:
      sb_putc(b, '[');
      for (int64_t i = 0; i < LIST(v)->len; i++) { if (i) sb_puts(b, ", "); show_into(b, LIST(v)->items[i], 1); }
      sb_putc(b, ']');
      break;
    case K_MAP:
      if (MAP(v)->len == 0) { sb_puts(b, "[:]"); break; }
      sb_putc(b, '[');
      for (int64_t i = 0; i < MAP(v)->len; i++) {
        if (i) sb_puts(b, ", ");
        show_into(b, MAP(v)->keys[i], 1);
        sb_puts(b, ": ");
        show_into(b, MAP(v)->vals[i], 1);
      }
      sb_putc(b, ']');
      break;
    case K_SET:
      sb_puts(b, "Set([");
      for (int64_t i = 0; i < MAP(v)->len; i++) { if (i) sb_puts(b, ", "); show_into(b, MAP(v)->keys[i], 1); }
      sb_puts(b, "])");
      break;
    case K_CLO: sb_puts(b, "<fn>"); break;
    case K_DEC: dec_into(b, DEC(v)); break;
    case K_BYTES: {
      /* `<5 bytes 68 65 6c 6c 6f>`: the first 16 in hex. */
      AStr* s = STR(v);
      snprintf(t, sizeof t, "<%lld bytes", (long long)s->len);
      sb_puts(b, t);
      for (int64_t i = 0; i < s->len && i < 16; i++) { snprintf(t, sizeof t, " %02x", (unsigned char)s->d[i]); sb_puts(b, t); }
      sb_puts(b, s->len > 16 ? " ...>" : ">");
      break;
    }
    case K_REC: {
      ARec* r = REC(v);
      if (r->adt == ADT_TUPLE) { sb_putc(b, '('); show_fields(b, NULL, r, 0); sb_putc(b, ')'); }
      else if (r->adt == ADT_RESULT) { sb_puts(b, r->tag == 0 ? "Ok(" : "Err("); show_into(b, r->f[0], 1); sb_putc(b, ')'); }
      else if (r->adt < 0) sb_puts(b, "<NetProvider>");
      else {
        const AAdt* a = &g_adts[r->adt];
        if (a->is_enum) {
          const AAdtVar* var = &a->vars[r->tag];
          sb_puts(b, var->name);
          if (r->n) { sb_putc(b, '('); show_fields(b, var->fields, r, 0); sb_putc(b, ')'); }
        } else {
          sb_puts(b, a->name);
          sb_puts(b, " { ");
          show_fields(b, a->fields, r, 1);
          sb_puts(b, " }");
        }
      }
      break;
    }
  }
}
static AV aiol_show(AV v, int td) {
  (void)td;
  if (v.k == K_STR) return aiol_rt(v);
  SB b = {0};
  show_into(&b, v, 0);
  return sb_done(&b);
}
static AV show_nested(AV v) {
  SB b = {0};
  show_into(&b, v, 1);
  return sb_done(&b);
}
static AV aiol_concat(int64_t n, const AV* xs) {
  SB b = {0};
  for (int64_t i = 0; i < n; i++) sb_add(&b, STR(xs[i])->d, STR(xs[i])->len);
  return sb_done(&b);
}
static AV aiol_str_add(AV a, AV b) { AV xs[2] = {a, b}; return aiol_concat(2, xs); }
static AV aiol_bytes_add(AV a, AV b) {
  SB s = {0};
  sb_add(&s, STR(a)->d, STR(a)->len);
  sb_add(&s, STR(b)->d, STR(b)->len);
  return sb_done_bytes(&s);
}
static AV aiol_list_add(AV a, AV b) {
  AV l = aiol_list_of(LIST(a)->len, LIST(a)->items);
  for (int64_t i = 0; i < LIST(b)->len; i++) list_push_owned(l, aiol_rt(LIST(b)->items[i]));
  return l;
}
static AV aiol_url(int64_t n, const AV* parts, const int* enc) {
  static const char* hex = "0123456789ABCDEF";
  SB b = {0};
  for (int64_t i = 0; i < n; i++) {
    AStr* s = STR(parts[i]);
    if (!enc[i]) { sb_add(&b, s->d, s->len); continue; }
    for (int64_t j = 0; j < s->len; j++) {
      unsigned char c = (unsigned char)s->d[j];
      if ((c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || (c && strchr("-_.!~*'()", c))) sb_putc(&b, (char)c);
      else { sb_putc(&b, '%'); sb_putc(&b, hex[c >> 4]); sb_putc(&b, hex[c & 15]); }
    }
  }
  return sb_done(&b);
}
