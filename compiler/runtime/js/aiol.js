// AIOL JavaScript runtime (web + node). Embedded by the compiler into every JS build.
// Value model: Int/Float = number, Str = string, Bool = boolean, () = undefined,
// none = null (some(x) is x), List = Array, Map = Map, Set = Set, tuple = Array,
// record = {field: value}, enum = {$a: adt, $v: variant, field: value},
// Result = {ok: bool, v: value}, closure = function.
const $rt = (() => {
  "use strict";
  const IS_NODE = typeof process !== "undefined" && process.versions != null && process.versions.node != null;
  let T = [];
  let A = [];
  const KNOWN = {};

  class AiolPanic extends Error {
    constructor(msg) { super(msg); this.aiolMessage = msg; }
  }
  class ExpectFail extends Error {
    constructor(msg, parts) { super(msg); this.parts = parts; }
  }

  function init(tds, adts) {
    T = tds;
    A = adts;
    adts.forEach((a, i) => { KNOWN[a.qual] = i; });
  }
  function adt(qual) { return KNOWN[qual]; }
  function variant(qual, name, fields) {
    const a = KNOWN[qual];
    const v = A[a].variants.findIndex((x) => x[0] === name);
    return Object.assign({ $a: a, $v: v }, fields || {});
  }
  function Ok(v) { return { ok: true, v }; }
  function Err(v) { return { ok: false, v }; }

  function panic(msg) { throw new AiolPanic(msg); }

  // ---------------------------------------------------------------- numbers
  function ck(r) {
    if (!Number.isSafeInteger(r)) panic("integer overflow (the web target supports integers up to 2^53)");
    return r;
  }
  const iadd = (a, b) => ck(a + b);
  const isub = (a, b) => ck(a - b);
  const imul = (a, b) => ck(a * b);
  function idiv(a, b) { if (b === 0) panic("division by zero"); return ck(Math.trunc(a / b)); }
  function irem(a, b) { if (b === 0) panic("division by zero"); return a % b; }

  function fmtFloat(f) {
    if (Number.isNaN(f)) return "NaN";
    if (f === Infinity) return "inf";
    if (f === -Infinity) return "-inf";
    if (Number.isInteger(f) && Math.abs(f) < 1e21) return (Object.is(f, -0) ? "-0" : String(f)) + ".0";
    return String(f).replace("e+", "e");
  }

  // ---------------------------------------------------------------- show
  function quote(s) {
    let out = '"';
    for (const ch of s) {
      const c = ch.codePointAt(0);
      if (ch === '"') out += '\\"';
      else if (ch === "\\") out += "\\\\";
      else if (ch === "\n") out += "\\n";
      else if (ch === "\t") out += "\\t";
      else if (ch === "\r") out += "\\r";
      else if (c < 0x20) out += "\\u{" + c.toString(16) + "}";
      else out += ch;
    }
    return out + '"';
  }
  // ---------------------------------------------------------------- Decimal
  // Exact decimals: m × 10^-s with a BigInt m. The C runtime implements the same rules.
  class Dec { constructor(m, s) { this.m = m; this.s = s; } }
  const DEC_MAX_SCALE = 30, DEC_DIV_SCALE = 20;
  const P10 = [];
  const p10 = (k) => P10[k] || (P10[k] = 10n ** BigInt(k));
  const babs = (m) => (m < 0n ? -m : m);
  // m / 10^k (k >= 1), rounded half away from zero.
  function round10(m, k) {
    const q = babs(m) / p10(k - 1);
    const r = q / 10n + (q % 10n >= 5n ? 1n : 0n);
    return m < 0n ? -r : r;
  }
  function decParse(t) {
    const x = /^([+-]?)(\d+)(?:\.(\d+))?(?:[eE]([+-]?\d+))?$/.exec(t);
    if (!x) return null;
    const frac = x[3] || "";
    let exp = 0;
    if (x[4] !== undefined) { exp = Number(x[4]); if (Math.abs(exp) > 1000) return null; }
    let m = BigInt(x[2] + frac), s = frac.length - exp;
    if (s < 0) { m *= p10(-s); s = 0; }
    if (s > DEC_MAX_SCALE) { m = round10(m, s - DEC_MAX_SCALE); s = DEC_MAX_SCALE; }
    return new Dec(x[1] === "-" ? -m : m, s);
  }
  function decStr(d) {
    let t = babs(d.m).toString();
    if (d.s > 0) {
      t = t.padStart(d.s + 1, "0");
      t = t.slice(0, t.length - d.s) + "." + t.slice(t.length - d.s);
    }
    return (d.m < 0n ? "-" : "") + t;
  }
  const align = (d, s) => d.m * p10(s - d.s);
  function decCmp(a, b) {
    const s = Math.max(a.s, b.s);
    const x = align(a, s), y = align(b, s);
    return x < y ? -1 : x > y ? 1 : 0;
  }
  function decAdd(a, b) { const s = Math.max(a.s, b.s); return new Dec(align(a, s) + align(b, s), s); }
  function decRound(d, p) {
    if (p < 0 || p > DEC_MAX_SCALE) panic("round places must be from 0 to " + DEC_MAX_SCALE + ", got " + p);
    return p >= d.s ? new Dec(align(d, p), p) : new Dec(round10(d.m, d.s - p), p);
  }
  function decFromJson(x) {
    if (typeof x === "string") return decParse(x);
    if (x instanceof JNum) return Number.isFinite(Number(x.t)) ? decParse(jnumDecimalText(x)) : null;
    if (typeof x === "number" && Number.isFinite(x)) return decParse(String(x));
    return null;
  }
  const D = {
    Decimal_lit: (t) => decParse(t) || panic("invalid Decimal literal"),
    Decimal_parse: (t) => { const d = decParse(t); return d ? Ok(d) : parseErr("invalid decimal: " + quote(t)); },
    Decimal_add: decAdd,
    Decimal_sub: (a, b) => { const s = Math.max(a.s, b.s); return new Dec(align(a, s) - align(b, s), s); },
    Decimal_mul: (a, b) => {
      const s = a.s + b.s;
      return s > DEC_MAX_SCALE ? new Dec(round10(a.m * b.m, s - DEC_MAX_SCALE), DEC_MAX_SCALE) : new Dec(a.m * b.m, s);
    },
    // Rounded half away from zero to 20 decimals (more if an operand has more),
    // then trailing zeros are dropped down to the operands' scale.
    Decimal_div: (a, b) => {
      if (b.m === 0n) panic("division by zero");
      const lo = Math.max(a.s, b.s), t = Math.max(lo, DEC_DIV_SCALE);
      const big = (babs(a.m) * p10(t - a.s + b.s + 1)) / babs(b.m);
      let q = big / 10n + (big % 10n >= 5n ? 1n : 0n), s = t;
      while (s > lo && q % 10n === 0n) { q /= 10n; s--; }
      return new Dec((a.m < 0n) !== (b.m < 0n) ? -q : q, s);
    },
    // The sign follows the dividend, as for Int.
    Decimal_rem: (a, b) => {
      if (b.m === 0n) panic("division by zero");
      const s = Math.max(a.s, b.s);
      return new Dec(align(a, s) % align(b, s), s);
    },
    Decimal_neg: (d) => new Dec(-d.m, d.s),
    Decimal_abs: (d) => new Dec(babs(d.m), d.s),
    Decimal_min: (a, b) => (decCmp(b, a) < 0 ? b : a),
    Decimal_max: (a, b) => (decCmp(b, a) > 0 ? b : a),
    Decimal_round: decRound,
    Decimal_normalize: (d) => {
      let m = d.m, s = d.s;
      if (m === 0n) return new Dec(0n, 0);
      while (s > 0 && m % 10n === 0n) { m /= 10n; s--; }
      return new Dec(m, s);
    },
    // Rounded once, half away from zero, to `p` decimals (see the C runtime).
    Decimal_div_round: (a, b, p) => {
      if (b.m === 0n) panic("division by zero");
      if (p < 0 || p > DEC_MAX_SCALE) panic("div_round places must be from 0 to " + DEC_MAX_SCALE + ", got " + p);
      const num = babs(a.m) * p10(b.s + p), den = babs(b.m) * p10(a.s);
      let q = num / den;
      if (2n * (num % den) >= den) q += 1n;
      return new Dec((a.m < 0n) !== (b.m < 0n) ? -q : q, p);
    },
    Decimal_to_str: decStr,
    Decimal_to_fixed: (d, p) => decStr(decRound(d, p)),
    Decimal_to_float: (d) => Number(decStr(d)),
    Decimal_to_int: (d) => {
      const t = d.m / p10(d.s);
      if (t > 9007199254740991n || t < -9007199254740991n) panic("cannot convert " + decStr(d) + " to Int");
      return Number(t);
    },
    Int_to_decimal: (i) => new Dec(BigInt(i), 0),
  };

  function show(v, t) { return showT(v, t, false); }
  function showT(v, t, nested) {
    const d = T[t];
    if (d === undefined) return showDyn(v, nested);
    switch (d.k) {
      case "int": return String(v);
      case "float": return fmtFloat(v);
      case "bool": return v ? "true" : "false";
      case "str": return nested ? quote(v) : v;
      case "bytes": return showBytes(v);
      case "decimal": return decStr(v);
      case "unit": return "()";
      case "opt": return v === null ? "none" : showT(v, d.t, nested);
      case "list": return "[" + v.map((x) => showT(x, d.t, true)).join(", ") + "]";
      case "set": return "Set([" + [...v].map((x) => showT(x, d.t, true)).join(", ") + "])";
      case "map": {
        if (v.size === 0) return "[:]";
        const parts = [];
        for (const [k, x] of v) parts.push(showT(k, d.k2, true) + ": " + showT(x, d.v, true));
        return "[" + parts.join(", ") + "]";
      }
      case "tuple": return "(" + v.map((x, i) => showT(x, d.ts[i], true)).join(", ") + ")";
      case "result": return (v.ok ? "Ok(" + showT(v.v, d.a, true) : "Err(" + showT(v.v, d.b, true)) + ")";
      case "fn": return "<fn>";
      case "record": return d.name + " { " + d.fields.map(([n, ft]) => n + ": " + showT(v[n], ft, true)).join(", ") + " }";
      case "enum": {
        const [vn, fs] = d.variants[v.$v];
        if (fs.length === 0) return vn;
        return vn + "(" + fs.map(([n, ft]) => (n.startsWith("_") ? "" : n + ": ") + showT(v[n], ft, true)).join(", ") + ")";
      }
      case "opaque": return nested ? quote(String(v)) : String(v);
      default: return showDyn(v, nested);
    }
  }
  // `<5 bytes 68 65 6c 6c 6f>`: the first 16 in hex, as the C runtime shows them.
  function showBytes(b) {
    let o = "<" + b.length + " bytes";
    for (let i = 0; i < b.length && i < 16; i++) o += " " + b[i].toString(16).padStart(2, "0");
    return o + (b.length > 16 ? " ...>" : ">");
  }
  function showDyn(v, nested) {
    if (v === null) return "none";
    if (v instanceof Uint8Array) return showBytes(v);
    if (v instanceof Dec) return decStr(v);
    if (v === undefined) return "()";
    switch (typeof v) {
      case "number": return String(v);
      case "boolean": return v ? "true" : "false";
      case "string": return nested ? quote(v) : v;
      case "function": return "<fn>";
    }
    if (Array.isArray(v)) return "[" + v.map((x) => showDyn(x, true)).join(", ") + "]";
    if (v instanceof Map) {
      if (v.size === 0) return "[:]";
      return "[" + [...v].map(([k, x]) => showDyn(k, true) + ": " + showDyn(x, true)).join(", ") + "]";
    }
    if (v instanceof Set) return "Set([" + [...v].map((x) => showDyn(x, true)).join(", ") + "])";
    if ("$a" in v && !A[v.$a].is_enum) {
      const info = A[v.$a];
      return info.name + " { " + info.fields.map((n) => n + ": " + showDyn(v[n], true)).join(", ") + " }";
    }
    if ("$a" in v) {
      const info = A[v.$a];
      const [vn, fs] = info.variants[v.$v];
      if (fs.length === 0) return vn;
      return vn + "(" + fs.map((n) => (n.startsWith("_") ? "" : n + ": ") + showDyn(v[n], true)).join(", ") + ")";
    }
    if ("ok" in v && "v" in v) return (v.ok ? "Ok(" : "Err(") + showDyn(v.v, true) + ")";
    return "{ " + Object.keys(v).map((k) => k + ": " + showDyn(v[k], true)).join(", ") + " }";
  }

  // ---------------------------------------------------------------- equality, order, copy
  function eq(a, b) {
    if (a === b) return true;
    if (a === null || b === null || typeof a !== "object" || typeof b !== "object") return false;
    if (a instanceof Dec) return b instanceof Dec && decCmp(a, b) === 0;
    if (a instanceof Uint8Array) {
      if (!(b instanceof Uint8Array) || a.length !== b.length) return false;
      for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
      return true;
    }
    if (Array.isArray(a)) {
      if (!Array.isArray(b) || a.length !== b.length) return false;
      for (let i = 0; i < a.length; i++) if (!eq(a[i], b[i])) return false;
      return true;
    }
    if (a instanceof Map) {
      if (!(b instanceof Map) || a.size !== b.size) return false;
      for (const [k, v] of a) { if (!b.has(k) || !eq(v, b.get(k))) return false; }
      return true;
    }
    if (a instanceof Set) {
      if (!(b instanceof Set) || a.size !== b.size) return false;
      for (const k of a) if (!b.has(k)) return false;
      return true;
    }
    const ka = Object.keys(a), kb = Object.keys(b);
    if (ka.length !== kb.length) return false;
    for (const k of ka) if (!eq(a[k], b[k])) return false;
    return true;
  }
  function cmp(a, b) {
    if (a === b) return 0;
    if (a === null) return -1;
    if (b === null) return 1;
    switch (typeof a) {
      case "number": return a < b ? -1 : a > b ? 1 : 0;
      case "string": return a < b ? -1 : a > b ? 1 : 0;
      case "boolean": return a === b ? 0 : a ? 1 : -1;
    }
    if (a instanceof Dec) return decCmp(a, b);
    if (Array.isArray(a)) {
      const n = Math.min(a.length, b.length);
      for (let i = 0; i < n; i++) { const c = cmp(a[i], b[i]); if (c !== 0) return c; }
      return a.length - b.length < 0 ? -1 : a.length === b.length ? 0 : 1;
    }
    if ("$v" in a && a.$v !== b.$v) return a.$v < b.$v ? -1 : 1;
    if ("ok" in a && a.ok !== b.ok) return a.ok ? -1 : 1;
    for (const k of Object.keys(a)) { const c = cmp(a[k], b[k]); if (c !== 0) return c; }
    return 0;
  }
  function copy(v) {
    if (v === null || typeof v !== "object" || v instanceof Dec || v instanceof Uint8Array) return v;
    if (Array.isArray(v)) return v.slice();
    if (v instanceof Map) return new Map(v);
    if (v instanceof Set) return new Set(v);
    return Object.assign({}, v);
  }

  // ---------------------------------------------------------------- indexing
  function index(c, i) {
    if (c instanceof Map) {
      if (!c.has(i)) panic("key not found: " + showDyn(i, true));
      return c.get(i);
    }
    if (i < 0 || i >= c.length) panic("index " + i + " out of range for " + (c instanceof Uint8Array ? "bytes" : "list") + " of length " + c.length);
    return c[i];
  }
  function setIndex(c, i, v) {
    if (i < 0 || i >= c.length) panic("index " + i + " out of range for list of length " + c.length);
    c[i] = v;
  }
  function mapGet(m, k) { return m.has(k) ? m.get(k) : null; }

  // ---------------------------------------------------------------- strings
  const WS = /^[\t\n\v\f\r ]+|[\t\n\v\f\r ]+$/g;
  // Simple case mapping, the same table as the C runtime: ASCII, Latin-1, Latin Extended-A, Greek,
  // Cyrillic; one code point for one (`toUpperCase` would turn `ß` into `SS`).
  const upperCp = (c) => {
    if (c >= 0x61 && c <= 0x7a) return c - 32;
    if (c < 0x80) return c;
    if (c >= 0xe0 && c <= 0xfe && c !== 0xf7) return c - 32;
    if (c === 0xff) return 0x178;
    if ((c >= 0x100 && c <= 0x137) || (c >= 0x14a && c <= 0x177)) return c & ~1;
    if ((c >= 0x139 && c <= 0x148) || (c >= 0x179 && c <= 0x17e)) return c & 1 ? c : c - 1;
    if (c >= 0x3b1 && c <= 0x3c9 && c !== 0x3c2) return c - 32;
    if (c === 0x3c2) return 0x3a3;
    if (c >= 0x430 && c <= 0x44f) return c - 32;
    if (c >= 0x450 && c <= 0x45f) return c - 80;
    return c;
  };
  const lowerCp = (c) => {
    if (c >= 0x41 && c <= 0x5a) return c + 32;
    if (c < 0x80) return c;
    if (c >= 0xc0 && c <= 0xde && c !== 0xd7) return c + 32;
    if (c === 0x178) return 0xff;
    if ((c >= 0x100 && c <= 0x137) || (c >= 0x14a && c <= 0x177)) return c | 1;
    if ((c >= 0x139 && c <= 0x148) || (c >= 0x179 && c <= 0x17e)) return c & 1 ? c + 1 : c;
    if (c >= 0x391 && c <= 0x3a9 && c !== 0x3a2) return c + 32;
    if (c >= 0x410 && c <= 0x42f) return c + 32;
    if (c >= 0x400 && c <= 0x40f) return c + 80;
    return c;
  };
  const mapCps = (s, f) => { let o = ""; for (const ch of s) o += String.fromCodePoint(f(ch.codePointAt(0))); return o; };
  function utf8len(s) {
    let n = 0;
    for (const ch of s) { const c = ch.codePointAt(0); n += c < 0x80 ? 1 : c < 0x800 ? 2 : c < 0x10000 ? 3 : 4; }
    return n;
  }
  function rec(qual, fields) { return Object.assign({ $a: KNOWN[qual] }, fields); }
  function parseErr(msg) { return Err(rec("std.core.ParseError", { message: msg })); }
  function pad(s, w, f, start) {
    if ([...f].length !== 1) panic("pad fill must be one character");
    const n = [...s].length;
    if (n >= w) return s;
    const p = f.repeat(w - n);
    return start ? p + s : s + p;
  }
  const utf8Enc = new TextEncoder();
  const bytesOf = (xs) => Uint8Array.from(xs);
  function uintCheck(size) { if (!(size >= 1 && size <= 6)) panic("uint size must be 1 to 6, got " + size); }
  const BY = {
    Str_to_bytes: (s) => utf8Enc.encode(s),
    Bytes_from_list: (xs) => {
      for (let i = 0; i < xs.length; i++) {
        if (!(xs[i] >= 0 && xs[i] <= 255)) return Err(rec("std.core.ValidationError", { message: "a byte is 0 to 255, got " + xs[i] + " at " + i }));
      }
      return Ok(bytesOf(xs));
    },
    Bytes_from_hex: (t) => {
      if (t.length % 2) return parseErr("hex needs two digits a byte: " + quote(t));
      if (!/^[0-9a-fA-F]*$/.test(t)) return parseErr("invalid hex: " + quote(t));
      const o = new Uint8Array(t.length / 2);
      for (let i = 0; i < o.length; i++) o[i] = parseInt(t.substr(i * 2, 2), 16);
      return Ok(o);
    },
    Bytes_len: (b) => b.length,
    Bytes_is_empty: (b) => b.length === 0,
    Bytes_get: (b, i) => (i >= 0 && i < b.length ? b[i] : null),
    Bytes_slice: (b, a, e) => { const x = Math.min(Math.max(a, 0), b.length); return b.slice(x, Math.min(Math.max(e, x), b.length)); },
    Bytes_to_list: (b) => Array.from(b),
    Bytes_to_hex: (b) => { let o = ""; for (const c of b) o += c.toString(16).padStart(2, "0"); return o; },
    Bytes_to_text: (b) => { try { return new TextDecoder("utf-8", { fatal: true }).decode(b); } catch (e) { return null; } },
    Bytes_to_text_lossy: (b) => new TextDecoder("utf-8").decode(b),
    Bytes_starts_with: (b, p) => { if (p.length > b.length) return false; for (let i = 0; i < p.length; i++) if (b[i] !== p[i]) return false; return true; },
    Bytes_index_of: (b, p, from) => {
      for (let i = Math.max(from, 0); i + p.length <= b.length; i++) {
        let k = 0;
        while (k < p.length && b[i + k] === p[k]) k++;
        if (k === p.length) return i;
      }
      return null;
    },
    Bytes_uint_be: (b, at, size) => { uintCheck(size); if (at < 0 || at > b.length - size) return null; let v = 0; for (let i = 0; i < size; i++) v = v * 256 + b[at + i]; return v; },
    Bytes_uint_le: (b, at, size) => { uintCheck(size); if (at < 0 || at > b.length - size) return null; let v = 0; for (let i = size - 1; i >= 0; i--) v = v * 256 + b[at + i]; return v; },
    Bytes_int_be: (b, at, size) => { const u = BY.Bytes_uint_be(b, at, size); return u === null ? null : u >= 2 ** (8 * size - 1) ? u - 2 ** (8 * size) : u; },
    Bytes_int_le: (b, at, size) => { const u = BY.Bytes_uint_le(b, at, size); return u === null ? null : u >= 2 ** (8 * size - 1) ? u - 2 ** (8 * size) : u; },
    Bytes_from_uint_be: (v, size) => BY.Bytes_from_uint_le(v, size).reverse(),
    Bytes_from_uint_le: (v, size) => {
      uintCheck(size);
      if (!(v >= 0 && v < 2 ** (8 * size))) panic(v + " does not fit in " + size + " unsigned bytes");
      const o = new Uint8Array(size);
      for (let i = 0; i < size; i++) { o[i] = v % 256; v = Math.floor(v / 256); }
      return o;
    },
    Bytes_concat: (a, b) => { const o = new Uint8Array(a.length + b.length); o.set(a, 0); o.set(b, a.length); return o; },
  };
  const S = {
    Str_byte_len: (s) => utf8len(s),
    Str_char_count: (s) => { let n = 0; for (const _ of s) n++; return n; },
    Str_is_empty: (s) => s.length === 0,
    Str_is_ascii_digit: (s) => /^[0-9]+$/.test(s),
    Str_is_ascii_letter: (s) => /^[A-Za-z]+$/.test(s),
    Str_contains: (s, p) => s.includes(p),
    Str_starts_with: (s, p) => s.startsWith(p),
    Str_ends_with: (s, p) => s.endsWith(p),
    panics: (f) => { try { f(); return false; } catch (e) { if (e instanceof AiolPanic || e instanceof ExpectFail) return true; throw e; } },
    "panics$a": async (f) => { try { await f(); return false; } catch (e) { if (e instanceof AiolPanic || e instanceof ExpectFail) return true; throw e; } },
    Str_strip_prefix: (s, p) => (s.startsWith(p) ? s.slice(p.length) : null),
    Str_strip_suffix: (s, p) => (s.endsWith(p) ? s.slice(0, s.length - p.length) : null),
    Str_index_of: (s, p) => { const i = s.indexOf(p); return i < 0 ? null : [...s.slice(0, i)].length; },
    Str_trim: (s) => s.replace(WS, ""),
    Str_trim_start: (s) => s.replace(/^[\t\n\v\f\r ]+/, ""),
    Str_trim_end: (s) => s.replace(/[\t\n\v\f\r ]+$/, ""),
    Str_to_upper: (s) => mapCps(s, upperCp),
    Str_to_lower: (s) => mapCps(s, lowerCp),
    Str_to_ascii_upper: (s) => s.replace(/[a-z]+/g, (m) => m.toUpperCase()),
    Str_to_ascii_lower: (s) => s.replace(/[A-Z]+/g, (m) => m.toLowerCase()),
    Str_split: (s, sep) => (sep === "" ? [...s] : s.split(sep)),
    Str_words: (s) => s.split(/[\t\n\v\f\r ]+/).filter((w) => w !== ""),
    Str_lines: (s) => { if (s === "") return []; const ls = s.split("\n").map((l) => (l.endsWith("\r") ? l.slice(0, -1) : l)); if (s.endsWith("\n")) ls.pop(); return ls; },
    Str_replace: (s, a, b) => (a === "" ? s : s.split(a).join(b)),
    Str_repeat: (s, n) => { if (n < 0) panic("repeat count is negative"); return s.repeat(n); },
    Str_pad_start: (s, w, f) => pad(s, w, f, true),
    Str_pad_end: (s, w, f) => pad(s, w, f, false),
    Str_chars: (s) => [...s],
    Str_code_points: (s) => Array.from(s, (c) => c.codePointAt(0)),
    Str_from_code_point: (c) => (c >= 0 && c <= 0x10ffff && !(c >= 0xd800 && c < 0xe000) ? String.fromCodePoint(c) : null),
    Str_slice: (s, a, b) => { const cs = [...s]; const n = cs.length; a = Math.max(0, Math.min(a, n)); b = Math.max(a, Math.min(b, n)); return cs.slice(a, b).join(""); },
    Int_parse: (s) => (/^[+-]?\d+$/.test(s) && Number.isSafeInteger(Number(s)) ? Ok(Number(s)) : parseErr("invalid integer: " + quote(s))),
    Int_to_float: (i) => i,
    Int_to_str: (i) => String(i),
    Int_abs: (i) => Math.abs(i),
    Int_min: (a, b) => Math.min(a, b),
    Int_max: (a, b) => Math.max(a, b),
    Int_clamp: (x, lo, hi) => (x < lo ? lo : x > hi ? hi : x),
    // The web target's Int range is +-2^53, so a result outside it is `none` here.
    Int_checked_add: (a, b) => { const r = a + b; return Number.isSafeInteger(r) ? r : null; },
    Int_checked_sub: (a, b) => { const r = a - b; return Number.isSafeInteger(r) ? r : null; },
    Int_checked_mul: (a, b) => { const r = a * b; return Number.isSafeInteger(r) ? r : null; },
    Int_checked_div: (a, b) => { if (b === 0) return null; const r = Math.trunc(a / b); return Number.isSafeInteger(r) ? r : null; },
    Int_pow: (b, e) => { if (e < 0) panic("negative exponent"); let r = 1; for (let i = 0; i < e; i++) r = imul(r, b); return r; },
    Float_parse: (s) => (/^[+-]?(\d+(\.\d*)?|\.\d+)([eE][+-]?\d+)?$/.test(s) ? Ok(Number(s)) : parseErr("invalid float: " + quote(s))),
    Float_to_int: (f) => { if (!Number.isFinite(f)) panic("cannot convert " + fmtFloat(f) + " to Int"); return ck(Math.trunc(f)); },
    Float_to_str: (f) => fmtFloat(f),
    Float_abs: Math.abs,
    Float_min: Math.min,
    Float_max: Math.max,
    Float_floor: Math.floor,
    Float_ceil: Math.ceil,
    Float_round: (f) => Math.sign(f) * Math.round(Math.abs(f)),
    Float_to_fixed: (f, d) => {
      if (d < 0 || d > 20) panic("to_fixed digits must be from 0 to 20, got " + d);
      return !Number.isFinite(f) || Math.abs(f) >= 1e21 ? fmtFloat(f) : f.toFixed(d);
    },
    Float_sqrt: Math.sqrt,
    Float_is_nan: Number.isNaN,
  };

  // ---------------------------------------------------------------- collections
  function checkIdx(xs, i, max) { if (i < 0 || i > max) panic("index " + i + " out of range for list of length " + xs.length); }
  const sortCopy = (xs) => xs.slice().sort(cmp);
  const C = {
    List_len: (xs) => xs.length,
    List_is_empty: (xs) => xs.length === 0,
    List_get: (xs, i) => (i >= 0 && i < xs.length ? xs[i] : null),
    List_first: (xs) => (xs.length ? xs[0] : null),
    List_last: (xs) => (xs.length ? xs[xs.length - 1] : null),
    List_contains: (xs, x) => xs.some((y) => eq(x, y)),
    List_index_of: (xs, x) => { const i = xs.findIndex((y) => eq(x, y)); return i < 0 ? null : i; },
    List_push: (xs, x) => { xs.push(x); },
    List_pop: (xs) => (xs.length ? xs.pop() : null),
    List_insert: (xs, i, x) => { checkIdx(xs, i, xs.length); xs.splice(i, 0, x); },
    List_remove_at: (xs, i) => { checkIdx(xs, i, xs.length - 1); return xs.splice(i, 1)[0]; },
    List_clear: (xs) => { xs.length = 0; },
    List_sort: (xs) => { xs.sort(cmp); },
    List_map: (xs, f) => xs.map((x) => f(x)),
    List_filter: (xs, f) => xs.filter((x) => f(x)),
    List_find: (xs, f) => { for (const x of xs) if (f(x)) return x; return null; },
    List_any: (xs, f) => xs.some((x) => f(x)),
    List_all: (xs, f) => xs.every((x) => f(x)),
    List_count: (xs, f) => { let n = 0; for (const x of xs) if (f(x)) n++; return n; },
    List_fold: (xs, init, f) => { let a = init; for (const x of xs) a = f(a, x); return a; },
    List_flat_map: (xs, f) => { const out = []; for (const x of xs) out.push(...f(x)); return out; },
    List_sorted: sortCopy,
    List_sorted_by: (xs, f) => xs.map((x) => [f(x), x]).sort((p, q) => cmp(p[0], q[0])).map((p) => p[1]),
    List_reversed: (xs) => xs.slice().reverse(),
    List_slice: (xs, a, b) => { const n = xs.length; a = Math.max(0, Math.min(a, n)); b = Math.max(a, Math.min(b, n)); return xs.slice(a, b); },
    List_take: (xs, n) => xs.slice(0, Math.max(0, n)),
    List_skip: (xs, n) => xs.slice(Math.max(0, n)),
    List_enumerate: (xs) => xs.map((x, i) => [i, x]),
    List_zip: (xs, ys) => { const n = Math.min(xs.length, ys.length); const out = []; for (let i = 0; i < n; i++) out.push([xs[i], ys[i]]); return out; },
    List_join: (t, xs, sep) => xs.map((x) => show(x, t)).join(sep),
    List_max: (xs) => { if (!xs.length) return null; let m = xs[0]; for (const x of xs) if (cmp(x, m) > 0) m = x; return m; },
    List_min: (xs) => { if (!xs.length) return null; let m = xs[0]; for (const x of xs) if (cmp(x, m) < 0) m = x; return m; },
    List_sum: (t, xs) => { if (T[t] && T[t].k === "decimal") return xs.reduce(decAdd, new Dec(0n, 0)); let s = 0; const isInt = T[t] && T[t].k === "int"; for (const x of xs) s = isInt ? iadd(s, x) : s + x; return s; },
    Map_len: (m) => m.size,
    Map_is_empty: (m) => m.size === 0,
    Map_get: mapGet,
    Map_contains_key: (m, k) => m.has(k),
    Map_insert: (m, k, v) => { m.set(k, v); },
    Map_remove: (m, k) => { m.delete(k); },
    Map_keys: (m) => [...m.keys()],
    Map_values: (m) => [...m.values()],
    Map_entries: (m) => [...m].map(([k, v]) => [k, v]),
    Set_from: (xs) => new Set(xs),
    Set_len: (s) => s.size,
    Set_is_empty: (s) => s.size === 0,
    Set_contains: (s, x) => s.has(x),
    Set_insert: (s, x) => { s.add(x); },
    Set_remove: (s, x) => { s.delete(x); },
    Set_to_list: (s) => [...s],
    Opt_is_some: (o) => o !== null,
    Opt_is_none: (o) => o === null,
    Opt_map: (o, f) => (o === null ? null : f(o)),
    Opt_and_then: (o, f) => (o === null ? null : f(o)),
    Opt_ok_or: (o, e) => (o === null ? Err(e) : Ok(o)),
    Result_is_ok: (r) => r.ok,
    Result_is_err: (r) => !r.ok,
    Result_ok: (r) => (r.ok ? r.v : null),
    Result_err: (r) => (r.ok ? null : r.v),
    Result_map: (r, f) => (r.ok ? Ok(f(r.v)) : r),
    Result_map_err: (r, f) => (r.ok ? r : Err(f(r.v))),
    Result_and_then: (r, f) => (r.ok ? f(r.v) : r),
    Result_unwrap_or: (r, d) => (r.ok ? r.v : d),
    Result_unwrap_or_else: (r, f) => (r.ok ? r.v : f(r.v)),
  };
  // Async variants for closures that may suspend.
  const CA = {
    "List_map$a": async (xs, f) => { const o = []; for (const x of xs) o.push(await f(x)); return o; },
    "List_filter$a": async (xs, f) => { const o = []; for (const x of xs) if (await f(x)) o.push(x); return o; },
    "List_find$a": async (xs, f) => { for (const x of xs) if (await f(x)) return x; return null; },
    "List_any$a": async (xs, f) => { for (const x of xs) if (await f(x)) return true; return false; },
    "List_all$a": async (xs, f) => { for (const x of xs) if (!(await f(x))) return false; return true; },
    "List_count$a": async (xs, f) => { let n = 0; for (const x of xs) if (await f(x)) n++; return n; },
    "List_fold$a": async (xs, init, f) => { let a = init; for (const x of xs) a = await f(a, x); return a; },
    "List_flat_map$a": async (xs, f) => { const o = []; for (const x of xs) o.push(...(await f(x))); return o; },
    "List_sorted_by$a": async (xs, f) => { const ks = []; for (const x of xs) ks.push([await f(x), x]); return ks.sort((p, q) => cmp(p[0], q[0])).map((p) => p[1]); },
    "Opt_map$a": async (o, f) => (o === null ? null : await f(o)),
    "Opt_and_then$a": async (o, f) => (o === null ? null : await f(o)),
    "Result_map$a": async (r, f) => (r.ok ? Ok(await f(r.v)) : r),
    "Result_map_err$a": async (r, f) => (r.ok ? r : Err(await f(r.v))),
    "Result_and_then$a": async (r, f) => (r.ok ? await f(r.v) : r),
    "Result_unwrap_or_else$a": async (r, f) => (r.ok ? r.v : await f(r.v)),
  };

  // ---------------------------------------------------------------- url
  function url(parts) {
    let s = "";
    for (const [p, enc] of parts) s += enc ? encodeURIComponent(p) : p;
    return s;
  }

  // ---------------------------------------------------------------- json
  // Bytes in JSON are standard base64 text with padding.
  const B64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  function b64enc(b) {
    let o = "";
    for (let i = 0; i < b.length; i += 3) {
      const x = (b[i] << 16) | ((b[i + 1] || 0) << 8) | (b[i + 2] || 0);
      o += B64[(x >> 18) & 63] + B64[(x >> 12) & 63] + (i + 1 < b.length ? B64[(x >> 6) & 63] : "=") + (i + 2 < b.length ? B64[x & 63] : "=");
    }
    return o;
  }
  function b64dec(s) {
    if (s.length % 4) return null;
    const out = [];
    for (let i = 0; i < s.length; i += 4) {
      let x = 0, pad = 0;
      for (let k = 0; k < 4; k++) {
        const c = s[i + k];
        if (c === "=" && i + 4 === s.length && k >= 2 && (k === 3 || s[i + 3] === "=")) { pad++; x <<= 6; continue; }
        const p = B64.indexOf(c);
        if (p < 0 || pad) return null;
        x = (x << 6) | p;
      }
      out.push((x >> 16) & 255);
      if (pad < 2) out.push((x >> 8) & 255);
      if (pad < 1) out.push(x & 255);
    }
    return Uint8Array.from(out);
  }
  function jsonStr(v, t) {
    const d = T[t];
    switch (d ? d.k : "dyn") {
      case "int": return String(v);
      case "float": return Number.isFinite(v) ? fmtFloat(v) : "null";
      case "bool": return v ? "true" : "false";
      case "str": case "opaque": return JSON.stringify(String(v));
      case "bytes": return JSON.stringify(b64enc(v));
      case "decimal": return decStr(v);
      case "unit": return "null";
      case "opt": return v === null ? "null" : jsonStr(v, d.t);
      case "list": return "[" + v.map((x) => jsonStr(x, d.t)).join(",") + "]";
      case "set": return "[" + [...v].map((x) => jsonStr(x, d.t)).join(",") + "]";
      case "tuple": return "[" + v.map((x, i) => jsonStr(x, d.ts[i])).join(",") + "]";
      case "map": {
        if (T[d.k2].k === "str") return "{" + [...v].map(([k, x]) => JSON.stringify(k) + ":" + jsonStr(x, d.v)).join(",") + "}";
        return "[" + [...v].map(([k, x]) => "[" + jsonStr(k, d.k2) + "," + jsonStr(x, d.v) + "]").join(",") + "]";
      }
      case "result": return v.ok ? '{"ok":' + jsonStr(v.v, d.a) + "}" : '{"err":' + jsonStr(v.v, d.b) + "}";
      case "record": return "{" + d.fields.map(([n, ft]) => JSON.stringify(n) + ":" + jsonStr(v[n], ft)).join(",") + "}";
      case "enum": {
        const [vn, fs] = d.variants[v.$v];
        if (d.adt === KNOWN["std.json.Value"]) return fs.length === 0 ? "null" : jsonStr(v[fs[0][0]], fs[0][1]);
        if (fs.length === 0) return JSON.stringify(vn);
        return "{" + JSON.stringify(vn) + ":{" + fs.map(([n, ft]) => JSON.stringify(n) + ":" + jsonStr(v[n], ft)).join(",") + "}}";
      }
      default: return JSON.stringify(v === undefined ? null : v);
    }
  }
  // JSON text → generic tree, with the C runtime's grammar and messages. Numbers stay
  // JNum (literal text) so an `Int` field can insist on an integer literal.
  class JNum { constructor(t, int) { this.t = t; this.int = int; } }
  // An object's keys in the order written (Object.keys puts "2" before "b").
  const JKEYS = Symbol("keys");
  const jkeys = (x) => x[JKEYS] || Object.keys(x);
  class JsonSyntax extends Error { constructor(m, i) { super(m); this.at = i; } }
  function parseJson(s) {
    let i = 0;
    const n = s.length;
    const fail = (m) => { throw new JsonSyntax(m, i); };
    const ws = () => { while (i < n) { const c = s.charCodeAt(i); if (c === 32 || c === 9 || c === 10 || c === 13) i++; else break; } };
    const digit = () => i < n && s.charCodeAt(i) >= 48 && s.charCodeAt(i) <= 57;
    function str() {
      i++;
      let out = "";
      for (;;) {
        let j = i;
        while (j < n) { const c = s.charCodeAt(j); if (c === 34 || c === 92 || c < 0x20) break; j++; }
        out += s.slice(i, j);
        i = j;
        if (i >= n) fail("unterminated string");
        const c = s.charCodeAt(i++);
        if (c === 34) return out;
        if (c < 0x20) fail("control character in string");
        if (i >= n) fail("unterminated string");
        const e = s[i++];
        switch (e) {
          case '"': out += '"'; break;
          case "\\": out += "\\"; break;
          case "/": out += "/"; break;
          case "b": out += "\b"; break;
          case "f": out += "\f"; break;
          case "n": out += "\n"; break;
          case "r": out += "\r"; break;
          case "t": out += "\t"; break;
          case "u": {
            const h = s.slice(i, i + 4);
            if (!/^[0-9a-fA-F]{4}$/.test(h)) { i = Math.min(i + 4, n); fail("bad \\u escape"); }
            i += 4;
            out += String.fromCharCode(parseInt(h, 16));
            break;
          }
          default: fail("bad escape");
        }
      }
    }
    function val(depth) {
      ws();
      if (depth > 512) fail("nesting too deep");
      if (i >= n) fail("unexpected end of input");
      const c = s[i];
      if (c === "{") {
        i++;
        const o = Object.create(null);
        o[JKEYS] = [];
        ws();
        if (s[i] === "}") { i++; return o; }
        for (;;) {
          ws();
          if (s[i] !== '"') fail("expected a property name");
          const k = str();
          ws();
          if (s[i] !== ":") fail("expected ':'");
          i++;
          if (!(k in o)) o[JKEYS].push(k);
          o[k] = val(depth + 1);
          ws();
          if (s[i] === ",") { i++; continue; }
          if (s[i] === "}") { i++; return o; }
          fail("expected ',' or '}'");
        }
      }
      if (c === "[") {
        i++;
        const l = [];
        ws();
        if (s[i] === "]") { i++; return l; }
        for (;;) {
          l.push(val(depth + 1));
          ws();
          if (s[i] === ",") { i++; continue; }
          if (s[i] === "]") { i++; return l; }
          fail("expected ',' or ']'");
        }
      }
      if (c === '"') return str();
      if (s.startsWith("true", i)) { i += 4; return true; }
      if (s.startsWith("false", i)) { i += 5; return false; }
      if (s.startsWith("null", i)) { i += 4; return null; }
      if (c === "-" || digit()) {
        const st = i;
        let int = true;
        if (c === "-") i++;
        if (!digit()) fail("invalid number");
        if (s[i] === "0") i++;
        else while (digit()) i++;
        if (s[i] === ".") { int = false; i++; if (!digit()) fail("invalid number"); while (digit()) i++; }
        if (s[i] === "e" || s[i] === "E") {
          int = false;
          i++;
          if (s[i] === "+" || s[i] === "-") i++;
          if (!digit()) fail("invalid number");
          while (digit()) i++;
        }
        return new JNum(s.slice(st, i), int);
      }
      fail("unexpected character");
    }
    const x = val(0);
    ws();
    if (i < n) fail("unexpected data after JSON value");
    return x;
  }
  const isJObj = (x) => x !== null && typeof x === "object" && !Array.isArray(x) && !(x instanceof JNum);
  const jnumPlain = (x) => (x instanceof JNum ? Number(x.t) : Array.isArray(x) ? x.map(jnumPlain) : isJObj(x) ? Object.fromEntries(Object.keys(x).map((k) => [k, jnumPlain(x[k])])) : x);
  // An integer literal within 64 bits converts exactly, like the C runtime; other numbers go through the double.
  const INT64 = 2n ** 63n;
  const jnumDecimalText = (x) => (x.int && BigInt(x.t) < INT64 && BigInt(x.t) >= -INT64 ? x.t : String(Number(x.t)));
  class DecodeFail extends Error {}
  function jfail(path, msg) { throw new DecodeFail(path ? path + ": " + msg : msg); }
  function jsonVal(x, t, path) {
    const d = T[t];
    const kind = typeof x;
    switch (d ? d.k : "dyn") {
      case "int": {
        if (!(x instanceof JNum) || !x.int) jfail(path, "expected an integer");
        const v = Number(x.t);
        if (!Number.isSafeInteger(v)) jfail(path, "integer out of range (the web target supports integers up to 2^53)");
        return v === 0 ? 0 : v;
      }
      case "float": if (!(x instanceof JNum)) jfail(path, "expected a number"); return Number(x.t);
      case "bool": if (kind !== "boolean") jfail(path, "expected true or false"); return x;
      case "str": case "opaque": if (kind !== "string") jfail(path, "expected a string"); return x;
      case "bytes": { const b = kind === "string" ? b64dec(x) : null; if (!b) jfail(path, "expected base64 text"); return b; }
      case "decimal": { const d = decFromJson(x); if (!d) jfail(path, "expected a decimal number"); return d; }
      case "unit": return undefined;
      case "opt": return x === null || x === undefined ? null : jsonVal(x, d.t, path);
      case "list": if (!Array.isArray(x)) jfail(path, "expected an array"); return x.map((y, i) => jsonVal(y, d.t, path + "[" + i + "]"));
      case "set": if (!Array.isArray(x)) jfail(path, "expected an array"); return new Set(x.map((y, i) => jsonVal(y, d.t, path + "[" + i + "]")));
      case "tuple": if (!Array.isArray(x) || x.length !== d.ts.length) jfail(path, "expected an array of " + d.ts.length); return x.map((y, i) => jsonVal(y, d.ts[i], path + "[" + i + "]"));
      case "map": {
        const m = new Map();
        if (T[d.k2].k === "str") {
          if (!isJObj(x)) jfail(path, "expected an object");
          for (const k of jkeys(x)) m.set(k, jsonVal(x[k], d.v, path + "." + k));
        } else {
          if (!Array.isArray(x)) jfail(path, "expected an array of [key, value] pairs");
          x.forEach((p, i) => m.set(jsonVal(p[0], d.k2, path + "[" + i + "]"), jsonVal(p[1], d.v, path + "[" + i + "]")));
        }
        return m;
      }
      case "result":
        if (isJObj(x) && "ok" in x) return Ok(jsonVal(x.ok, d.a, path + ".ok"));
        if (isJObj(x) && "err" in x) return Err(jsonVal(x.err, d.b, path + ".err"));
        return jfail(path, 'expected {"ok": ...} or {"err": ...}');
      case "record": {
        if (!isJObj(x)) jfail(path, "expected an object");
        const out = { $a: d.adt };
        for (const [n, ft] of d.fields) {
          if (!(n in x) || x[n] === null) {
            if (T[ft].k === "opt") { out[n] = null; continue; }
            if (!(n in x)) jfail(path, "missing field `" + n + "`");
          }
          out[n] = jsonVal(x[n], ft, path ? path + "." + n : n);
        }
        return out;
      }
      case "enum": {
        if (d.adt === KNOWN["std.json.Value"]) return jsonAny(x, d);
        if (kind === "string") {
          const i = d.variants.findIndex((v) => v[0] === x);
          if (i < 0 || d.variants[i][1].length) jfail(path, "unknown variant " + JSON.stringify(x));
          return { $a: d.adt, $v: i };
        }
        if (!isJObj(x) && !Array.isArray(x)) jfail(path, "expected a variant");
        const keys = Object.keys(x);
        if (keys.length !== 1) jfail(path, "expected one variant key");
        const i = d.variants.findIndex((v) => v[0] === keys[0]);
        if (i < 0) jfail(path, "unknown variant " + JSON.stringify(keys[0]));
        const out = { $a: d.adt, $v: i };
        const body = x[keys[0]];
        d.variants[i][1].forEach(([n, ft], j) => { out[n] = jsonVal(Array.isArray(body) ? body[j] : body[n], ft, path + "." + keys[0] + "." + n); });
        return out;
      }
      default: return jnumPlain(x);
    }
  }
  // A generic tree as a `json.Value` (every variant has one field or none).
  function jsonAny(x, d) {
    const V = (name, v) => {
      const i = d.variants.findIndex((p) => p[0] === name);
      const out = { $a: d.adt, $v: i };
      if (d.variants[i][1].length) out[d.variants[i][1][0][0]] = v;
      return out;
    };
    if (x === null || x === undefined) return V("Null");
    if (typeof x === "boolean") return V("Bool", x);
    if (typeof x === "string") return V("Str", x);
    if (x instanceof JNum) {
      const v = Number(x.t);
      return x.int && Number.isSafeInteger(v) ? V("Int", v === 0 ? 0 : v) : V("Float", v);
    }
    if (Array.isArray(x)) return V("Array", x.map((y) => jsonAny(y, d)));
    const m = new Map();
    for (const k of jkeys(x)) m.set(k, jsonAny(x[k], d));
    return V("Object", m);
  }
  function decodeJson(t, text) {
    let x;
    try { x = parseJson(text); } catch (e) {
      if (!(e instanceof JsonSyntax)) throw e;
      const at = new TextEncoder().encode(text.slice(0, e.at)).length;
      return Err(rec("std.json.DecodeError", { message: "invalid JSON: " + e.message + " at position " + at }));
    }
    try { return Ok(jsonVal(x, t, "")); } catch (e) {
      if (e instanceof DecodeFail) return Err(rec("std.json.DecodeError", { message: e.message }));
      throw e;
    }
  }

  // ---------------------------------------------------------------- effects
  const netStack = [];
  function pushNet(p) { netStack.push(p); }
  function popNet() { netStack.pop(); }
  function httpError(name, fields) { return Err(variant("std.http.Error", name, fields)); }
  // ---------------------------------------------------------------- capability limits
  // `[capabilities.fs] read`/`write` and `[capabilities.net] hosts` (null = no limit), as in
  // aiol_pal.c: paths are checked after `.`, `..` and symbolic links are resolved.
  let fsRoots = [null, null];
  let netHosts = null;
  function fsResolve(p, followLast) {
    const path = require("path");
    if (path.sep === "\\") return path.resolve(p); // Windows: `.` and `..` only
    const fs = fsMod();
    if (p.endsWith("/")) followLast = true;
    const cwd = process.cwd();
    let out = p.startsWith("/") || cwd === "/" ? "" : cwd;
    let rest = p.split("/");
    let links = 0;
    while (rest.length) {
      const c = rest.shift();
      if (c === "" || c === ".") continue;
      if (c === "..") { out = out.slice(0, Math.max(0, out.lastIndexOf("/"))); continue; }
      const keep = out;
      out = out + "/" + c;
      if (!followLast && rest.every((x) => x === "")) continue;
      let st;
      try { st = fs.lstatSync(out); } catch (e) { continue; }
      if (!st.isSymbolicLink()) continue;
      if (++links > 40) return null;
      let t;
      try { t = fs.readlinkSync(out); } catch (e) { return null; }
      out = t.startsWith("/") ? "" : keep;
      rest = t.split("/").concat(rest);
    }
    return out === "" ? "/" : out;
  }
  function fsAllowed(p, write, followLast) {
    if (String(p).includes("\0")) return false; // the system would refuse or cut the path short
    const roots = fsRoots[write ? 1 : 0];
    if (!roots) return true;
    const r = fsResolve(String(p), followLast);
    if (r === null) return false;
    const win = require("path").sep === "\\";
    const sep = win ? "\\" : "/";
    const a = win ? r.toLowerCase() : r;
    return roots.some((root) => {
      const b = win ? root.toLowerCase() : root;
      return a === b || a.startsWith(b.endsWith(sep) ? b : b + sep);
    });
  }
  function fsDenied(path) { return Err(variant("std.fs.Error", "Denied", { path })); }
  function hostAllowed(host) {
    if (!netHosts) return true;
    const h = host.toLowerCase();
    if (!h || h.includes("%")) return false;
    return netHosts.some((p) => (p.startsWith("*.") ? h.length > p.length - 1 && h.endsWith(p.slice(1)) : h === p));
  }
  function policy(read, write, hosts) {
    if (IS_NODE && read) {
      const roots = (xs) => xs.map((x) => fsResolve(x, true)).filter((x) => x !== null);
      fsRoots = [roots(read), roots(write)];
    }
    netHosts = hosts;
  }
  // Redirects are followed here, one hop at a time, so every hop's host is checked (in a browser,
  // which hides redirects, a limited program refuses them).
  async function httpReq(method, u, body) {
    const p = netStack[netStack.length - 1];
    if (p && p.fake) return Ok(rec("std.http.Response", { status: p.status, body: p.body, body_bytes: utf8Enc.encode(p.body) }));
    let url = String(u);
    let post = method === "POST";
    try {
      for (let hop = 0; ; hop++) {
        let parsed;
        try { parsed = new URL(url); } catch (e) { return httpError("Network", { message: "invalid URL" }); }
        if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return httpError("Network", { message: "only http and https URLs can be fetched" });
        if (!hostAllowed(parsed.hostname)) return httpError("Denied", { host: parsed.hostname });
        if (hop > 10) return httpError("Network", { message: "too many redirects" });
        const init = { redirect: IS_NODE ? "manual" : netHosts ? "error" : "follow" };
        if (post) { init.method = "POST"; init.body = body; }
        const res = await fetch(url, init);
        const loc = res.headers.get("location");
        if (IS_NODE && [301, 302, 303, 307, 308].includes(res.status) && loc) {
          try { await res.arrayBuffer(); } catch (e) { /* the next hop does not need it */ }
          url = new URL(loc, url).href;
          if (res.status !== 307 && res.status !== 308) post = false;
          continue;
        }
        const raw = new Uint8Array(await res.arrayBuffer());
        return Ok(rec("std.http.Response", { status: res.status, body: new TextDecoder("utf-8").decode(raw), body_bytes: raw }));
      }
    } catch (e) {
      return httpError("Network", { message: String(e && e.message ? e.message : e) });
    }
  }
  let nodeFs = null;
  function fsMod() { if (!nodeFs) nodeFs = require("fs"); return nodeFs; }
  function fsError(e, path) {
    const code = e && e.code;
    if (code === "ENOENT") return Err(variant("std.fs.Error", "NotFound", { path }));
    if (code === "EACCES" || code === "EPERM") return Err(variant("std.fs.Error", "Denied", { path }));
    return Err(variant("std.fs.Error", "Other", { message: String(e && e.message ? e.message : e) }));
  }
  let outEl = undefined;
  function webOut(s, isErr) {
    if (outEl === undefined) outEl = typeof document !== "undefined" ? document.getElementById("aiol-out") : null;
    if (outEl) {
      const line = document.createElement("div");
      if (isErr) line.className = "err";
      line.textContent = s;
      outEl.appendChild(line);
    }
  }
  function readLineSync() {
    const fs = fsMod();
    const buf = Buffer.alloc(1);
    const bytes = [];
    for (;;) {
      let n = 0;
      try { n = fs.readSync(0, buf, 0, 1, null); } catch (e) { if (e.code === "EAGAIN") continue; if (e.code === "EOF") break; throw e; }
      if (n === 0) { if (bytes.length === 0) return null; break; }
      if (buf[0] === 10) break;
      bytes.push(buf[0]);
    }
    let s = Buffer.from(bytes).toString("utf8");
    if (s.endsWith("\r")) s = s.slice(0, -1);
    return s;
  }
  function readAllSync() {
    const fs = fsMod();
    const buf = Buffer.alloc(65536);
    const chunks = [];
    for (;;) {
      let n = 0;
      try { n = fs.readSync(0, buf, 0, buf.length, null); } catch (e) { if (e.code === "EAGAIN") continue; if (e.code === "EOF") break; throw e; }
      if (n === 0) break;
      chunks.push(Buffer.from(buf.subarray(0, n)));
    }
    return Buffer.concat(chunks);
  }
  let progName = "app";
  const E = {
    std_io_print: (s) => { if (IS_NODE) process.stdout.write(s + "\n"); else { console.log(s); webOut(s, false); } },
    std_io_eprint: (s) => { if (IS_NODE) process.stderr.write(s + "\n"); else { console.error(s); webOut(s, true); } },
    std_io_read_line: () => (IS_NODE ? readLineSync() : null),
    std_io_read_all: () => (IS_NODE ? readAllSync().toString("utf8") : ""),
    std_io_read_all_bytes: () => (IS_NODE ? new Uint8Array(readAllSync()) : new Uint8Array(0)),
    std_io_write_bytes: (b) => { if (IS_NODE) process.stdout.write(b); else webOut(new TextDecoder().decode(b), false); },
    std_env_args: () => (IS_NODE ? [progName, ...process.argv.slice(2)] : [progName]),
    std_env_exit: (c) => { exit(c); },
    std_env_get: (k) => (IS_NODE && process.env[k] !== undefined ? process.env[k] : null),
    std_fs_read_text: async (p) => { if (!fsAllowed(p, false, true)) return fsDenied(p); try { return Ok(await fsMod().promises.readFile(p, "utf8")); } catch (e) { return fsError(e, p); } },
    std_fs_read_bytes: async (p) => { if (!fsAllowed(p, false, true)) return fsDenied(p); try { return Ok(new Uint8Array(await fsMod().promises.readFile(p))); } catch (e) { return fsError(e, p); } },
    std_fs_write_bytes: async (p, b) => { if (!fsAllowed(p, true, true)) return fsDenied(p); try { await fsMod().promises.writeFile(p, b); return Ok(undefined); } catch (e) { return fsError(e, p); } },
    std_fs_write_text: async (p, t) => { if (!fsAllowed(p, true, true)) return fsDenied(p); try { await fsMod().promises.writeFile(p, t); return Ok(undefined); } catch (e) { return fsError(e, p); } },
    std_fs_exists: async (p) => { if (!fsAllowed(p, false, true)) return false; try { await fsMod().promises.access(p); return true; } catch (e) { return false; } },
    std_fs_is_dir: async (p) => { if (!fsAllowed(p, false, true)) return false; try { return (await fsMod().promises.stat(p)).isDirectory(); } catch (e) { return false; } },
    std_fs_info: async (p) => {
      if (!fsAllowed(p, false, false)) return fsDenied(p);
      try {
        const st = await fsMod().promises.lstat(p);
        const kind = st.isSymbolicLink() ? "Link" : st.isDirectory() ? "Dir" : st.isFile() ? "File" : "Other";
        return Ok(rec("std.fs.Info", { kind: variant("std.fs.Kind", kind, {}), size: st.isFile() ? st.size : 0 }));
      } catch (e) { return fsError(e, p); }
    },
    std_fs_list_dir: async (p) => { if (!fsAllowed(p, false, true)) return fsDenied(p); try { const xs = await fsMod().promises.readdir(p); xs.sort(cmp); return Ok(xs); } catch (e) { return fsError(e, p); } },
    std_fs_create_dir: async (p) => {
      // A link at the end counts by where it points.
      if (!fsAllowed(p, true, true)) return fsDenied(p);
      if (fsRoots[1]) {
        // Each folder it makes must be allowed too (`x/../out/a` would make `x`).
        const parts = String(p).split("/");
        for (let i = 1; i <= parts.length; i++) {
          const q = parts.slice(0, i).join("/");
          let dir = false;
          try { dir = fsMod().statSync(q).isDirectory(); } catch (e) { /* not there yet */ }
          if (q === "" || dir) continue;
          if (!fsAllowed(q, true, false)) return fsDenied(p);
        }
      }
      try { await fsMod().promises.mkdir(p, { recursive: true }); return Ok(undefined); } catch (e) { return fsError(e, p); }
    },
    std_fs_remove: async (p) => {
      if (!fsAllowed(p, true, false)) return fsDenied(p);
      try {
        const f = fsMod().promises;
        if ((await f.lstat(p)).isDirectory()) await f.rmdir(p); else await f.unlink(p);
        return Ok(undefined);
      } catch (e) { return fsError(e, p); }
    },
    std_json_decode: decodeJson,
    std_json_encode: (t, v) => jsonStr(v, t),
    std_http_get: (u) => httpReq("GET", u),
    std_http_post: (u, b) => httpReq("POST", u, b),
    std_time_now_ms: () => Date.now(),
    std_time_sleep_ms: (ms) => new Promise((r) => setTimeout(r, Math.max(0, ms))),
    std_rand_int: (lo, hi) => { if (hi < lo) panic("rand.int: hi < lo"); return lo + Math.floor(Math.random() * (hi - lo + 1)); },
    std_rand_float: () => Math.random(),
    // In a desktop window the shell keeps storage (`window.__aiolHost`, see runtime/shell).
    std_storage_load: async (t, key) => {
      let text = null;
      const host = typeof window !== "undefined" ? window.__aiolHost : undefined;
      if (host) text = await host.call("storage.load", { key });
      else if (IS_NODE) { try { text = await fsMod().promises.readFile(".aiol-storage/" + key + ".json", "utf8"); } catch (e) { text = null; } }
      else if (typeof localStorage !== "undefined") text = localStorage.getItem("aiol:" + key);
      if (text === null) return null;
      const r = decodeJson(t, text);
      return r.ok ? r.v : null;
    },
    std_storage_save: async (t, key, v) => {
      const text = jsonStr(v, t);
      const host = typeof window !== "undefined" ? window.__aiolHost : undefined;
      if (host) { if (!(await host.call("storage.save", { key, text }))) panic("storage.save: cannot write " + quote(key)); }
      else if (IS_NODE) { await fsMod().promises.mkdir(".aiol-storage", { recursive: true }); await fsMod().promises.writeFile(".aiol-storage/" + key + ".json", text); }
      else if (typeof localStorage !== "undefined") localStorage.setItem("aiol:" + key, text);
    },
    std_core_FakeNet_respond: (status, body) => ({ fake: true, status, body }),
    std_core_Url_parse: (s) => { try { new URL(s); return Ok(s); } catch (e) { return parseErr("invalid URL: " + quote(s)); } },
    std_core_Url_to_str: (u) => u,
    std_core_Url_decode: (s) => {
      const bytes = new TextEncoder().encode(s);
      const out = [];
      const hex = (c) => (c >= 48 && c <= 57 ? c - 48 : c >= 97 && c <= 102 ? c - 87 : c >= 65 && c <= 70 ? c - 55 : -1);
      for (let i = 0; i < bytes.length; i++) {
        const hi = bytes[i] === 37 && i + 2 < bytes.length ? hex(bytes[i + 1]) : -1;
        const lo = hi >= 0 ? hex(bytes[i + 2]) : -1;
        if (lo >= 0) { out.push(hi * 16 + lo); i += 2; } else out.push(bytes[i]);
      }
      return new TextDecoder().decode(new Uint8Array(out));
    },
  };

  // ---------------------------------------------------------------- views (std.ui)
  // Fine-grained reactivity, no virtual DOM. A `state` is a cell; an effect that reads a cell
  // subscribes to it, and changing the cell re-runs only those effects (batched in a microtask).
  // A view draws into a handle `{ el, before, owner }`: insert before `before` in `el`; effects
  // belong to `owner` and stop when it is disposed (a branch or a list item goes away).
  let observer = null;
  const pending = new Set();
  let scheduled = false;
  // A write is stamped with the turn it happened in: one click's writes share a turn (it moves
  // on in a microtask). `Router(on_change:)` uses it to leave what the same click set alone.
  let turn = 0, turnMoves = false, keepTurn = -1, keepCell = null;
  function stamp(c) {
    c.turn = turn;
    if (!turnMoves) { turnMoves = true; queueMicrotask(() => { turn++; turnMoves = false; }); }
  }
  function uiGuard(f) { try { return f(); } catch (e) { reportPanic(e); } }
  function flushUi() {
    scheduled = false;
    for (let round = 0; pending.size; round++) {
      if (round > 1000) { reportPanic(new AiolPanic("a view keeps changing the state it reads")); pending.clear(); break; }
      const es = [...pending];
      pending.clear();
      for (const e of es) if (!e.dead) runEffect(e);
    }
  }
  function track(c) { if (observer) { c.subs.add(observer); observer.deps.add(c); } }
  function notify(c) {
    for (const s of [...c.subs]) {
      if (s.computed) { if (!s.dirty) { s.dirty = true; notify(s); } }
      else { pending.add(s); if (!scheduled) { scheduled = true; queueMicrotask(flushUi); } }
    }
  }
  function unsubscribe(e) { for (const d of e.deps) d.subs.delete(e); e.deps.clear(); }
  function runEffect(e) {
    unsubscribe(e);
    const prev = observer;
    observer = e;
    try { uiGuard(e.fn); } finally { observer = prev; }
  }
  function effect(owner, fn) {
    // A view that waited (`state x = storage.load(...)`) may resume after its part of the page
    // went away: it then draws nothing.
    if (owner.dead) return;
    const e = { fn, deps: new Set(), subs: null, dead: false };
    owner.effects.push(e);
    runEffect(e);
  }
  function untrack(f) { const prev = observer; observer = null; try { return f(); } finally { observer = prev; } }
  function newOwner(parent) { const o = { effects: [], children: [], cleanups: [], dead: false }; if (parent) parent.children.push(o); return o; }
  function dispose(o) {
    o.dead = true;
    for (const e of o.effects) { e.dead = true; unsubscribe(e); }
    for (const c of o.children) dispose(c);
    for (const f of o.cleanups) uiGuard(f);
    o.effects = []; o.children = []; o.cleanups = [];
  }
  // Routes in the address: `Detail(id: 5)` is `/detail/5`, the first variant (with no fields) `/`.
  const kebab = (n) => n.replace(/([a-z0-9])([A-Z])/g, "$1-$2").toLowerCase();
  function routePath(v, t) {
    const d = T[t];
    if (!d || d.k !== "enum") return "/" + encodeURIComponent(jsonStr(v, t));
    const [name, fields] = d.variants[v.$v];
    if (v.$v === 0 && fields.length === 0) return "/";
    const parts = [kebab(name)];
    for (const [f, ft] of fields) {
      const k = T[ft] ? T[ft].k : "dyn";
      parts.push(encodeURIComponent(k === "str" ? v[f] : k === "int" || k === "float" || k === "bool" ? String(v[f]) : jsonStr(v[f], ft)));
    }
    return "/" + parts.join("/");
  }
  function routeParse(path, t) {
    const d = T[t];
    const segs = path.replace(/^\/+|\/+$/g, "").split("/").filter((x) => x !== "").map(decodeURIComponent);
    if (!d || d.k !== "enum") { const r = segs.length ? decodeJson(t, segs[0]) : null; return r && r.ok ? r.v : null; }
    if (segs.length === 0) return d.variants[0][1].length === 0 ? { $a: d.adt, $v: 0 } : null;
    // The first variant without fields is `/` only (`#/home` is not an address of `Home`).
    const vi = d.variants.findIndex(([n, fs], i) => kebab(n) === segs[0] && !(i === 0 && fs.length === 0));
    if (vi < 0) return null;
    const fields = d.variants[vi][1];
    if (segs.length !== fields.length + 1) return null;
    const o = { $a: d.adt, $v: vi };
    for (let i = 0; i < fields.length; i++) {
      const [f, ft] = fields[i];
      const k = T[ft] ? T[ft].k : "dyn";
      const raw = segs[i + 1];
      if (k === "str") o[f] = raw;
      else if (k === "int") { if (!/^(0|-?[1-9]\d*)$/.test(raw)) return null; o[f] = Number(raw); }
      else if (k === "float") { const n = Number(raw); if (raw === "" || Number.isNaN(n)) return null; o[f] = n; }
      else if (k === "bool") { if (raw !== "true" && raw !== "false") return null; o[f] = raw === "true"; }
      else { const r = decodeJson(ft, raw); if (!r.ok) return null; o[f] = r.v; }
    }
    return o;
  }
  // A view that waited may draw after its markers moved (a new list item leaves its fragment
  // for the page), so it draws next to its marker wherever that is now; a marker taken off
  // the page means that part went away.
  function insert(h, node) {
    if (h.owner && h.owner.dead) return;
    if (!h.before) { h.el.insertBefore(node, null); return; }
    const p = h.before.parentNode;
    if (p) p.insertBefore(node, h.before);
  }
  function marker() { return document.createComment(""); }
  function removeRange(a, b) { const p = a.parentNode; let n = a; for (;;) { const next = n.nextSibling; p.removeChild(n); if (n === b) break; n = next; } }
  function clearBetween(a, b) { while (a.nextSibling && a.nextSibling !== b) a.parentNode.removeChild(a.nextSibling); }
  function moveRange(a, b, parent, before) { let n = a; for (;;) { const next = n.nextSibling; parent.insertBefore(n, before); if (n === b) break; n = next; } }
  function keyOf(k) { return k !== null && typeof k === "object" ? "o:" + showDyn(k, true) : typeof k + ":" + String(k); }
  function call(f, ...a) { return uiGuard(() => { const r = f(...a); if (r && typeof r.then === "function") r.catch(reportPanic); return r; }); }
  function elem(tag, cls) { const e = document.createElement(tag); if (cls) e.className = cls; return e; }
  function box(h, cls, gap, padding, content) {
    const e = elem("div", cls);
    insert(h, e);
    effect(h.owner, () => { e.style.gap = gap() + "px"; e.style.padding = padding() + "px"; });
    content({ el: e, before: null, owner: h.owner });
  }
  // Hot reload (`aiol run --target web` sets `__aiolDev`): live state cells by view and
  // name, saved as typed JSON before the reload and given back to the same cells after it.
  const DEV = typeof window !== "undefined" && !!window.__aiolDev;
  const hotLive = new Map();
  let hotIn = null;
  if (DEV) {
    window.__aiolHotSnapshot = () => {
      const out = {};
      for (const [k, list] of hotLive) out[k] = list.map(({ c, t }) => { try { return jsonStr(c.v, t); } catch (e) { return null; } });
      return out;
    };
  }
  const TEXT_STYLES = ["body", "title", "caption"];
  const COLORS = ["default", "muted", "primary", "danger", "success"];
  const BUTTON_STYLES = ["default", "primary", "danger", "plain"];
  const U = {
    ui_state: (t, h, v, key) => {
      const c = { v, subs: new Set() };
      if (DEV) {
        let list = hotLive.get(key);
        if (!list) hotLive.set(key, (list = []));
        const saved = hotIn && hotIn[key] ? hotIn[key][list.length] : null;
        if (typeof saved === "string") { const r = decodeJson(t, saved); if (r.ok) c.v = r.v; }
        const entry = { c, t };
        list.push(entry);
        if (h && h.owner) h.owner.cleanups.push(() => { const i = list.indexOf(entry); if (i >= 0) list.splice(i, 1); });
      }
      return c;
    },
    ui_computed: (fn) => ({ computed: true, fn, v: undefined, dirty: true, deps: new Set(), subs: new Set() }),
    ui_get: (c) => {
      if (c.computed && c.dirty) {
        unsubscribe(c);
        const prev = observer;
        observer = c;
        try { c.v = c.fn(); } finally { observer = prev; }
        c.dirty = false;
      }
      track(c);
      return c.v;
    },
    ui_set: (c, v) => {
      if (keepTurn >= 0 && c.turn === keepTurn && c !== keepCell) return;
      if (c.v !== v) { c.v = v; stamp(c); notify(c); }
    },
    ui_getter: (c) => { const g = () => U.ui_get(c); g.cell = c; return g; },
    ui_setter: (c) => (v) => U.ui_set(c, v),
    ui_box: () => ({ v: null }),
    ui_box_get: (b) => b.v,
    ui_box_set: (b, v) => { b.v = v; },
    // `if`/`match` that draws: redrawn (old branch disposed) when what it read changes.
    ui_region: (h, render) => {
      const a = marker(), b = marker();
      insert(h, a);
      insert(h, b);
      let child = null;
      effect(h.owner, () => {
        if (child) dispose(child);
        clearBetween(a, b);
        child = newOwner(h.owner);
        const r = render({ el: b.parentNode, before: b, owner: child });
        if (r && typeof r.then === "function") r.catch(reportPanic);
      });
    },
    // `for x in xs key k { ... }`: an item keeps its widgets while its key stays and its value
    // is equal; changed or new items are drawn, missing ones removed, the rest moved in order.
    ui_each: (h, list, key, render) => {
      const end = marker();
      insert(h, end);
      let items = new Map();
      effect(h.owner, () => {
        const xs = list();
        const next = new Map();
        const order = [];
        for (const x of xs) {
          const k = keyOf(untrack(() => key(x)));
          if (next.has(k)) throw new AiolPanic("two items in a `for` have the same key: " + k.slice(k.indexOf(":") + 1) + " (each item needs its own key; the position is one: `for (i, x) in xs.enumerate() key i`)");
          let it = items.get(k);
          if (it && !eq(it.x, x)) { removeRange(it.a, it.b); dispose(it.owner); it = null; }
          if (!it) {
            const a = marker(), b = marker(), frag = document.createDocumentFragment();
            frag.append(a, b);
            const owner = newOwner(h.owner);
            untrack(() => { const r = render({ el: frag, before: b, owner }, x); if (r && typeof r.then === "function") r.catch(reportPanic); });
            it = { x, a, b, owner, frag };
          }
          next.set(k, it);
          order.push(it);
        }
        for (const [k, it] of items) if (!next.has(k)) { removeRange(it.a, it.b); dispose(it.owner); }
        const parent = end.parentNode;
        let cursor = end;
        for (let i = order.length - 1; i >= 0; i--) {
          const it = order[i];
          if (it.frag) { parent.insertBefore(it.frag, cursor); it.frag = null; }
          else if (it.b.nextSibling !== cursor) moveRange(it.a, it.b, parent, cursor);
          cursor = it.a;
        }
        items = next;
      });
    },
    ui_mount: (view) => {
      if (typeof document === "undefined") panic("a view needs a browser: build with `--target web` and open dist/web/index.html");
      const start = () => {
        const root = document.getElementById("aiol-root") || document.body;
        let scrollY = 0;
        if (DEV) {
          try {
            const hot = JSON.parse(sessionStorage.getItem("aiol:hot") || "null");
            sessionStorage.removeItem("aiol:hot");
            if (hot) { hotIn = hot.states || null; scrollY = hot.y || 0; }
          } catch (e) { hotIn = null; }
        }
        const done = () => { hotIn = null; if (scrollY) requestAnimationFrame(() => window.scrollTo(0, scrollY)); };
        const r = uiGuard(() => view({ el: root, before: null, owner: newOwner(null) }));
        if (r && typeof r.then === "function") r.then(done, (e) => { done(); reportPanic(e); });
        else done();
      };
      if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start);
      else start();
    },
    std_ui_Column: (h, gap, padding, content) => box(h, "aiol-col", gap, padding, content),
    std_ui_Row: (h, gap, padding, content) => box(h, "aiol-row", gap, padding, content),
    std_ui_Text: (h, text, style, color, strike) => {
      const e = elem("span", "aiol-text");
      insert(h, e);
      effect(h.owner, () => { e.textContent = text(); });
      effect(h.owner, () => { e.dataset.style = TEXT_STYLES[style().$v]; e.dataset.color = COLORS[color().$v]; e.classList.toggle("aiol-strike", strike()); });
    },
    std_ui_Button: (h, label, onClick, style, disabled) => {
      const e = elem("button", "aiol-button");
      e.type = "button";
      insert(h, e);
      effect(h.owner, () => { e.textContent = label(); });
      effect(h.owner, () => { e.dataset.style = BUTTON_STYLES[style().$v]; e.disabled = disabled(); });
      e.addEventListener("click", () => call(onClick));
    },
    std_ui_TextField: (h, value, placeholder, onSubmit, onChange) => {
      const e = elem("input", "aiol-field");
      e.type = "text";
      insert(h, e);
      effect(h.owner, () => { const v = value.get(); if (e.value !== v) e.value = v; });
      effect(h.owner, () => { e.placeholder = placeholder(); });
      e.addEventListener("input", () => { const v = e.value; call(value.set, v); call(onChange, v); });
      e.addEventListener("keydown", (ev) => { if (ev.key === "Enter" && !ev.isComposing) call(onSubmit); });
    },
    std_ui_Checkbox: (h, checked, onChange, label) => {
      const e = elem("label", "aiol-check");
      const box_ = elem("input");
      box_.type = "checkbox";
      const t = elem("span");
      e.append(box_, t);
      insert(h, e);
      effect(h.owner, () => { box_.checked = checked(); });
      effect(h.owner, () => { t.textContent = label(); t.hidden = t.textContent === ""; });
      box_.addEventListener("change", () => { const v = box_.checked; box_.checked = untrack(checked); call(onChange, v); });
    },
    std_ui_SegmentedControl: (h, selection, options) => {
      const e = elem("div", "aiol-seg");
      e.setAttribute("role", "radiogroup");
      insert(h, e);
      let buttons = [];
      effect(h.owner, () => {
        const opts = options();
        e.textContent = "";
        buttons = opts.map(([value, label]) => {
          const b = elem("button", "aiol-seg-item");
          b.type = "button";
          b.setAttribute("role", "radio");
          b.textContent = label;
          b.addEventListener("click", () => call(selection.set, value));
          e.appendChild(b);
          return [b, value];
        });
      });
      effect(h.owner, () => {
        const cur = selection.get();
        for (const [b, value] of buttons) { const on = eq(cur, value); b.classList.toggle("aiol-on", on); b.setAttribute("aria-checked", String(on)); }
      });
    },
    std_ui_Spacer: (h) => { insert(h, elem("div", "aiol-spacer")); },
    std_ui_Divider: (h) => { insert(h, elem("hr", "aiol-divider")); },
    std_ui_Spinner: (h, label) => {
      const e = elem("div", "aiol-spinner");
      e.setAttribute("role", "status");
      insert(h, e);
      effect(h.owner, () => { e.setAttribute("aria-label", label()); });
    },
    std_ui_Scroll: (h, maxHeight, gap, content) => {
      const e = elem("div", "aiol-scroll aiol-col");
      insert(h, e);
      effect(h.owner, () => { e.style.maxHeight = maxHeight() + "px"; e.style.gap = gap() + "px"; });
      content({ el: e, before: null, owner: h.owner });
    },
    std_ui_Image: (h, src, alt, width, height) => {
      const e = elem("img", "aiol-image");
      insert(h, e);
      effect(h.owner, () => { e.src = src(); });
      effect(h.owner, () => { const a = alt(); e.alt = a === null ? "" : a; if (a === null) e.setAttribute("role", "presentation"); else e.removeAttribute("role"); });
      effect(h.owner, () => { const w = width(), ht = height(); e.style.width = w > 0 ? w + "px" : ""; e.style.height = ht > 0 ? ht + "px" : ""; });
    },
    // `task(deps) { ... }`: runs now and when a dependency's value changes.
    ui_task: (h, deps, body) => {
      let run = null, prev;
      h.owner.cleanups.push(() => { if (run) run.alive = false; });
      effect(h.owner, () => {
        const d = deps();
        if (run && eq(d, prev)) return;
        prev = d;
        untrack(() => {
          if (run) run.alive = false;
          const r = run = { alive: true };
          call(body, r);
        });
      });
    },
    ui_task_set: (run, c, v) => { if (run.alive) U.ui_set(c, v); },
    std_ui_Router: (t, h, route, notFound, onChange, content) => {
      const hasHistory = typeof window !== "undefined" && window.history && window.location;
      const here = () => (hasHistory ? window.location.hash.replace(/^#/, "") : "");
      // An unknown address selects `not_found` (when given), which keeps the address as typed.
      const parse = (p) => { const r = routeParse(p, t); return r !== null ? r : untrack(notFound); };
      if (hasHistory) {
        const start = parse(here() || "/");
        if (start !== null && here() !== "") route.set(start);
        else history.replaceState(history.state, "", "#" + routePath(untrack(route.get), t));
        const onPop = () => { const r = parse(here() || "/"); if (r !== null) route.set(r); };
        window.addEventListener("popstate", onPop);
        h.owner.cleanups.push(() => window.removeEventListener("popstate", onPop));
        effect(h.owner, () => {
          const cur = route.get(), nf = untrack(notFound);
          // `not_found` keeps an unknown address as typed; once the app navigates, the address follows.
          if (nf !== null && eq(cur, nf) && routeParse(here() || "/", t) === null) return;
          const p = routePath(cur, t);
          if (p !== here()) history.pushState(null, "", "#" + p);
        });
      }
      // `on_change` after each change of route; it leaves alone the state that the click (or
      // address change) which changed the route set too, except the route itself.
      let last = untrack(route.get);
      effect(h.owner, () => {
        const cur = route.get();
        if (eq(cur, last)) return;
        last = cur;
        const cell = route.get.cell;
        untrack(() => {
          const was = [keepTurn, keepCell];
          if (cell && cell.turn !== undefined) { keepTurn = cell.turn; keepCell = cell; }
          try { call(onChange, cur); } finally { [keepTurn, keepCell] = was; }
        });
      });
      content(h);
    },
  };

  // ---------------------------------------------------------------- program entry
  function exit(code) { if (IS_NODE) process.exit(code); }
  function reportPanic(e) {
    if (e instanceof AiolPanic) E.std_io_eprint("panic: " + e.aiolMessage);
    else E.std_io_eprint("internal error: " + (e && e.stack ? e.stack : e));
  }
  async function runMain(main, isResult, errTd, name) {
    progName = name;
    try {
      const r = await main();
      if (isResult && r && r.ok === false) {
        E.std_io_eprint("error: " + show(r.v, errTd));
        exit(1);
      }
    } catch (e) {
      reportPanic(e);
      exit(101);
    }
  }

  // ---------------------------------------------------------------- tests
  let seed = 0x2545f491;
  function rnd() { seed ^= seed << 13; seed ^= seed >>> 17; seed ^= seed << 5; return (seed >>> 0) / 4294967296; }
  function rint(lo, hi) { return lo + Math.floor(rnd() * (hi - lo + 1)); }
  function gen(t, size) {
    const d = T[t];
    switch (d ? d.k : "dyn") {
      case "int": { const r = rnd(); return r < 0.1 ? 0 : r < 0.2 ? rint(-1, 1) : rint(-size * 10, size * 10); }
      case "float": return rnd() < 0.1 ? 0 : (rnd() - 0.5) * size * 20;
      case "bool": return rnd() < 0.5;
      case "str": { const n = rint(0, size); const cs = "abcxyz AZ09_-가나é"; let s = ""; for (let i = 0; i < n; i++) s += [...cs][rint(0, [...cs].length - 1)]; return s; }
      case "bytes": { const n = rint(0, size); const o = new Uint8Array(n); for (let i = 0; i < n; i++) o[i] = rint(0, 255); return o; }
      case "unit": return undefined;
      case "opt": return rnd() < 0.25 ? null : gen(d.t, size);
      case "list": { const n = rint(0, Math.min(size, 8)); const o = []; for (let i = 0; i < n; i++) o.push(gen(d.t, size >> 1)); return o; }
      case "set": { const n = rint(0, Math.min(size, 8)); const o = new Set(); for (let i = 0; i < n; i++) o.add(gen(d.t, size >> 1)); return o; }
      case "map": { const n = rint(0, Math.min(size, 6)); const m = new Map(); for (let i = 0; i < n; i++) m.set(gen(d.k2, size >> 1), gen(d.v, size >> 1)); return m; }
      case "tuple": return d.ts.map((x) => gen(x, size));
      case "result": return rnd() < 0.5 ? Ok(gen(d.a, size)) : Err(gen(d.b, size));
      case "record": { const o = { $a: d.adt }; for (const [n, ft] of d.fields) o[n] = gen(ft, size >> 1); return o; }
      case "enum": { const i = rint(0, d.variants.length - 1); const o = { $a: d.adt, $v: i }; for (const [n, ft] of d.variants[i][1]) o[n] = gen(ft, size >> 1); return o; }
      default: return null;
    }
  }
  async function runTests(all, json) {
    const filter = IS_NODE ? process.env.AIOL_TEST_FILTER : null;
    const tests = filter ? all.filter((t) => t.name.includes(filter) || t.module.includes(filter)) : all;
    const results = [];
    let failed = 0;
    for (const t of tests) {
      const start = Date.now();
      let error = null;
      const runs = t.params.length ? 100 : 1;
      for (let i = 0; i < runs && !error; i++) {
        const args = t.params.map((p) => gen(p, 2 + (i % 20)));
        try {
          const r = await t.fn(...args);
          if (r !== undefined) error = { message: "test returned early: " + showDyn(r, true) };
        } catch (e) {
          if (e instanceof ExpectFail) error = { message: e.message, values: e.parts.map(([src, v, td]) => [src, showT(v, td, true)]).filter(([src, v]) => src !== v) };
          else if (e instanceof AiolPanic) error = { message: "panic: " + e.aiolMessage };
          else error = { message: "internal error: " + (e && e.stack ? e.stack : e) };
        }
        if (error && t.params.length) error.inputs = args.map((a, j) => showT(a, t.params[j], true));
      }
      if (error) failed++;
      results.push({ module: t.module, name: t.name, ok: !error, ms: Date.now() - start, error });
    }
    if (json) {
      E.std_io_print(JSON.stringify({ passed: results.length - failed, failed, tests: results }));
    } else {
      for (const r of results) {
        E.std_io_print((r.ok ? "PASS " : "FAIL ") + r.module + ": " + r.name);
        if (!r.ok) {
          E.std_io_print("     " + r.error.message);
          for (const [src, v] of r.error.values || []) E.std_io_print("       " + src + " = " + v);
          if (r.error.inputs) E.std_io_print("       inputs: " + r.error.inputs.join(", "));
        }
      }
      E.std_io_print("\n" + (results.length - failed) + " passed, " + failed + " failed");
    }
    exit(failed ? 1 : 0);
  }

  return Object.assign({ init, panic, iadd, isub, imul, idiv, irem, show, eq, cmp, copy, index, setIndex, mapGet, url, Ok, Err, pushNet, popNet, runMain, runTests, ExpectFail, adt, policy }, S, BY, C, CA, E, D, U);
})();
