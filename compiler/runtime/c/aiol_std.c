/* AIOL C runtime: the platform-independent part of the standard library.
 * Every `extern "aiol"` std function is `rt_<mangled name>`. Arguments are
 * borrowed, results are owned. `mut self` methods take the receiver by pointer. */

static AV parse_err(const char* what, AV s) {
  SB b = {0};
  sb_puts(&b, what);
  quote_into(&b, STR(s)->d, STR(s)->len);
  return std_msg_err("std.core.ParseError", sb_done(&b));
}

/* ---------------------------------------------------------------- Int / Float */
static AV rt_Int_parse(AV s) {
  const char* p = STR(s)->d;
  int64_t n = STR(s)->len, i = 0;
  if (i < n && (p[i] == '+' || p[i] == '-')) i++;
  if (i == n) return parse_err("invalid integer: ", s);
  for (int64_t j = i; j < n; j++) if (p[j] < '0' || p[j] > '9') return parse_err("invalid integer: ", s);
  errno = 0;
  long long v = strtoll(p, NULL, 10);
  if (errno == ERANGE) return parse_err("invalid integer: ", s);
  return ok_owned(AV_INT(v));
}
static AV rt_Int_to_float(AV i) { return AV_FLOAT((double)i.u.i); }
static AV rt_Int_to_str(AV i) { return aiol_show(i, -1); }
static AV rt_Int_abs(AV i) { return i.u.i < 0 ? aiol_ineg(i) : i; }
static AV rt_Int_min(AV a, AV b) { return a.u.i < b.u.i ? a : b; }
static AV rt_Int_max(AV a, AV b) { return a.u.i > b.u.i ? a : b; }
static AV rt_Int_clamp(AV x, AV lo, AV hi) { return x.u.i < lo.u.i ? lo : x.u.i > hi.u.i ? hi : x; }
static AV rt_Int_pow(AV b, AV e) {
  if (e.u.i < 0) aiol_panic("negative exponent");
  AV r = AV_INT(1);
  for (int64_t i = 0; i < e.u.i; i++) r = aiol_imul(r, b);
  return r;
}
static AV rt_Int_checked_add(AV a, AV b) { int64_t r; return __builtin_add_overflow(a.u.i, b.u.i, &r) ? AV_NONE : AV_INT(r); }
static AV rt_Int_checked_sub(AV a, AV b) { int64_t r; return __builtin_sub_overflow(a.u.i, b.u.i, &r) ? AV_NONE : AV_INT(r); }
static AV rt_Int_checked_mul(AV a, AV b) { int64_t r; return __builtin_mul_overflow(a.u.i, b.u.i, &r) ? AV_NONE : AV_INT(r); }
static AV rt_Int_checked_div(AV a, AV b) { return b.u.i == 0 || (a.u.i == INT64_MIN && b.u.i == -1) ? AV_NONE : AV_INT(a.u.i / b.u.i); }
static AV rt_Float_parse(AV s) {
  const char* p = STR(s)->d;
  int64_t n = STR(s)->len, i = 0, digits = 0;
  if (i < n && (p[i] == '+' || p[i] == '-')) i++;
  while (i < n && p[i] >= '0' && p[i] <= '9') { i++; digits++; }
  if (i < n && p[i] == '.') { i++; while (i < n && p[i] >= '0' && p[i] <= '9') { i++; digits++; } }
  if (digits && i < n && (p[i] == 'e' || p[i] == 'E')) {
    i++;
    if (i < n && (p[i] == '+' || p[i] == '-')) i++;
    int64_t ed = 0;
    while (i < n && p[i] >= '0' && p[i] <= '9') { i++; ed++; }
    if (!ed) digits = 0;
  }
  if (!digits || i != n) return parse_err("invalid float: ", s);
  return ok_owned(AV_FLOAT(strtod(p, NULL)));
}
static AV rt_Float_to_int(AV f) {
  if (!isfinite(f.u.f) || f.u.f >= 9223372036854775808.0 || f.u.f < -9223372036854775808.0) {
    char t[64], m[96];
    fmt_float(f.u.f, t, sizeof t);
    snprintf(m, sizeof m, "cannot convert %s to Int", t);
    aiol_panic(m);
  }
  return AV_INT((int64_t)trunc(f.u.f));
}
static AV rt_Float_to_str(AV f) { return aiol_show(f, -1); }
static AV rt_Float_abs(AV f) { return AV_FLOAT(fabs(f.u.f)); }
static AV rt_Float_min(AV a, AV b) { return AV_FLOAT(isnan(a.u.f) || isnan(b.u.f) ? NAN : fmin(a.u.f, b.u.f)); }
static AV rt_Float_max(AV a, AV b) { return AV_FLOAT(isnan(a.u.f) || isnan(b.u.f) ? NAN : fmax(a.u.f, b.u.f)); }
static AV rt_Float_floor(AV f) { return AV_FLOAT(floor(f.u.f)); }
static AV rt_Float_ceil(AV f) { return AV_FLOAT(ceil(f.u.f)); }
static AV rt_Float_round(AV f) { return AV_FLOAT(round(f.u.f)); }
/* Like JavaScript's toFixed: the exact binary value rounded half up to `digits` decimals. */
static AV rt_Float_to_fixed(AV f, AV dg) {
  int64_t d = dg.u.i;
  if (d < 0 || d > 20) {
    char m[96];
    snprintf(m, sizeof m, "to_fixed digits must be from 0 to 20, got %lld", (long long)d);
    aiol_panic(m);
  }
  double x = f.u.f;
  if (!isfinite(x) || fabs(x) >= 1e21) return aiol_show(f, -1);
  int neg = x < 0;
  char buf[160];
  snprintf(buf, sizeof buf, "%.*f", (int)d + 40, fabs(x));
  char* dot = strchr(buf, '.');
  size_t ip = (size_t)(dot - buf);
  char digits[64];
  size_t n = 0;
  for (size_t i = 0; i < ip; i++) digits[n++] = buf[i];
  for (int64_t i = 0; i < d; i++) digits[n++] = dot[1 + i];
  if (dot[1 + d] >= '5') {
    size_t i = n;
    while (i > 0 && digits[i - 1] == '9') digits[--i] = '0';
    if (i > 0) digits[i - 1]++;
    else { memmove(digits + 1, digits, n); digits[0] = '1'; n++; ip++; }
  }
  char out[80];
  size_t o = 0;
  if (neg) out[o++] = '-';
  for (size_t i = 0; i < ip; i++) out[o++] = digits[i];
  if (d > 0) {
    out[o++] = '.';
    for (int64_t i = 0; i < d; i++) out[o++] = digits[ip + i];
  }
  out[o] = 0;
  return aiol_cstr(out);
}
static AV rt_Float_sqrt(AV f) { return AV_FLOAT(sqrt(f.u.f)); }
static AV rt_Float_is_nan(AV f) { return AV_BOOL(isnan(f.u.f)); }

/* ---------------------------------------------------------------- Decimal */
static AV rt_Decimal_lit(AV s) { return dec_lit(STR(s)->d); }
static AV rt_Decimal_parse(AV s) {
  AV v;
  if (!dec_parse(STR(s)->d, STR(s)->len, &v)) return parse_err("invalid decimal: ", s);
  return ok_owned(v);
}
static AV dec_addsub(AV av, AV bv, int sub) {
  ADec *a = DEC(av), *b = DEC(bv);
  int s = a->scale > b->scale ? a->scale : b->scale, an, bn, n, neg, bneg = b->neg ^ sub;
  uint32_t *x = dec_aligned(a, s, &an), *y = dec_aligned(b, s, &bn);
  uint32_t* o = limbs((an > bn ? an : bn) + 1);
  if (a->neg == bneg) { n = mag_add(x, an, y, bn, o); neg = a->neg; }
  else if (mag_cmp(x, an, y, bn) >= 0) { n = mag_sub(x, an, y, bn, o); neg = a->neg; }
  else { n = mag_sub(y, bn, x, an, o); neg = bneg; }
  AV r = dec_new(neg, s, o, n);
  free(x); free(y); free(o);
  return r;
}
static AV rt_Decimal_add(AV a, AV b) { return dec_addsub(a, b, 0); }
static AV rt_Decimal_sub(AV a, AV b) { return dec_addsub(a, b, 1); }
static AV rt_Decimal_mul(AV av, AV bv) {
  ADec *a = DEC(av), *b = DEC(bv);
  uint32_t* o = limbs(a->n + b->n + 1);
  int n = mag_mul(a->d, a->n, b->d, b->n, o), s = a->scale + b->scale;
  if (s > DEC_MAX_SCALE) {
    uint32_t* r = limbs(n + 1);
    n = mag_round10(o, n, s - DEC_MAX_SCALE, r);
    free(o);
    o = r;
    s = DEC_MAX_SCALE;
  }
  AV res = dec_new(a->neg ^ b->neg, s, o, n);
  free(o);
  return res;
}
/* Rounded half away from zero to 20 decimals (more if an operand has more),
 * then trailing zeros are dropped down to the operands' scale. */
static AV rt_Decimal_div(AV av, AV bv) {
  ADec *a = DEC(av), *b = DEC(bv);
  if (b->n == 0) aiol_panic("division by zero");
  int lo = a->scale > b->scale ? a->scale : b->scale;
  int t = lo > DEC_DIV_SCALE ? lo : DEC_DIV_SCALE;
  int e = t - a->scale + b->scale + 1, nn, qn;
  uint32_t* num = limbs(a->n + e / 9 + 2);
  nn = mag_shift10(a->d, a->n, e, num);
  uint32_t *q = limbs(nn + 1), *r = limbs(b->n + 2);
  mag_divmod(num, nn, b->d, b->n, q, &qn, r);
  uint32_t last = qn ? q[0] % 10 : 0;
  qn = mag_unshift10(q, qn, 1, q);
  if (last >= 5) qn = mag_muladd_small(q, qn, 1, 1);
  int s = t;
  while (s > lo && (qn == 0 || q[0] % 10 == 0)) { qn = mag_unshift10(q, qn, 1, q); s--; }
  AV res = dec_new(a->neg ^ b->neg, s, q, qn);
  free(num); free(q); free(r);
  return res;
}
/* The sign follows the dividend, as for Int. */
static AV rt_Decimal_rem(AV av, AV bv) {
  ADec *a = DEC(av), *b = DEC(bv);
  if (b->n == 0) aiol_panic("division by zero");
  int s = a->scale > b->scale ? a->scale : b->scale, an, bn, qn;
  uint32_t *x = dec_aligned(a, s, &an), *y = dec_aligned(b, s, &bn);
  uint32_t *q = limbs(an + 1), *r = limbs(bn + 2);
  int rn = mag_divmod(x, an, y, bn, q, &qn, r);
  AV res = dec_new(a->neg, s, r, rn);
  free(x); free(y); free(q); free(r);
  return res;
}
static AV rt_Decimal_neg(AV v) { ADec* x = DEC(v); return dec_new(!x->neg, x->scale, x->d, x->n); }
static AV rt_Decimal_abs(AV v) { ADec* x = DEC(v); return dec_new(0, x->scale, x->d, x->n); }
static AV rt_Decimal_min(AV a, AV b) { return aiol_rt(dec_cmp(DEC(b), DEC(a)) < 0 ? b : a); }
static AV rt_Decimal_max(AV a, AV b) { return aiol_rt(dec_cmp(DEC(b), DEC(a)) > 0 ? b : a); }
/* Trailing zeros after the point dropped: 2.50 -> 2.5, 7.000 -> 7, 0.00 -> 0. */
static AV rt_Decimal_normalize(AV v) {
  ADec* x = DEC(v);
  int n = mag_trim(x->d, x->n), s = x->scale;
  uint32_t* o = limbs(n + 1);
  if (n) memcpy(o, x->d, sizeof(uint32_t) * (size_t)n);
  while (s > 0 && n > 0 && o[0] % 10 == 0) { n = mag_unshift10(o, n, 1, o); s--; }
  AV r = dec_new(n ? x->neg : 0, n ? s : 0, o, n);
  free(o);
  return r;
}
static AV rt_Decimal_round(AV v, AV places) {
  ADec* x = DEC(v);
  int64_t p = places.u.i;
  if (p < 0 || p > DEC_MAX_SCALE) {
    char m[96];
    snprintf(m, sizeof m, "round places must be from 0 to %d, got %lld", DEC_MAX_SCALE, (long long)p);
    aiol_panic(m);
  }
  int n;
  uint32_t* o;
  if (p >= x->scale) o = dec_aligned(x, (int)p, &n);
  else { o = limbs(x->n + 1); n = mag_round10(x->d, x->n, x->scale - (int)p, o); }
  AV r = dec_new(x->neg, (int)p, o, n);
  free(o);
  return r;
}
/* a / b rounded once, half away from zero, to `places` decimals: exact for every divisor,
 * unlike `(a / b).round(places)`, which rounds the 20-decimal quotient a second time. */
static AV rt_Decimal_div_round(AV av, AV bv, AV places) {
  ADec *a = DEC(av), *b = DEC(bv);
  if (b->n == 0) aiol_panic("division by zero");
  int64_t p = places.u.i;
  if (p < 0 || p > DEC_MAX_SCALE) {
    char m[96];
    snprintf(m, sizeof m, "div_round places must be from 0 to %d, got %lld", DEC_MAX_SCALE, (long long)p);
    aiol_panic(m);
  }
  /* |a| x 10^(b.scale + p) / (|b| x 10^a.scale), then round on the remainder. */
  int ka = b->scale + (int)p, kb = a->scale, qn;
  uint32_t* num = limbs(a->n + ka / 9 + 2);
  int nn = mag_shift10(a->d, a->n, ka, num);
  uint32_t* den = limbs(b->n + kb / 9 + 2);
  int dn = mag_shift10(b->d, b->n, kb, den);
  uint32_t *q = limbs(nn + 2), *r = limbs(dn + 3);
  int rn = mag_divmod(num, nn, den, dn, q, &qn, r);
  rn = mag_muladd_small(r, rn, 2, 0);
  if (mag_cmp(r, rn, den, dn) >= 0) qn = mag_muladd_small(q, qn, 1, 1);
  AV res = dec_new(a->neg ^ b->neg, (int)p, q, qn);
  free(num); free(den); free(q); free(r);
  return res;
}
static AV rt_Decimal_to_str(AV v) { return aiol_show(v, -1); }
static AV rt_Decimal_to_fixed(AV v, AV digits) {
  AV r = rt_Decimal_round(v, digits), s = aiol_show(r, -1);
  aiol_release(r);
  return s;
}
static AV rt_Decimal_to_float(AV v) {
  AV s = aiol_show(v, -1);
  double f = strtod(STR(s)->d, NULL);
  aiol_release(s);
  return AV_FLOAT(f);
}
/* Truncates toward zero. */
static AV rt_Decimal_to_int(AV v) {
  ADec* x = DEC(v);
  uint32_t* o = limbs(x->n);
  int n = mag_unshift10(x->d, x->n, x->scale, o);
  uint64_t u = 0;
  int ok = n <= 3;
  for (int i = n - 1; ok && i >= 0; i--) {
    if (u > (UINT64_MAX - o[i]) / DEC_BASE) ok = 0;
    else u = u * DEC_BASE + o[i];
  }
  free(o);
  if (!ok || u > (x->neg ? (uint64_t)1 << 63 : ((uint64_t)1 << 63) - 1)) {
    SB b = {0};
    sb_puts(&b, "cannot convert ");
    dec_into(&b, x);
    sb_puts(&b, " to Int");
    AV m = sb_done(&b);
    aiol_panic(STR(m)->d);
  }
  return AV_INT(x->neg ? (int64_t)(0 - u) : (int64_t)u);
}
static AV rt_Int_to_decimal(AV i) { return dec_of_int(i.u.i); }
/* JSON numbers become decimals through the same text JavaScript's String(n) gives. */
static int dec_from_json(AV x, AV* out) {
  if (x.k == K_STR) return dec_parse(STR(x)->d, STR(x)->len, out);
  if (x.k == K_INT) { *out = dec_of_int(x.u.i); return 1; }
  if (x.k != K_FLOAT || !isfinite(x.u.f)) return 0;
  char t[400];
  if (x.u.f == floor(x.u.f) && fabs(x.u.f) < 1e21) snprintf(t, sizeof t, "%.0f", x.u.f);
  else fmt_float(x.u.f, t, sizeof t);
  return dec_parse(t, (int64_t)strlen(t), out);
}

/* ---------------------------------------------------------------- Str */
static int is_ws(char c) { return c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\v' || c == '\f'; }
static const char* find_sub(const char* h, int64_t hn, const char* n, int64_t nn) {
  if (nn == 0) return h;
  for (int64_t i = 0; i + nn <= hn; i++) if (h[i] == n[0] && memcmp(h + i, n, (size_t)nn) == 0) return h + i;
  return NULL;
}
static AV rt_Str_byte_len(AV s) { return AV_INT(STR(s)->len); }
static AV rt_Str_char_count(AV s) { return AV_INT(utf8_count(STR(s)->d, STR(s)->len)); }
static AV rt_Str_is_empty(AV s) { return AV_BOOL(STR(s)->len == 0); }
static AV rt_Str_is_ascii_digit(AV s) {
  AStr* t = STR(s);
  if (!t->len) return AV_BOOL(0);
  for (int64_t i = 0; i < t->len; i++) if (t->d[i] < '0' || t->d[i] > '9') return AV_BOOL(0);
  return AV_BOOL(1);
}
static AV rt_Str_is_ascii_letter(AV s) {
  AStr* t = STR(s);
  if (!t->len) return AV_BOOL(0);
  for (int64_t i = 0; i < t->len; i++) {
    char c = t->d[i];
    if (!((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z'))) return AV_BOOL(0);
  }
  return AV_BOOL(1);
}
static AV rt_Str_contains(AV s, AV p) { return AV_BOOL(find_sub(STR(s)->d, STR(s)->len, STR(p)->d, STR(p)->len) != NULL); }
static AV rt_Str_starts_with(AV s, AV p) { return AV_BOOL(STR(p)->len <= STR(s)->len && memcmp(STR(s)->d, STR(p)->d, (size_t)STR(p)->len) == 0); }
static AV rt_Str_ends_with(AV s, AV p) { return AV_BOOL(STR(p)->len <= STR(s)->len && memcmp(STR(s)->d + STR(s)->len - STR(p)->len, STR(p)->d, (size_t)STR(p)->len) == 0); }
static AV rt_Str_strip_prefix(AV s, AV p) {
  return rt_Str_starts_with(s, p).u.i ? aiol_str_new(STR(s)->d + STR(p)->len, STR(s)->len - STR(p)->len) : AV_NONE;
}
static AV rt_Str_strip_suffix(AV s, AV p) {
  return rt_Str_ends_with(s, p).u.i ? aiol_str_new(STR(s)->d, STR(s)->len - STR(p)->len) : AV_NONE;
}
static AV rt_Str_index_of(AV s, AV p) {
  const char* f = find_sub(STR(s)->d, STR(s)->len, STR(p)->d, STR(p)->len);
  return f ? AV_INT(utf8_count(STR(s)->d, f - STR(s)->d)) : AV_NONE;
}
static AV trim_impl(AV s, int start, int end) {
  int64_t a = 0, b = STR(s)->len;
  if (start) while (a < b && is_ws(STR(s)->d[a])) a++;
  if (end) while (b > a && is_ws(STR(s)->d[b - 1])) b--;
  return aiol_str_new(STR(s)->d + a, b - a);
}
static AV rt_Str_trim(AV s) { return trim_impl(s, 1, 1); }
static AV rt_Str_trim_start(AV s) { return trim_impl(s, 1, 0); }
static AV rt_Str_trim_end(AV s) { return trim_impl(s, 0, 1); }
/* Simple case mapping: ASCII, Latin-1, Latin Extended-A, Greek, Cyrillic. */
static uint32_t to_upper_cp(uint32_t c) {
  if (c >= 'a' && c <= 'z') return c - 32;
  if (c < 0x80) return c;
  if (c >= 0xE0 && c <= 0xFE && c != 0xF7) return c - 32;
  if (c == 0xFF) return 0x178;
  if ((c >= 0x100 && c <= 0x137) || (c >= 0x14A && c <= 0x177)) return c & ~1u;
  if ((c >= 0x139 && c <= 0x148) || (c >= 0x179 && c <= 0x17E)) return (c & 1) ? c : c - 1;
  if (c >= 0x3B1 && c <= 0x3C9 && c != 0x3C2) return c - 32;
  if (c == 0x3C2) return 0x3A3;
  if (c >= 0x430 && c <= 0x44F) return c - 32;
  if (c >= 0x450 && c <= 0x45F) return c - 80;
  return c;
}
static uint32_t to_lower_cp(uint32_t c) {
  if (c >= 'A' && c <= 'Z') return c + 32;
  if (c < 0x80) return c;
  if (c >= 0xC0 && c <= 0xDE && c != 0xD7) return c + 32;
  if (c == 0x178) return 0xFF;
  if ((c >= 0x100 && c <= 0x137) || (c >= 0x14A && c <= 0x177)) return c | 1u;
  if ((c >= 0x139 && c <= 0x148) || (c >= 0x179 && c <= 0x17E)) return (c & 1) ? c + 1 : c;
  if (c >= 0x391 && c <= 0x3A9 && c != 0x3A2) return c + 32;
  if (c >= 0x410 && c <= 0x42F) return c + 32;
  if (c >= 0x400 && c <= 0x40F) return c + 80;
  return c;
}
static AV map_cps(AV s, uint32_t (*f)(uint32_t)) {
  SB b = {0};
  int64_t i = 0, n = STR(s)->len;
  while (i < n) sb_utf8(&b, f(utf8_next(STR(s)->d, n, &i)));
  return sb_done(&b);
}
static AV rt_Str_to_upper(AV s) { return map_cps(s, to_upper_cp); }
static AV rt_Str_to_lower(AV s) { return map_cps(s, to_lower_cp); }
static uint32_t ascii_upper_cp(uint32_t c) { return (c >= 'a' && c <= 'z') ? c - 32 : c; }
static uint32_t ascii_lower_cp(uint32_t c) { return (c >= 'A' && c <= 'Z') ? c + 32 : c; }
static AV rt_Str_to_ascii_upper(AV s) { return map_cps(s, ascii_upper_cp); }
static AV rt_Str_to_ascii_lower(AV s) { return map_cps(s, ascii_lower_cp); }
static AV rt_Str_chars(AV s) {
  AV l = aiol_list_new(STR(s)->len);
  int64_t i = 0, n = STR(s)->len;
  while (i < n) {
    int64_t st = i;
    utf8_next(STR(s)->d, n, &i);
    list_push_owned(l, aiol_str_new(STR(s)->d + st, i - st));
  }
  return l;
}
static AV rt_Str_code_points(AV s) {
  AV l = aiol_list_new(STR(s)->len);
  int64_t i = 0, n = STR(s)->len;
  while (i < n) list_push_owned(l, AV_INT((int64_t)utf8_next(STR(s)->d, n, &i)));
  return l;
}
static AV rt_Str_from_code_point(AV c) {
  int64_t v = c.u.i;
  if (v < 0 || v > 0x10FFFF || (v >= 0xD800 && v < 0xE000)) return AV_NONE;
  SB b = {0};
  sb_utf8(&b, (uint32_t)v);
  return sb_done(&b);
}
static AV rt_Str_split(AV s, AV sep) {
  if (STR(sep)->len == 0) return rt_Str_chars(s);
  AV l = aiol_list_new(4);
  const char* p = STR(s)->d;
  int64_t n = STR(s)->len;
  for (;;) {
    const char* f = find_sub(p, n - (p - STR(s)->d), STR(sep)->d, STR(sep)->len);
    if (!f) { list_push_owned(l, aiol_str_new(p, n - (p - STR(s)->d))); break; }
    list_push_owned(l, aiol_str_new(p, f - p));
    p = f + STR(sep)->len;
  }
  return l;
}
static AV rt_Str_words(AV s) {
  AV l = aiol_list_new(4);
  const char* d = STR(s)->d;
  int64_t i = 0, n = STR(s)->len;
  for (;;) {
    while (i < n && is_ws(d[i])) i++;
    if (i == n) break;
    int64_t st = i;
    while (i < n && !is_ws(d[i])) i++;
    list_push_owned(l, aiol_str_new(d + st, i - st));
  }
  return l;
}
static AV rt_Str_lines(AV s) {
  AV l = aiol_list_new(4);
  const char* d = STR(s)->d;
  int64_t n = STR(s)->len, st = 0;
  for (int64_t i = 0; i < n; i++) {
    if (d[i] == '\n') {
      int64_t e = i > st && d[i - 1] == '\r' ? i - 1 : i;
      list_push_owned(l, aiol_str_new(d + st, e - st));
      st = i + 1;
    }
  }
  if (st < n) {
    int64_t e = d[n - 1] == '\r' ? n - 1 : n;
    list_push_owned(l, aiol_str_new(d + st, e - st));
  }
  return l;
}
static AV rt_Str_replace(AV s, AV from, AV to) {
  if (STR(from)->len == 0) return aiol_rt(s);
  SB b = {0};
  const char* p = STR(s)->d;
  const char* end = p + STR(s)->len;
  for (;;) {
    const char* f = find_sub(p, end - p, STR(from)->d, STR(from)->len);
    if (!f) { sb_add(&b, p, end - p); break; }
    sb_add(&b, p, f - p);
    sb_add(&b, STR(to)->d, STR(to)->len);
    p = f + STR(from)->len;
  }
  return sb_done(&b);
}
static AV rt_Str_repeat(AV s, AV n) {
  if (n.u.i < 0) aiol_panic("repeat count is negative");
  SB b = {0};
  for (int64_t i = 0; i < n.u.i; i++) sb_add(&b, STR(s)->d, STR(s)->len);
  return sb_done(&b);
}
static AV pad_impl(AV s, AV w, AV fill, int start) {
  if (utf8_count(STR(fill)->d, STR(fill)->len) != 1) aiol_panic("pad fill must be one character");
  int64_t n = utf8_count(STR(s)->d, STR(s)->len);
  if (n >= w.u.i) return aiol_rt(s);
  SB b = {0};
  if (!start) sb_add(&b, STR(s)->d, STR(s)->len);
  for (int64_t i = n; i < w.u.i; i++) sb_add(&b, STR(fill)->d, STR(fill)->len);
  if (start) sb_add(&b, STR(s)->d, STR(s)->len);
  return sb_done(&b);
}
static AV rt_Str_pad_start(AV s, AV w, AV fill) { return pad_impl(s, w, fill, 1); }
static AV rt_Str_pad_end(AV s, AV w, AV fill) { return pad_impl(s, w, fill, 0); }
static AV rt_Str_slice(AV s, AV a, AV b) {
  int64_t n = utf8_count(STR(s)->d, STR(s)->len);
  int64_t x = a.u.i < 0 ? 0 : a.u.i > n ? n : a.u.i;
  int64_t y = b.u.i < x ? x : b.u.i > n ? n : b.u.i;
  int64_t bx = utf8_offset(STR(s)->d, STR(s)->len, x), by = utf8_offset(STR(s)->d, STR(s)->len, y);
  return aiol_str_new(STR(s)->d + bx, by - bx);
}

/* ---------------------------------------------------------------- Bytes */
static AV rt_Str_to_bytes(AV s) { return aiol_bytes_new(STR(s)->d, STR(s)->len); }
static AV rt_Bytes_from_list(AV xs) {
  AList* l = LIST(xs);
  SB b = {0};
  for (int64_t i = 0; i < l->len; i++) {
    int64_t x = l->items[i].u.i;
    if (x < 0 || x > 255) {
      free(b.d);
      char m[96];
      snprintf(m, sizeof m, "a byte is 0 to 255, got %lld at %lld", (long long)x, (long long)i);
      return std_msg_err("std.core.ValidationError", aiol_cstr(m));
    }
    sb_putc(&b, (char)x);
  }
  return ok_owned(sb_done_bytes(&b));
}
static int hex_digit(char c) {
  return c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'f' ? c - 'a' + 10 : c >= 'A' && c <= 'F' ? c - 'A' + 10 : -1;
}
static AV rt_Bytes_from_hex(AV t) {
  AStr* s = STR(t);
  if (s->len % 2) return parse_err("hex needs two digits a byte: ", t);
  SB b = {0};
  for (int64_t i = 0; i < s->len; i += 2) {
    int hi = hex_digit(s->d[i]), lo = hex_digit(s->d[i + 1]);
    if (hi < 0 || lo < 0) { free(b.d); return parse_err("invalid hex: ", t); }
    sb_putc(&b, (char)(hi * 16 + lo));
  }
  return ok_owned(sb_done_bytes(&b));
}
static AV rt_Bytes_len(AV b) { return AV_INT(STR(b)->len); }
static AV rt_Bytes_is_empty(AV b) { return AV_BOOL(STR(b)->len == 0); }
static AV rt_Bytes_get(AV b, AV i) { return i.u.i >= 0 && i.u.i < STR(b)->len ? AV_INT((unsigned char)STR(b)->d[i.u.i]) : AV_NONE; }
static AV rt_Bytes_slice(AV b, AV a, AV e) {
  int64_t n = STR(b)->len;
  int64_t x = a.u.i < 0 ? 0 : a.u.i > n ? n : a.u.i;
  int64_t y = e.u.i < x ? x : e.u.i > n ? n : e.u.i;
  return aiol_bytes_new(STR(b)->d + x, y - x);
}
static AV rt_Bytes_to_list(AV b) {
  AV l = aiol_list_new(STR(b)->len);
  for (int64_t i = 0; i < STR(b)->len; i++) list_push_owned(l, AV_INT((unsigned char)STR(b)->d[i]));
  return l;
}
static AV rt_Bytes_to_hex(AV b) {
  static const char* hex = "0123456789abcdef";
  SB s = {0};
  for (int64_t i = 0; i < STR(b)->len; i++) {
    unsigned char c = (unsigned char)STR(b)->d[i];
    sb_putc(&s, hex[c >> 4]);
    sb_putc(&s, hex[c & 15]);
  }
  return sb_done(&s);
}
static AV rt_Bytes_to_text_lossy(AV b) { return aiol_text(STR(b)->d, STR(b)->len); }
static AV rt_Bytes_to_text(AV b) {
  AV t = aiol_text(STR(b)->d, STR(b)->len);
  /* Valid UTF-8 comes back unchanged; any repair changes the bytes. */
  if (STR(t)->len == STR(b)->len && memcmp(STR(t)->d, STR(b)->d, (size_t)STR(b)->len) == 0) return t;
  aiol_release(t);
  return AV_NONE;
}
static AV rt_Bytes_starts_with(AV b, AV p) {
  return AV_BOOL(STR(p)->len <= STR(b)->len && memcmp(STR(b)->d, STR(p)->d, (size_t)STR(p)->len) == 0);
}
static AV rt_Bytes_index_of(AV b, AV p, AV from) {
  int64_t n = STR(b)->len, m = STR(p)->len, i = from.u.i < 0 ? 0 : from.u.i;
  for (; i + m <= n; i++) if (memcmp(STR(b)->d + i, STR(p)->d, (size_t)m) == 0) return AV_INT(i);
  return AV_NONE;
}
static void uint_size_check(int64_t size) {
  if (size < 1 || size > 6) {
    char m[64];
    snprintf(m, sizeof m, "uint size must be 1 to 6, got %lld", (long long)size);
    aiol_panic(m);
  }
}
static AV rt_Bytes_uint_be(AV b, AV at, AV size) {
  uint_size_check(size.u.i);
  if (at.u.i < 0 || at.u.i > STR(b)->len - size.u.i) return AV_NONE;
  int64_t v = 0;
  for (int64_t i = 0; i < size.u.i; i++) v = v * 256 + (unsigned char)STR(b)->d[at.u.i + i];
  return AV_INT(v);
}
static AV rt_Bytes_uint_le(AV b, AV at, AV size) {
  uint_size_check(size.u.i);
  if (at.u.i < 0 || at.u.i > STR(b)->len - size.u.i) return AV_NONE;
  int64_t v = 0;
  for (int64_t i = size.u.i - 1; i >= 0; i--) v = v * 256 + (unsigned char)STR(b)->d[at.u.i + i];
  return AV_INT(v);
}
/* Two's complement: the unsigned number less 256^size when its top bit is set. */
static AV bytes_signed(AV u, int64_t size) {
  if (u.k != K_INT) return u;
  int64_t full = (int64_t)1 << (8 * size);
  return AV_INT(u.u.i >= full / 2 ? u.u.i - full : u.u.i);
}
static AV rt_Bytes_int_be(AV b, AV at, AV size) { return bytes_signed(rt_Bytes_uint_be(b, at, size), size.u.i); }
static AV rt_Bytes_int_le(AV b, AV at, AV size) { return bytes_signed(rt_Bytes_uint_le(b, at, size), size.u.i); }
static AV bytes_from_uint(AV value, AV size, int big) {
  uint_size_check(size.u.i);
  int64_t n = size.u.i, v = value.u.i;
  if (v < 0 || v >= ((int64_t)1 << (8 * n))) {
    char m[96];
    snprintf(m, sizeof m, "%lld does not fit in %lld unsigned bytes", (long long)v, (long long)n);
    aiol_panic(m);
  }
  char d[6];
  for (int64_t i = 0; i < n; i++) d[big ? n - 1 - i : i] = (char)((v >> (8 * i)) & 255);
  return aiol_bytes_new(d, n);
}
static AV rt_Bytes_from_uint_be(AV value, AV size) { return bytes_from_uint(value, size, 1); }
static AV rt_Bytes_from_uint_le(AV value, AV size) { return bytes_from_uint(value, size, 0); }

/* ---------------------------------------------------------------- List */
#define LEN(v) (LIST(v)->len)
#define AT(v, i) (LIST(v)->items[i])
static AV rt_List_len(AV xs) { return AV_INT(LEN(xs)); }
static AV rt_List_is_empty(AV xs) { return AV_BOOL(LEN(xs) == 0); }
static AV rt_List_get(AV xs, AV i) { return i.u.i >= 0 && i.u.i < LEN(xs) ? aiol_rt(AT(xs, i.u.i)) : AV_NONE; }
static AV rt_List_first(AV xs) { return LEN(xs) ? aiol_rt(AT(xs, 0)) : AV_NONE; }
static AV rt_List_last(AV xs) { return LEN(xs) ? aiol_rt(AT(xs, LEN(xs) - 1)) : AV_NONE; }
static AV rt_List_index_of(AV xs, AV x) {
  for (int64_t i = 0; i < LEN(xs); i++) if (aiol_eq(AT(xs, i), x)) return AV_INT(i);
  return AV_NONE;
}
static AV rt_List_contains(AV xs, AV x) { return AV_BOOL(rt_List_index_of(xs, x).k == K_INT); }
static AV rt_List_push(AV* xs, AV x) { make_unique(xs); list_push_owned(*xs, aiol_rt(x)); return AV_UNIT; }
static AV rt_List_pop(AV* xs) {
  if (LEN(*xs) == 0) return AV_NONE;
  make_unique(xs);
  return LIST(*xs)->items[--LIST(*xs)->len];
}
static AV rt_List_insert(AV* xs, AV i, AV x) {
  if (i.u.i < 0 || i.u.i > LEN(*xs)) index_check(i.u.i, LEN(*xs));
  make_unique(xs);
  list_push_owned(*xs, AV_UNIT);
  AList* l = LIST(*xs);
  memmove(l->items + i.u.i + 1, l->items + i.u.i, sizeof(AV) * (size_t)(l->len - 1 - i.u.i));
  l->items[i.u.i] = aiol_rt(x);
  return AV_UNIT;
}
static AV rt_List_remove_at(AV* xs, AV i) {
  index_check(i.u.i, LEN(*xs));
  make_unique(xs);
  AList* l = LIST(*xs);
  AV r = l->items[i.u.i];
  memmove(l->items + i.u.i, l->items + i.u.i + 1, sizeof(AV) * (size_t)(l->len - 1 - i.u.i));
  l->len--;
  return r;
}
static AV rt_List_clear(AV* xs) {
  make_unique(xs);
  for (int64_t i = 0; i < LEN(*xs); i++) aiol_release(AT(*xs, i));
  LIST(*xs)->len = 0;
  return AV_UNIT;
}
/* Stable merge sort of `xs` by `keys` (parallel arrays). */
static void msort(AV* xs, AV* keys, AV* tx, AV* tk, int64_t n) {
  if (n < 2) return;
  int64_t m = n / 2;
  msort(xs, keys, tx, tk, m);
  msort(xs + m, keys + m, tx, tk, n - m);
  int64_t i = 0, j = m, k = 0;
  while (i < m && j < n) {
    if (aiol_cmp(keys[j], keys[i]) < 0) { tx[k] = xs[j]; tk[k++] = keys[j++]; }
    else { tx[k] = xs[i]; tk[k++] = keys[i++]; }
  }
  while (i < m) { tx[k] = xs[i]; tk[k++] = keys[i++]; }
  while (j < n) { tx[k] = xs[j]; tk[k++] = keys[j++]; }
  memcpy(xs, tx, sizeof(AV) * (size_t)n);
  memcpy(keys, tk, sizeof(AV) * (size_t)n);
}
static void sort_items(AV* xs, AV* keys, int64_t n) {
  AV* tx = xmalloc(sizeof(AV) * (size_t)(n ? n : 1));
  AV* tk = xmalloc(sizeof(AV) * (size_t)(n ? n : 1));
  msort(xs, keys, tx, tk, n);
  free(tx);
  free(tk);
}
static AV rt_List_sort(AV* xs) {
  make_unique(xs);
  AList* l = LIST(*xs);
  AV* keys = xmalloc(sizeof(AV) * (size_t)(l->len ? l->len : 1));
  memcpy(keys, l->items, sizeof(AV) * (size_t)l->len);
  sort_items(l->items, keys, l->len);
  free(keys);
  return AV_UNIT;
}
static AV rt_List_sorted(AV xs) { AV c = aiol_list_of(LEN(xs), LIST(xs)->items); rt_List_sort(&c); return c; }
static AV rt_List_sorted_by(AV xs, AV f) {
  AV c = aiol_list_of(LEN(xs), LIST(xs)->items);
  int64_t n = LEN(c);
  AV* keys = xmalloc(sizeof(AV) * (size_t)(n ? n : 1));
  for (int64_t i = 0; i < n; i++) keys[i] = call1(f, AT(c, i));
  sort_items(LIST(c)->items, keys, n);
  for (int64_t i = 0; i < n; i++) aiol_release(keys[i]);
  free(keys);
  return c;
}
static AV rt_List_map(AV xs, AV f) {
  AV out = aiol_list_new(LEN(xs));
  for (int64_t i = 0; i < LEN(xs); i++) list_push_owned(out, call1(f, AT(xs, i)));
  return out;
}
static AV rt_List_filter(AV xs, AV f) {
  AV out = aiol_list_new(4);
  for (int64_t i = 0; i < LEN(xs); i++) if (call1(f, AT(xs, i)).u.i) list_push_owned(out, aiol_rt(AT(xs, i)));
  return out;
}
static AV rt_List_find(AV xs, AV f) {
  for (int64_t i = 0; i < LEN(xs); i++) if (call1(f, AT(xs, i)).u.i) return aiol_rt(AT(xs, i));
  return AV_NONE;
}
static AV rt_List_any(AV xs, AV f) {
  for (int64_t i = 0; i < LEN(xs); i++) if (call1(f, AT(xs, i)).u.i) return AV_BOOL(1);
  return AV_BOOL(0);
}
static AV rt_List_all(AV xs, AV f) {
  for (int64_t i = 0; i < LEN(xs); i++) if (!call1(f, AT(xs, i)).u.i) return AV_BOOL(0);
  return AV_BOOL(1);
}
static AV rt_List_count(AV xs, AV f) {
  int64_t n = 0;
  for (int64_t i = 0; i < LEN(xs); i++) if (call1(f, AT(xs, i)).u.i) n++;
  return AV_INT(n);
}
static AV rt_List_fold(AV xs, AV init, AV f) {
  AV acc = aiol_rt(init);
  for (int64_t i = 0; i < LEN(xs); i++) {
    AV next = call2(f, acc, AT(xs, i));
    aiol_release(acc);
    acc = next;
  }
  return acc;
}
static AV rt_List_flat_map(AV xs, AV f) {
  AV out = aiol_list_new(4);
  for (int64_t i = 0; i < LEN(xs); i++) {
    AV part = call1(f, AT(xs, i));
    for (int64_t j = 0; j < LEN(part); j++) list_push_owned(out, aiol_rt(AT(part, j)));
    aiol_release(part);
  }
  return out;
}
static AV rt_List_reversed(AV xs) {
  AV out = aiol_list_new(LEN(xs));
  for (int64_t i = LEN(xs) - 1; i >= 0; i--) list_push_owned(out, aiol_rt(AT(xs, i)));
  return out;
}
static AV rt_List_slice(AV xs, AV a, AV b) {
  int64_t n = LEN(xs);
  int64_t x = a.u.i < 0 ? 0 : a.u.i > n ? n : a.u.i;
  int64_t y = b.u.i < x ? x : b.u.i > n ? n : b.u.i;
  return aiol_list_of(y - x, LIST(xs)->items + x);
}
static AV rt_List_take(AV xs, AV n) { return rt_List_slice(xs, AV_INT(0), n); }
static AV rt_List_skip(AV xs, AV n) { return rt_List_slice(xs, n, AV_INT(LEN(xs))); }
static AV rt_List_enumerate(AV xs) {
  AV out = aiol_list_new(LEN(xs));
  for (int64_t i = 0; i < LEN(xs); i++) {
    AV pair[2] = {AV_INT(i), AT(xs, i)};
    list_push_owned(out, aiol_rec(ADT_TUPLE, 0, 2, pair));
  }
  return out;
}
static AV rt_List_zip(AV xs, AV ys) {
  int64_t n = LEN(xs) < LEN(ys) ? LEN(xs) : LEN(ys);
  AV out = aiol_list_new(n);
  for (int64_t i = 0; i < n; i++) {
    AV pair[2] = {AT(xs, i), AT(ys, i)};
    list_push_owned(out, aiol_rec(ADT_TUPLE, 0, 2, pair));
  }
  return out;
}
static AV rt_List_join(int td, AV xs, AV sep) {
  SB b = {0};
  for (int64_t i = 0; i < LEN(xs); i++) {
    if (i) sb_add(&b, STR(sep)->d, STR(sep)->len);
    AV s = aiol_show(AT(xs, i), td);
    sb_add(&b, STR(s)->d, STR(s)->len);
    aiol_release(s);
  }
  return sb_done(&b);
}
static AV rt_List_max(AV xs) {
  if (!LEN(xs)) return AV_NONE;
  AV m = AT(xs, 0);
  for (int64_t i = 1; i < LEN(xs); i++) if (aiol_cmp(AT(xs, i), m) > 0) m = AT(xs, i);
  return aiol_rt(m);
}
static AV rt_List_min(AV xs) {
  if (!LEN(xs)) return AV_NONE;
  AV m = AT(xs, 0);
  for (int64_t i = 1; i < LEN(xs); i++) if (aiol_cmp(AT(xs, i), m) < 0) m = AT(xs, i);
  return aiol_rt(m);
}
static AV rt_List_sum(int td, AV xs) {
  if (g_tds[td].k == TD_DECIMAL) {
    AV s = dec_of_int(0);
    for (int64_t i = 0; i < LEN(xs); i++) { AV t = rt_Decimal_add(s, AT(xs, i)); aiol_release(s); s = t; }
    return s;
  }
  int is_float = g_tds[td].k == TD_FLOAT;
  AV s = is_float ? AV_FLOAT(0) : AV_INT(0);
  for (int64_t i = 0; i < LEN(xs); i++) s = is_float ? AV_FLOAT(s.u.f + AT(xs, i).u.f) : aiol_iadd(s, AT(xs, i));
  return s;
}

/* ---------------------------------------------------------------- Map / Set */
static AV rt_Map_len(AV m) { return AV_INT(MAP_RAW(m)->len - MAP_RAW(m)->dead); }
static AV rt_Map_is_empty(AV m) { return AV_BOOL(MAP_RAW(m)->len == MAP_RAW(m)->dead); }
static AV rt_Map_get(AV m, AV k) { return aiol_map_get(m, k); }
static AV rt_Map_contains_key(AV m, AV k) { return AV_BOOL(map_find(MAP_RAW(m), k) >= 0); }
static AV rt_Map_insert(AV* m, AV k, AV v) { aiol_map_set(m, k, v); return AV_UNIT; }
static AV rt_Map_remove(AV* m, AV k) { make_unique(m); map_del(MAP_RAW(*m), k); return AV_UNIT; }
static AV rt_Map_keys(AV m) { return aiol_list_of(MAP(m)->len, MAP(m)->keys); }
static AV rt_Map_values(AV m) { return aiol_list_of(MAP(m)->len, MAP(m)->vals); }
static AV rt_Map_entries(AV m) {
  AV out = aiol_list_new(MAP(m)->len);
  for (int64_t i = 0; i < MAP(m)->len; i++) {
    AV pair[2] = {MAP(m)->keys[i], MAP(m)->vals[i]};
    list_push_owned(out, aiol_rec(ADT_TUPLE, 0, 2, pair));
  }
  return out;
}
static AV rt_Set_from(AV xs) {
  AV s = aiol_map_new(1);
  for (int64_t i = 0; i < LEN(xs); i++) map_put(MAP(s), AT(xs, i), AV_UNIT);
  return s;
}
static AV rt_Set_len(AV s) { return AV_INT(MAP_RAW(s)->len - MAP_RAW(s)->dead); }
static AV rt_Set_is_empty(AV s) { return AV_BOOL(MAP_RAW(s)->len == MAP_RAW(s)->dead); }
static AV rt_Set_contains(AV s, AV x) { return AV_BOOL(map_find(MAP_RAW(s), x) >= 0); }
static AV rt_Set_insert(AV* s, AV x) { make_unique(s); map_put(MAP_RAW(*s), x, AV_UNIT); return AV_UNIT; }
static AV rt_Set_remove(AV* s, AV x) { make_unique(s); map_del(MAP_RAW(*s), x); return AV_UNIT; }
static AV rt_Set_to_list(AV s) { return aiol_list_of(MAP(s)->len, MAP(s)->keys); }

/* ---------------------------------------------------------------- Opt / Result */
static AV rt_Opt_is_some(AV o) { return AV_BOOL(o.k != K_NONE); }
static AV rt_Opt_is_none(AV o) { return AV_BOOL(o.k == K_NONE); }
static AV rt_Opt_map(AV o, AV f) { return o.k == K_NONE ? AV_NONE : call1(f, o); }
static AV rt_Opt_and_then(AV o, AV f) { return o.k == K_NONE ? AV_NONE : call1(f, o); }
static AV rt_Opt_ok_or(AV o, AV e) { return o.k == K_NONE ? aiol_err(e) : aiol_ok(o); }
static AV rt_Result_is_ok(AV r) { return AV_BOOL(REC(r)->tag == 0); }
static AV rt_Result_is_err(AV r) { return AV_BOOL(REC(r)->tag != 0); }
static AV rt_Result_ok(AV r) { return REC(r)->tag == 0 ? aiol_rt(REC(r)->f[0]) : AV_NONE; }
static AV rt_Result_err(AV r) { return REC(r)->tag != 0 ? aiol_rt(REC(r)->f[0]) : AV_NONE; }
static AV rt_Result_map(AV r, AV f) { return REC(r)->tag == 0 ? ok_owned(call1(f, REC(r)->f[0])) : aiol_rt(r); }
static AV rt_Result_map_err(AV r, AV f) { return REC(r)->tag != 0 ? err_owned(call1(f, REC(r)->f[0])) : aiol_rt(r); }
static AV rt_Result_and_then(AV r, AV f) { return REC(r)->tag == 0 ? call1(f, REC(r)->f[0]) : aiol_rt(r); }
static AV rt_Result_unwrap_or(AV r, AV d) { return aiol_rt(REC(r)->tag == 0 ? REC(r)->f[0] : d); }
static AV rt_Result_unwrap_or_else(AV r, AV f) { return REC(r)->tag == 0 ? aiol_rt(REC(r)->f[0]) : call1(f, REC(r)->f[0]); }

/* ---------------------------------------------------------------- Url / FakeNet */
static AV rt_std_core_Url_parse(AV s) {
  const char* p = STR(s)->d;
  int64_t n = STR(s)->len, i = 0;
  int ok = n > 0 && ((p[0] >= 'a' && p[0] <= 'z') || (p[0] >= 'A' && p[0] <= 'Z'));
  while (ok && i < n && p[i] != ':') {
    char c = p[i];
    if (!((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '+' || c == '-' || c == '.')) ok = 0;
    i++;
  }
  if (!ok || i >= n - 1) return parse_err("invalid URL: ", s);
  for (int64_t j = 0; j < n; j++) if (p[j] == ' ' || (unsigned char)p[j] < 0x20) return parse_err("invalid URL: ", s);
  return aiol_ok(s);
}
static AV rt_std_core_Url_to_str(AV u) { return aiol_rt(u); }
static int hex_val(char c) {
  if (c >= '0' && c <= '9') return c - '0';
  if (c >= 'a' && c <= 'f') return c - 'a' + 10;
  if (c >= 'A' && c <= 'F') return c - 'A' + 10;
  return -1;
}
static AV rt_std_core_Url_decode(AV s) {
  const char* p = STR(s)->d;
  int64_t n = STR(s)->len, k = 0;
  char* buf = xmalloc((size_t)n + 1);
  for (int64_t i = 0; i < n; i++) {
    int hi = p[i] == '%' && i + 2 < n ? hex_val(p[i + 1]) : -1;
    int lo = hi >= 0 ? hex_val(p[i + 2]) : -1;
    if (lo >= 0) {
      buf[k++] = (char)(hi * 16 + lo);
      i += 2;
    } else {
      buf[k++] = p[i];
    }
  }
  AV r = aiol_text(buf, k);
  free(buf);
  return r;
}
static AV rt_std_core_FakeNet_respond(AV status, AV body) {
  AV fs[2] = {status, body};
  return aiol_rec(ADT_NET, 0, 2, fs);
}

/* ---------------------------------------------------------------- JSON */
static void json_str_into(SB* b, const char* s, int64_t n) {
  static const char* hex = "0123456789abcdef";
  sb_putc(b, '"');
  for (int64_t i = 0; i < n; i++) {
    unsigned char c = (unsigned char)s[i];
    switch (c) {
      case '"': sb_puts(b, "\\\""); break;
      case '\\': sb_puts(b, "\\\\"); break;
      case '\n': sb_puts(b, "\\n"); break;
      case '\r': sb_puts(b, "\\r"); break;
      case '\t': sb_puts(b, "\\t"); break;
      case '\b': sb_puts(b, "\\b"); break;
      case '\f': sb_puts(b, "\\f"); break;
      default:
        if (c < 0x20) { sb_puts(b, "\\u00"); sb_putc(b, hex[c >> 4]); sb_putc(b, hex[c & 15]); }
        else sb_putc(b, (char)c);
    }
  }
  sb_putc(b, '"');
}
/* Bytes in JSON are standard base64 text with padding. */
static const char B64[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
static void b64_into(SB* b, const unsigned char* d, int64_t n) {
  sb_putc(b, '"');
  for (int64_t i = 0; i < n; i += 3) {
    uint32_t x = (uint32_t)d[i] << 16 | (i + 1 < n ? (uint32_t)d[i + 1] << 8 : 0) | (i + 2 < n ? d[i + 2] : 0);
    sb_putc(b, B64[x >> 18 & 63]);
    sb_putc(b, B64[x >> 12 & 63]);
    sb_putc(b, i + 1 < n ? B64[x >> 6 & 63] : '=');
    sb_putc(b, i + 2 < n ? B64[x & 63] : '=');
  }
  sb_putc(b, '"');
}
static int b64_decode(const char* s, int64_t n, AV* out) {
  if (n % 4) return 0;
  SB b = {0};
  for (int64_t i = 0; i < n; i += 4) {
    uint32_t x = 0;
    int pad = 0;
    for (int k = 0; k < 4; k++) {
      char c = s[i + k];
      const char* p = c ? strchr(B64, c) : NULL;
      if (c == '=' && i + 4 == n && k >= 2 && (k == 3 || s[i + 3] == '=')) { pad++; x <<= 6; continue; }
      if (!p || pad) { free(b.d); return 0; }
      x = x << 6 | (uint32_t)(p - B64);
    }
    sb_putc(&b, (char)(x >> 16));
    if (pad < 2) sb_putc(&b, (char)(x >> 8));
    if (pad < 1) sb_putc(&b, (char)x);
  }
  *out = sb_done_bytes(&b);
  return 1;
}
static void json_enc(SB* b, AV v, int td) {
  const ATd* d = td >= 0 ? &g_tds[td] : NULL;
  char t[64];
  switch (v.k) {
    case K_UNIT: case K_NONE: sb_puts(b, "null"); return;
    case K_BOOL: sb_puts(b, v.u.i ? "true" : "false"); return;
    case K_INT: snprintf(t, sizeof t, "%lld", (long long)v.u.i); sb_puts(b, t); return;
    case K_FLOAT: if (!isfinite(v.u.f)) sb_puts(b, "null"); else { fmt_float(v.u.f, t, sizeof t); sb_puts(b, t); } return;
    case K_STR: json_str_into(b, STR(v)->d, STR(v)->len); return;
    case K_BYTES: b64_into(b, (const unsigned char*)STR(v)->d, STR(v)->len); return;
    case K_CLO: sb_puts(b, "null"); return;
    case K_DEC: dec_into(b, DEC(v)); return;
    default: break;
  }
  while (d && d->k == TD_OPT) d = &g_tds[d->a];
  if (v.k == K_LIST || v.k == K_SET) {
    int et = d && (d->k == TD_LIST || d->k == TD_SET) ? d->a : -1;
    AV* items = v.k == K_LIST ? LIST(v)->items : MAP(v)->keys;
    int64_t n = v.k == K_LIST ? LIST(v)->len : MAP(v)->len;
    sb_putc(b, '[');
    for (int64_t i = 0; i < n; i++) { if (i) sb_putc(b, ','); json_enc(b, items[i], et); }
    sb_putc(b, ']');
    return;
  }
  if (v.k == K_MAP) {
    AMap* m = MAP(v);
    int kt = d && d->k == TD_MAP ? d->a : -1, vt = d && d->k == TD_MAP ? d->b : -1;
    int str_keys = kt >= 0 ? g_tds[kt].k == TD_STR : (m->len == 0 || m->keys[0].k == K_STR);
    if (str_keys) {
      sb_putc(b, '{');
      for (int64_t i = 0; i < m->len; i++) {
        if (i) sb_putc(b, ',');
        json_str_into(b, STR(m->keys[i])->d, STR(m->keys[i])->len);
        sb_putc(b, ':');
        json_enc(b, m->vals[i], vt);
      }
      sb_putc(b, '}');
    } else {
      sb_putc(b, '[');
      for (int64_t i = 0; i < m->len; i++) {
        if (i) sb_putc(b, ',');
        sb_putc(b, '[');
        json_enc(b, m->keys[i], kt);
        sb_putc(b, ',');
        json_enc(b, m->vals[i], vt);
        sb_putc(b, ']');
      }
      sb_putc(b, ']');
    }
    return;
  }
  ARec* r = REC(v);
  if (r->adt == ADT_TUPLE) {
    sb_putc(b, '[');
    for (int64_t i = 0; i < r->n; i++) { if (i) sb_putc(b, ','); json_enc(b, r->f[i], d && d->k == TD_TUPLE && i < d->n ? d->ts[i] : -1); }
    sb_putc(b, ']');
    return;
  }
  if (r->adt == ADT_RESULT) {
    sb_puts(b, r->tag == 0 ? "{\"ok\":" : "{\"err\":");
    json_enc(b, r->f[0], d && d->k == TD_RESULT ? (r->tag == 0 ? d->a : d->b) : -1);
    sb_putc(b, '}');
    return;
  }
  if (r->adt < 0) { sb_puts(b, "null"); return; }
  const AAdt* a = &g_adts[r->adt];
  int same = d && (d->k == TD_RECORD || d->k == TD_ENUM) && d->adt == r->adt;
  if (!a->is_enum) {
    sb_putc(b, '{');
    for (int64_t i = 0; i < r->n; i++) {
      if (i) sb_putc(b, ',');
      json_str_into(b, a->fields[i], (int64_t)strlen(a->fields[i]));
      sb_putc(b, ':');
      json_enc(b, r->f[i], same ? d->ts[i] : -1);
    }
    sb_putc(b, '}');
    return;
  }
  if (strcmp(a->qual, "std.json.Value") == 0) {
    /* json.Value is written as the JSON it stands for. */
    if (r->n == 0) { sb_puts(b, "null"); return; }
    json_enc(b, r->f[0], -1);
    return;
  }
  const AAdtVar* var = &a->vars[r->tag];
  if (r->n == 0) { json_str_into(b, var->name, (int64_t)strlen(var->name)); return; }
  int off = 0;
  for (int i = 0; i < r->tag; i++) off += a->vars[i].n;
  sb_putc(b, '{');
  json_str_into(b, var->name, (int64_t)strlen(var->name));
  sb_puts(b, ":{");
  for (int64_t i = 0; i < r->n; i++) {
    if (i) sb_putc(b, ',');
    json_str_into(b, var->fields[i], (int64_t)strlen(var->fields[i]));
    sb_putc(b, ':');
    json_enc(b, r->f[i], same ? d->ts[off + i] : -1);
  }
  sb_puts(b, "}}");
}
static AV rt_std_json_encode(int td, AV v) {
  SB b = {0};
  json_enc(&b, v, td);
  return sb_done(&b);
}

/* JSON text → generic value (object = Map<Str, _>, number = Int or Float). */
typedef struct JP { const char* s; int64_t i, n; const char* err; } JP;
static void jp_ws(JP* p) { while (p->i < p->n && (p->s[p->i] == ' ' || p->s[p->i] == '\t' || p->s[p->i] == '\n' || p->s[p->i] == '\r')) p->i++; }
static int jp_hex4(JP* p, uint32_t* out) {
  if (p->i + 4 > p->n) return 0;
  uint32_t c = 0;
  for (int k = 0; k < 4; k++) {
    char h = p->s[p->i++];
    c <<= 4;
    if (h >= '0' && h <= '9') c |= (uint32_t)(h - '0');
    else if (h >= 'a' && h <= 'f') c |= (uint32_t)(h - 'a' + 10);
    else if (h >= 'A' && h <= 'F') c |= (uint32_t)(h - 'A' + 10);
    else return 0;
  }
  *out = c;
  return 1;
}
static AV jp_value(JP* p, int depth);
static AV jp_string(JP* p) {
  SB b = {0};
  p->i++;
  while (p->i < p->n && p->s[p->i] != '"') {
    char c = p->s[p->i++];
    if ((unsigned char)c < 0x20) { p->err = "control character in string"; free(b.d); return AV_UNIT; }
    if (c != '\\') { sb_putc(&b, c); continue; }
    if (p->i >= p->n) break;
    char e = p->s[p->i++];
    uint32_t cp;
    switch (e) {
      case '"': sb_putc(&b, '"'); break;
      case '\\': sb_putc(&b, '\\'); break;
      case '/': sb_putc(&b, '/'); break;
      case 'b': sb_putc(&b, '\b'); break;
      case 'f': sb_putc(&b, '\f'); break;
      case 'n': sb_putc(&b, '\n'); break;
      case 'r': sb_putc(&b, '\r'); break;
      case 't': sb_putc(&b, '\t'); break;
      case 'u':
        if (!jp_hex4(p, &cp)) { p->err = "bad \\u escape"; free(b.d); return AV_UNIT; }
        if (cp >= 0xD800 && cp < 0xDC00 && p->i + 6 <= p->n && p->s[p->i] == '\\' && p->s[p->i + 1] == 'u') {
          uint32_t lo;
          int64_t back = p->i;
          p->i += 2;
          if (jp_hex4(p, &lo) && lo >= 0xDC00 && lo < 0xE000) cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
          else p->i = back;
        }
        sb_utf8(&b, cp);
        break;
      default: p->err = "bad escape"; free(b.d); return AV_UNIT;
    }
  }
  if (p->i >= p->n) { p->err = "unterminated string"; free(b.d); return AV_UNIT; }
  p->i++;
  return sb_done(&b);
}
static AV jp_value(JP* p, int depth) {
  jp_ws(p);
  if (depth > 512) { p->err = "nesting too deep"; return AV_UNIT; }
  if (p->i >= p->n) { p->err = "unexpected end of input"; return AV_UNIT; }
  char c = p->s[p->i];
  if (c == '{') {
    p->i++;
    AV m = aiol_map_new(0);
    jp_ws(p);
    if (p->i < p->n && p->s[p->i] == '}') { p->i++; return m; }
    for (;;) {
      jp_ws(p);
      if (p->i >= p->n || p->s[p->i] != '"') { p->err = "expected a property name"; return m; }
      AV k = jp_string(p);
      if (p->err) return m;
      jp_ws(p);
      if (p->i >= p->n || p->s[p->i] != ':') { aiol_release(k); p->err = "expected ':'"; return m; }
      p->i++;
      AV v = jp_value(p, depth + 1);
      map_put(MAP(m), k, v);
      aiol_release(k);
      aiol_release(v);
      if (p->err) return m;
      jp_ws(p);
      if (p->i < p->n && p->s[p->i] == ',') { p->i++; continue; }
      if (p->i < p->n && p->s[p->i] == '}') { p->i++; return m; }
      p->err = "expected ',' or '}'";
      return m;
    }
  }
  if (c == '[') {
    p->i++;
    AV l = aiol_list_new(4);
    jp_ws(p);
    if (p->i < p->n && p->s[p->i] == ']') { p->i++; return l; }
    for (;;) {
      list_push_owned(l, jp_value(p, depth + 1));
      if (p->err) return l;
      jp_ws(p);
      if (p->i < p->n && p->s[p->i] == ',') { p->i++; continue; }
      if (p->i < p->n && p->s[p->i] == ']') { p->i++; return l; }
      p->err = "expected ',' or ']'";
      return l;
    }
  }
  if (c == '"') return jp_string(p);
  if (p->n - p->i >= 4 && memcmp(p->s + p->i, "true", 4) == 0) { p->i += 4; return AV_BOOL(1); }
  if (p->n - p->i >= 5 && memcmp(p->s + p->i, "false", 5) == 0) { p->i += 5; return AV_BOOL(0); }
  if (p->n - p->i >= 4 && memcmp(p->s + p->i, "null", 4) == 0) { p->i += 4; return AV_NONE; }
  if (c == '-' || (c >= '0' && c <= '9')) {
    /* The JSON number grammar exactly: -?(0|[1-9][0-9]*)(.[0-9]+)?([eE][+-]?[0-9]+)? */
#define JP_DIGIT (p->i < p->n && p->s[p->i] >= '0' && p->s[p->i] <= '9')
    int64_t st = p->i;
    int is_float = 0;
    if (p->s[p->i] == '-') p->i++;
    if (!JP_DIGIT) { p->err = "invalid number"; return AV_UNIT; }
    if (p->s[p->i] == '0') p->i++;
    else while (JP_DIGIT) p->i++;
    if (p->i < p->n && p->s[p->i] == '.') {
      is_float = 1;
      p->i++;
      if (!JP_DIGIT) { p->err = "invalid number"; return AV_UNIT; }
      while (JP_DIGIT) p->i++;
    }
    if (p->i < p->n && (p->s[p->i] == 'e' || p->s[p->i] == 'E')) {
      is_float = 1;
      p->i++;
      if (p->i < p->n && (p->s[p->i] == '+' || p->s[p->i] == '-')) p->i++;
      if (!JP_DIGIT) { p->err = "invalid number"; return AV_UNIT; }
      while (JP_DIGIT) p->i++;
    }
#undef JP_DIGIT
    size_t len = (size_t)(p->i - st);
    char buf[64];
    char* t = len < sizeof buf ? buf : malloc(len + 1);
    memcpy(t, p->s + st, len);
    t[len] = 0;
    AV r;
    errno = 0;
    long long v = is_float ? 0 : strtoll(t, NULL, 10);
    /* Integer literals stay integers (an `Int` field accepts only these); too big for 64 bits becomes a float. */
    if (!is_float && errno != ERANGE) r = AV_INT(v);
    else r = AV_FLOAT(strtod(t, NULL));
    if (t != buf) free(t);
    return r;
  }
  p->err = "unexpected character";
  return AV_UNIT;
}

static char g_jerr[512];
static int jfail(const char* path, const char* msg) {
  if (path[0]) snprintf(g_jerr, sizeof g_jerr, "%s: %s", path, msg);
  else snprintf(g_jerr, sizeof g_jerr, "%s", msg);
  return 0;
}
/* A generic JSON value as a `json.Value` (adt `adt`): every variant has one field or none. */
static int jvar(const AAdt* a, const char* name) {
  for (int i = 0; i < a->nvars; i++) if (strcmp(a->vars[i].name, name) == 0) return i;
  return 0;
}
static AV jany(AV x, int adt) {
  const AAdt* a = &g_adts[adt];
  AV f;
  const char* v;
  switch (x.k) {
    case K_BOOL: v = "Bool"; f = x; break;
    case K_INT: v = "Int"; f = x; break;
    case K_FLOAT: v = "Float"; f = x; break;
    case K_STR: v = "Str"; f = aiol_rt(x); break;
    case K_LIST:
      v = "Array";
      f = aiol_list_new(LEN(x));
      for (int64_t i = 0; i < LEN(x); i++) list_push_owned(f, jany(AT(x, i), adt));
      break;
    case K_MAP:
      v = "Object";
      f = aiol_map_new(0);
      for (int64_t i = 0; i < MAP(x)->len; i++) {
        AV e = jany(MAP(x)->vals[i], adt);
        map_put(MAP(f), MAP(x)->keys[i], e);
        aiol_release(e);
      }
      break;
    default: return aiol_rec(adt, jvar(a, "Null"), 0, NULL);
  }
  AV r = aiol_rec(adt, jvar(a, v), 1, &f);
  aiol_release(f);
  return r;
}
/* Convert a generic JSON value to type `td`; returns 0 on failure (message in g_jerr). */
static int jconv(AV x, int td, const char* path, AV* out) {
  const ATd* d = &g_tds[td];
  char sub[400];
  switch (d->k) {
    case TD_INT:
      if (x.k == K_INT) { *out = x; return 1; }
      return jfail(path, "expected an integer");
    case TD_FLOAT:
      if (x.k == K_FLOAT) { *out = x; return 1; }
      if (x.k == K_INT) { *out = AV_FLOAT((double)x.u.i); return 1; }
      return jfail(path, "expected a number");
    case TD_BOOL: if (x.k != K_BOOL) return jfail(path, "expected true or false"); *out = x; return 1;
    case TD_STR: case TD_OPAQUE: if (x.k != K_STR) return jfail(path, "expected a string"); *out = aiol_rt(x); return 1;
    case TD_BYTES:
      if (x.k != K_STR || !b64_decode(STR(x)->d, STR(x)->len, out)) return jfail(path, "expected base64 text");
      return 1;
    case TD_DECIMAL: if (!dec_from_json(x, out)) return jfail(path, "expected a decimal number"); return 1;
    case TD_UNIT: *out = AV_UNIT; return 1;
    case TD_OPT: if (x.k == K_NONE) { *out = AV_NONE; return 1; } return jconv(x, d->a, path, out);
    case TD_LIST: case TD_SET: {
      if (x.k != K_LIST) return jfail(path, "expected an array");
      AV l = d->k == TD_LIST ? aiol_list_new(LEN(x)) : aiol_map_new(1);
      for (int64_t i = 0; i < LEN(x); i++) {
        AV e;
        snprintf(sub, sizeof sub, "%s[%lld]", path, (long long)i);
        if (!jconv(AT(x, i), d->a, sub, &e)) { aiol_release(l); return 0; }
        if (d->k == TD_LIST) list_push_owned(l, e);
        else { map_put(MAP(l), e, AV_UNIT); aiol_release(e); }
      }
      *out = l;
      return 1;
    }
    case TD_TUPLE: {
      if (x.k != K_LIST || LEN(x) != d->n) { snprintf(sub, sizeof sub, "expected an array of %d", d->n); return jfail(path, sub); }
      AV fs[16];
      int n = d->n < 16 ? d->n : 16;
      for (int i = 0; i < n; i++) {
        snprintf(sub, sizeof sub, "%s[%d]", path, i);
        if (!jconv(AT(x, i), d->ts[i], sub, &fs[i])) { for (int j = 0; j < i; j++) aiol_release(fs[j]); return 0; }
      }
      *out = aiol_rec(ADT_TUPLE, 0, n, fs);
      for (int i = 0; i < n; i++) aiol_release(fs[i]);
      return 1;
    }
    case TD_MAP: {
      AV m = aiol_map_new(0);
      if (g_tds[d->a].k == TD_STR) {
        if (x.k != K_MAP) { aiol_release(m); return jfail(path, "expected an object"); }
        for (int64_t i = 0; i < MAP(x)->len; i++) {
          AV v;
          snprintf(sub, sizeof sub, "%s.%s", path, STR(MAP(x)->keys[i])->d);
          if (!jconv(MAP(x)->vals[i], d->b, sub, &v)) { aiol_release(m); return 0; }
          map_put(MAP(m), MAP(x)->keys[i], v);
          aiol_release(v);
        }
      } else {
        if (x.k != K_LIST) { aiol_release(m); return jfail(path, "expected an array of [key, value] pairs"); }
        for (int64_t i = 0; i < LEN(x); i++) {
          AV pr = AT(x, i), k, v;
          snprintf(sub, sizeof sub, "%s[%lld]", path, (long long)i);
          if (pr.k != K_LIST || LEN(pr) != 2) { aiol_release(m); return jfail(sub, "expected a [key, value] pair"); }
          if (!jconv(AT(pr, 0), d->a, sub, &k)) { aiol_release(m); return 0; }
          if (!jconv(AT(pr, 1), d->b, sub, &v)) { aiol_release(k); aiol_release(m); return 0; }
          map_put(MAP(m), k, v);
          aiol_release(k);
          aiol_release(v);
        }
      }
      *out = m;
      return 1;
    }
    case TD_RESULT: {
      if (x.k == K_MAP) {
        AV ok = aiol_cstr("ok"), er = aiol_cstr("err");
        int64_t io = map_find(MAP(x), ok), ie = map_find(MAP(x), er);
        aiol_release(ok);
        aiol_release(er);
        AV v;
        if (io >= 0) {
          snprintf(sub, sizeof sub, "%s.ok", path);
          if (!jconv(MAP(x)->vals[io], d->a, sub, &v)) return 0;
          *out = ok_owned(v);
          return 1;
        }
        if (ie >= 0) {
          snprintf(sub, sizeof sub, "%s.err", path);
          if (!jconv(MAP(x)->vals[ie], d->b, sub, &v)) return 0;
          *out = err_owned(v);
          return 1;
        }
      }
      return jfail(path, "expected {\"ok\": ...} or {\"err\": ...}");
    }
    case TD_RECORD: {
      if (x.k != K_MAP) return jfail(path, "expected an object");
      const AAdt* a = &g_adts[d->adt];
      AV* fs = xmalloc(sizeof(AV) * (size_t)(d->n ? d->n : 1));
      for (int i = 0; i < d->n; i++) {
        AV key = aiol_cstr(a->fields[i]);
        int64_t j = map_find(MAP(x), key);
        aiol_release(key);
        int ok;
        if (path[0]) snprintf(sub, sizeof sub, "%s.%s", path, a->fields[i]);
        else snprintf(sub, sizeof sub, "%s", a->fields[i]);
        if (j < 0 || MAP(x)->vals[j].k == K_NONE) {
          if (g_tds[d->ts[i]].k == TD_OPT) { fs[i] = AV_NONE; continue; }
          if (j < 0) {
            char m[300];
            snprintf(m, sizeof m, "missing field `%s`", a->fields[i]);
            ok = jfail(path, m);
            for (int k = 0; k < i; k++) aiol_release(fs[k]);
            free(fs);
            return ok;
          }
        }
        if (!jconv(MAP(x)->vals[j], d->ts[i], sub, &fs[i])) {
          for (int k = 0; k < i; k++) aiol_release(fs[k]);
          free(fs);
          return 0;
        }
      }
      *out = aiol_rec(d->adt, 0, d->n, fs);
      for (int i = 0; i < d->n; i++) aiol_release(fs[i]);
      free(fs);
      return 1;
    }
    case TD_ENUM: {
      const AAdt* a = &g_adts[d->adt];
      if (strcmp(a->qual, "std.json.Value") == 0) { *out = jany(x, d->adt); return 1; }
      const char* name = NULL;
      AV body = AV_UNIT;
      char m[300];
      if (x.k == K_STR) name = STR(x)->d;
      else if (x.k == K_MAP && MAP(x)->len == 1) { name = STR(MAP(x)->keys[0])->d; body = MAP(x)->vals[0]; }
      else if (x.k == K_MAP) return jfail(path, "expected one variant key");
      else return jfail(path, "expected a variant");
      int vi = -1, off = 0;
      for (int i = 0; i < a->nvars; i++) {
        if (strcmp(a->vars[i].name, name) == 0) { vi = i; break; }
        off += a->vars[i].n;
      }
      if (vi < 0 || (x.k == K_STR && a->vars[vi].n)) { snprintf(m, sizeof m, "unknown variant \"%s\"", name); return jfail(path, m); }
      const AAdtVar* var = &a->vars[vi];
      AV fs[16];
      int n = var->n < 16 ? var->n : 16;
      for (int i = 0; i < n; i++) {
        AV fx = AV_NONE;
        if (body.k == K_LIST && i < LEN(body)) fx = AT(body, i);
        else if (body.k == K_MAP) { AV key = aiol_cstr(var->fields[i]); int64_t j = map_find(MAP(body), key); aiol_release(key); if (j >= 0) fx = MAP(body)->vals[j]; }
        snprintf(sub, sizeof sub, "%s.%s.%s", path, name, var->fields[i]);
        if (!jconv(fx, d->ts[off + i], sub, &fs[i])) { for (int k = 0; k < i; k++) aiol_release(fs[k]); return 0; }
      }
      *out = aiol_rec(d->adt, vi, n, fs);
      for (int i = 0; i < n; i++) aiol_release(fs[i]);
      return 1;
    }
    default: *out = aiol_rt(x); return 1;
  }
}
static AV json_err(const char* msg) { return std_msg_err("std.json.DecodeError", aiol_cstr(msg)); }
static AV rt_std_json_decode(int td, AV text) {
  JP p = {STR(text)->d, 0, STR(text)->len, NULL};
  AV x = jp_value(&p, 0);
  if (!p.err) { jp_ws(&p); if (p.i < p.n) p.err = "unexpected data after JSON value"; }
  if (p.err) {
    char m[256];
    snprintf(m, sizeof m, "invalid JSON: %s at position %lld", p.err, (long long)p.i);
    aiol_release(x);
    return json_err(m);
  }
  AV out;
  int ok = jconv(x, td, "", &out);
  aiol_release(x);
  if (!ok) return json_err(g_jerr);
  return ok_owned(out);
}
