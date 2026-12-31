/* AIOL C runtime: platform layer (Linux, macOS, Windows), effects, panics,
 * program entry and the test runner. */
#include <ctype.h>
#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <winhttp.h>
#include <direct.h>
#include <io.h>
#include <fcntl.h>
#include <shellapi.h>
#include <winsock2.h>
#include <ws2tcpip.h>
#else
#include <sys/socket.h>
#include <netinet/in.h>
#include <arpa/inet.h>
#include <sys/time.h>
#include <unistd.h>
#include <sys/stat.h>
#include <dirent.h>
#include <dlfcn.h>
#include <pthread.h>
#include <signal.h>
#include <sys/mman.h>
#endif

/* ---------------------------------------------------------------- panics and test control */
static jmp_buf* g_test_jmp;
static char* g_fail_msg;
static AV g_fail_parts = {.k = K_UNIT};
static int g_net_depth;

static void out_write(FILE* f, const char* s, int64_t n) {
  fwrite(s, 1, (size_t)n, f);
  fputc('\n', f);
  fflush(f);
}
static void aiol_panic(const char* msg) {
  if (g_test_jmp) {
    size_t n = strlen(msg);
    free(g_fail_msg);
    g_fail_msg = xmalloc(n + 8);
    snprintf(g_fail_msg, n + 8, "panic: %s", msg);
    longjmp(*g_test_jmp, 1);
  }
  fprintf(stderr, "panic: %s\n", msg);
  fflush(stdout);
  exit(101);
}
static void aiol_panic_v(AV s) { aiol_panic(STR(s)->d); }
/* expect failure: (source text, value) pairs. */
static void aiol_expect_fail(const char* msg, int n, const char* const* srcs, const AV* vals) {
  if (!g_test_jmp) aiol_panic(msg);
  free(g_fail_msg);
  g_fail_msg = xmalloc(strlen(msg) + 1);
  strcpy(g_fail_msg, msg);
  AV parts = aiol_list_new(n);
  for (int i = 0; i < n; i++) {
    AV shown = show_nested(vals[i]);
    if (strcmp(STR(shown)->d, srcs[i]) == 0) { aiol_release(shown); continue; }
    AV pr[2] = {aiol_cstr(srcs[i]), shown};
    list_push_owned(parts, aiol_rec(ADT_TUPLE, 0, 2, pr));
    aiol_release(pr[0]);
    aiol_release(pr[1]);
  }
  g_fail_parts = parts;
  longjmp(*g_test_jmp, 1);
}

/* `panics(|| ...)` in tests: true if calling `f` panics (or fails an `expect`). */
static AV rt_panics(AV f) {
  jmp_buf jb;
  jmp_buf* outer = g_test_jmp;
  g_test_jmp = &jb;
  int panicked = setjmp(jb) != 0;
  if (!panicked) aiol_release(aiol_call(f, NULL));
  g_test_jmp = outer;
  if (panicked) {
    free(g_fail_msg);
    g_fail_msg = NULL;
    if (g_fail_parts.k != K_UNIT) aiol_release(g_fail_parts);
    g_fail_parts = AV_UNIT;
  }
  return AV_BOOL(panicked);
}

/* ---------------------------------------------------------------- io */
static AV rt_std_io_print(AV s) { out_write(stdout, STR(s)->d, STR(s)->len); return AV_UNIT; }
static AV rt_std_io_eprint(AV s) { fflush(stdout); out_write(stderr, STR(s)->d, STR(s)->len); return AV_UNIT; }
static AV rt_std_io_read_line(void) {
  SB b = {0};
  int c, any = 0;
  fflush(stdout);
  while ((c = fgetc(stdin)) != EOF) {
    any = 1;
    if (c == '\n') break;
    sb_putc(&b, (char)c);
  }
  if (!any) { free(b.d); return AV_NONE; }
  if (b.len && b.d[b.len - 1] == '\r') b.len--;
  return sb_done_text(&b);
}

static void read_stdin(SB* b) {
  char buf[65536];
  size_t n;
  fflush(stdout);
  while ((n = fread(buf, 1, sizeof buf, stdin)) > 0) sb_add(b, buf, (int64_t)n);
}
static AV rt_std_io_read_all(void) {
  SB b = {0};
  read_stdin(&b);
  return sb_done_text(&b);
}
static AV rt_std_io_read_all_bytes(void) {
  SB b = {0};
#ifdef _WIN32
  int was = _setmode(_fileno(stdin), _O_BINARY);
  read_stdin(&b);
  _setmode(_fileno(stdin), was);
#else
  read_stdin(&b);
#endif
  return sb_done_bytes(&b);
}
static AV rt_std_io_write_bytes(AV data) {
#ifdef _WIN32
  fflush(stdout);
  int was = _setmode(_fileno(stdout), _O_BINARY);
  fwrite(STR(data)->d, 1, (size_t)STR(data)->len, stdout);
  fflush(stdout);
  _setmode(_fileno(stdout), was);
#else
  fwrite(STR(data)->d, 1, (size_t)STR(data)->len, stdout);
  fflush(stdout);
#endif
  return AV_UNIT;
}

/* ---------------------------------------------------------------- env */
#ifdef _WIN32
static char* utf16_to_utf8(const wchar_t* w) {
  int n = WideCharToMultiByte(CP_UTF8, 0, w, -1, NULL, 0, NULL, NULL);
  char* s = xmalloc((size_t)(n > 0 ? n : 1));
  WideCharToMultiByte(CP_UTF8, 0, w, -1, s, n, NULL, NULL);
  if (n <= 0) s[0] = 0;
  return s;
}
static wchar_t* utf8_to_utf16(const char* s) {
  int n = MultiByteToWideChar(CP_UTF8, 0, s, -1, NULL, 0);
  wchar_t* w = xmalloc(sizeof(wchar_t) * (size_t)(n > 0 ? n : 1));
  MultiByteToWideChar(CP_UTF8, 0, s, -1, w, n);
  if (n <= 0) w[0] = 0;
  return w;
}
#endif
static AV rt_std_env_exit(AV code) {
  fflush(stdout);
  fflush(stderr);
  exit((int)code.u.i);
  return AV_UNIT;
}
static AV rt_std_env_args(void) {
  AV l = aiol_list_new(4);
#ifdef _WIN32
  int n = 0;
  wchar_t** wv = CommandLineToArgvW(GetCommandLineW(), &n);
  for (int i = 0; i < n; i++) { char* s = utf16_to_utf8(wv[i]); list_push_owned(l, aiol_cstr(s)); free(s); }
  LocalFree(wv);
#else
  for (int i = 0; i < g_argc; i++) list_push_owned(l, aiol_text(g_argv[i], (int64_t)strlen(g_argv[i])));
#endif
  return l;
}
static AV rt_std_env_get(AV name) {
#ifdef _WIN32
  wchar_t* w = utf8_to_utf16(STR(name)->d);
  const wchar_t* v = _wgetenv(w);
  free(w);
  if (!v) return AV_NONE;
  char* s = utf16_to_utf8(v);
  AV r = aiol_cstr(s);
  free(s);
  return r;
#else
  const char* v = getenv(STR(name)->d);
  return v ? aiol_text(v, (int64_t)strlen(v)) : AV_NONE;
#endif
}

/* ---------------------------------------------------------------- fs */
static FILE* open_file(const char* path, const char* mode) {
#ifdef _WIN32
  wchar_t* wp = utf8_to_utf16(path);
  wchar_t* wm = utf8_to_utf16(mode);
  FILE* f = _wfopen(wp, wm);
  free(wp);
  free(wm);
  return f;
#else
  return fopen(path, mode);
#endif
}
static AV fs_error(int e, AV path) {
  if (e == ENOENT) { AV p = aiol_rt(path); return err_owned(std_rec("std.fs.Error", "NotFound", 1, &p)); }
  if (e == EACCES || e == EPERM) { AV p = aiol_rt(path); return err_owned(std_rec("std.fs.Error", "Denied", 1, &p)); }
  AV m = aiol_cstr(strerror(e));
  return err_owned(std_rec("std.fs.Error", "Other", 1, &m));
}

/* ---------------------------------------------------------------- capability limits
 * `[capabilities.fs] read`/`write` and `[capabilities.net] hosts` in aiol.toml (the generated
 * `main` calls `aiol_policy`). A count of -1 means no limit. A path is checked after `.`, `..`
 * and symbolic links are resolved the way the system will resolve them, so `public/../secret`
 * and a link inside `public/` that points out of it are both outside `public/`. */
static char** g_fs_roots[2]; /* 0: may read, 1: may write */
static int g_fs_nroots[2] = {-1, -1};
static const char** g_net_hosts;
static int g_net_nhosts = -1;

typedef struct { char* d; size_t len, cap; } PBuf;
static void pb_put(PBuf* b, const char* s, size_t n) {
  if (b->len + n + 1 > b->cap) {
    b->cap = (b->len + n + 1) * 2;
    b->d = realloc(b->d, b->cap);
    if (!b->d) aiol_panic("out of memory");
  }
  memcpy(b->d + b->len, s, n);
  b->len += n;
  b->d[b->len] = 0;
}
/* The absolute path the system will reach for `path` (NULL if it cannot tell, such as a loop of
 * links). follow_last = 0 keeps a final symbolic link itself, as `lstat` and `remove` do. Parts
 * that do not exist yet are kept as written. */
static char* fs_resolve(const char* path, int follow_last) {
#ifdef _WIN32
  /* Windows: `.` and `..` only (symbolic links and junctions are not followed here). */
  (void)follow_last;
  wchar_t* w = utf8_to_utf16(path);
  DWORD cap = 32768;
  wchar_t* full = xmalloc(sizeof(wchar_t) * cap);
  DWORD n = GetFullPathNameW(w, cap, full, NULL);
  free(w);
  if (n == 0 || n >= cap) { free(full); return NULL; }
  for (DWORD i = 0; i < n; i++) if (full[i] == L'/') full[i] = L'\\';
  while (n > 3 && full[n - 1] == L'\\') full[--n] = 0;
  char* u = utf16_to_utf8(full);
  free(full);
  return u;
#else
  size_t plen = strlen(path);
  if (plen > 0 && path[plen - 1] == '/') follow_last = 1;
  PBuf out = {0}, rest = {0};
  pb_put(&out, "", 0);
  if (path[0] != '/') {
    char cwd[4096];
    if (!getcwd(cwd, sizeof cwd)) { free(out.d); return NULL; }
    if (strcmp(cwd, "/") != 0) pb_put(&out, cwd, strlen(cwd));
  }
  pb_put(&rest, path, plen);
  size_t pos = 0;
  int links = 0;
  while (pos < rest.len) {
    while (pos < rest.len && rest.d[pos] == '/') pos++;
    size_t s0 = pos;
    while (pos < rest.len && rest.d[pos] != '/') pos++;
    size_t n = pos - s0;
    if (n == 0 || (n == 1 && rest.d[s0] == '.')) continue;
    if (n == 2 && rest.d[s0] == '.' && rest.d[s0 + 1] == '.') {
      while (out.len > 0 && out.d[out.len - 1] != '/') out.len--;
      if (out.len > 0) out.len--;
      out.d[out.len] = 0;
      continue;
    }
    size_t keep = out.len;
    pb_put(&out, "/", 1);
    pb_put(&out, rest.d + s0, n);
    int last = 1;
    for (size_t j = pos; j < rest.len; j++) if (rest.d[j] != '/') { last = 0; break; }
    if (last && !follow_last) continue;
    struct stat st;
    if (lstat(out.d, &st) != 0 || !S_ISLNK(st.st_mode)) continue;
    char target[4096];
    ssize_t t = ++links > 40 ? -1 : readlink(out.d, target, sizeof target - 1);
    if (t <= 0) { free(out.d); free(rest.d); return NULL; }
    out.len = target[0] == '/' ? 0 : keep;
    out.d[out.len] = 0;
    PBuf next = {0};
    pb_put(&next, target, (size_t)t);
    pb_put(&next, "/", 1);
    pb_put(&next, rest.d + pos, rest.len - pos);
    free(rest.d);
    rest = next;
    pos = 0;
  }
  free(rest.d);
  if (out.len == 0) pb_put(&out, "/", 1);
  return out.d;
#endif
}
/* `r` is `root` or inside it. */
static int fs_within(const char* r, const char* root) {
  size_t k = strlen(root);
#ifdef _WIN32
  if (_strnicmp(r, root, k) != 0) return 0;
  return r[k] == 0 || r[k] == '\\' || (k > 0 && root[k - 1] == '\\');
#else
  if (strncmp(r, root, k) != 0) return 0;
  return r[k] == 0 || r[k] == '/' || (k > 0 && root[k - 1] == '/');
#endif
}
static int fs_allowed_c(const char* path, int write, int follow_last) {
  int n = g_fs_nroots[write];
  if (n < 0) return 1;
  char* r = fs_resolve(path, follow_last);
  if (!r) return 0;
  int ok = 0;
  for (int i = 0; i < n && !ok; i++) ok = fs_within(r, g_fs_roots[write][i]);
  free(r);
  return ok;
}
/* A NUL character would cut the path short (`a.txt\0.png` is `a.txt` to the system): refused. */
static int fs_allowed(AV path, int write, int follow_last) {
  return !memchr(STR(path)->d, 0, (size_t)STR(path)->len) && fs_allowed_c(STR(path)->d, write, follow_last);
}
static AV fs_denied(AV path) { AV p = aiol_rt(path); return err_owned(std_rec("std.fs.Error", "Denied", 1, &p)); }
/* Folders are relative to the directory the program starts in. */
static void aiol_policy(const char** read, int nr, const char** write, int nw, const char** hosts, int nh) {
  const char** lists[2] = {read, write};
  int ns[2] = {nr, nw};
  for (int k = 0; k < 2; k++) {
    g_fs_nroots[k] = ns[k];
    if (ns[k] <= 0) continue;
    g_fs_roots[k] = xmalloc(sizeof(char*) * (size_t)ns[k]);
    int m = 0;
    for (int i = 0; i < ns[k]; i++) {
      char* r = fs_resolve(lists[k][i], 1);
      if (r) g_fs_roots[k][m++] = r;
    }
    g_fs_nroots[k] = m;
  }
  g_net_hosts = hosts;
  g_net_nhosts = nh;
}
static AV fs_read_any(AV path, int bytes) {
  FILE* f = open_file(STR(path)->d, "rb");
  if (!f) return fs_error(errno, path);
  SB b = {0};
  char buf[65536];
  size_t n;
  while ((n = fread(buf, 1, sizeof buf, f)) > 0) sb_add(&b, buf, (int64_t)n);
  if (ferror(f)) {
    /* A directory opens on POSIX and fails here (EISDIR): an error, not empty text. */
    int e = errno;
    fclose(f);
    free(b.d);
    return fs_error(e ? e : EIO, path);
  }
  fclose(f);
  return ok_owned(bytes ? sb_done_bytes(&b) : sb_done_text(&b));
}
static AV fs_read_raw(AV path) { return fs_read_any(path, 0); }
static AV fs_write_raw(AV path, AV text) {
  FILE* f = open_file(STR(path)->d, "wb");
  if (!f) return fs_error(errno, path);
  fwrite(STR(text)->d, 1, (size_t)STR(text)->len, f);
  fclose(f);
  return aiol_ok(AV_UNIT);
}
static AV rt_std_fs_read_text(AV path) { return fs_allowed(path, 0, 1) ? fs_read_raw(path) : fs_denied(path); }
static AV rt_std_fs_write_text(AV path, AV text) { return fs_allowed(path, 1, 1) ? fs_write_raw(path, text) : fs_denied(path); }
static AV rt_std_fs_read_bytes(AV path) { return fs_allowed(path, 0, 1) ? fs_read_any(path, 1) : fs_denied(path); }
/* write_text writes the AStr as it is, so it writes bytes too. */
static AV rt_std_fs_write_bytes(AV path, AV data) { return fs_allowed(path, 1, 1) ? fs_write_raw(path, data) : fs_denied(path); }
static AV rt_std_fs_exists(AV path) {
  if (!fs_allowed(path, 0, 1)) return AV_BOOL(0);
#ifdef _WIN32
  wchar_t* w = utf8_to_utf16(STR(path)->d);
  DWORD a = GetFileAttributesW(w);
  free(w);
  return AV_BOOL(a != INVALID_FILE_ATTRIBUTES);
#else
  struct stat st;
  return AV_BOOL(stat(STR(path)->d, &st) == 0);
#endif
}
static int path_is_dir(const char* p) {
#ifdef _WIN32
  wchar_t* w = utf8_to_utf16(p);
  DWORD a = GetFileAttributesW(w);
  free(w);
  return a != INVALID_FILE_ATTRIBUTES && (a & FILE_ATTRIBUTE_DIRECTORY);
#else
  struct stat st;
  return stat(p, &st) == 0 && S_ISDIR(st.st_mode);
#endif
}
static AV rt_std_fs_is_dir(AV path) { return AV_BOOL(fs_allowed(path, 0, 1) && path_is_dir(STR(path)->d)); }
#ifdef _WIN32
static int win_errno(DWORD e) {
  if (e == ERROR_FILE_NOT_FOUND || e == ERROR_PATH_NOT_FOUND || e == ERROR_INVALID_NAME) return ENOENT;
  if (e == ERROR_ACCESS_DENIED || e == ERROR_SHARING_VIOLATION) return EACCES;
  if (e == ERROR_DIR_NOT_EMPTY) return ENOTEMPTY;
  if (e == ERROR_DIRECTORY) return ENOTDIR;
  return EIO;
}
#endif
static AV rt_std_fs_info(AV path) {
  if (!fs_allowed(path, 0, 0)) return fs_denied(path);
  const char* kind;
  int64_t size = 0;
#ifdef _WIN32
  wchar_t* w = utf8_to_utf16(STR(path)->d);
  WIN32_FILE_ATTRIBUTE_DATA d;
  BOOL ok = GetFileAttributesExW(w, GetFileExInfoStandard, &d);
  free(w);
  if (!ok) return fs_error(win_errno(GetLastError()), path);
  if (d.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) kind = "Link";
  else if (d.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) kind = "Dir";
  else {
    kind = "File";
    size = ((int64_t)d.nFileSizeHigh << 32) | (int64_t)d.nFileSizeLow;
  }
#else
  struct stat st;
  if (lstat(STR(path)->d, &st) != 0) return fs_error(errno, path);
  if (S_ISLNK(st.st_mode)) kind = "Link";
  else if (S_ISDIR(st.st_mode)) kind = "Dir";
  else if (S_ISREG(st.st_mode)) {
    kind = "File";
    size = (int64_t)st.st_size;
  } else kind = "Other";
#endif
  AV fs[2] = {std_rec("std.fs.Kind", kind, 0, NULL), AV_INT(size)};
  return ok_owned(std_rec("std.fs.Info", NULL, 2, fs));
}
static AV rt_std_fs_list_dir(AV path) {
  if (!fs_allowed(path, 0, 1)) return fs_denied(path);
  AV l = aiol_list_new(8);
#ifdef _WIN32
  SB pat = {0};
  sb_add(&pat, STR(path)->d, STR(path)->len);
  sb_add(&pat, "\\*", 2);
  AV pv = sb_done(&pat);
  wchar_t* w = utf8_to_utf16(STR(pv)->d);
  aiol_release(pv);
  WIN32_FIND_DATAW fd;
  HANDLE h = FindFirstFileW(w, &fd);
  free(w);
  if (h == INVALID_HANDLE_VALUE) {
    int e = win_errno(GetLastError());
    aiol_release(l);
    return fs_error(e, path);
  }
  do {
    if (wcscmp(fd.cFileName, L".") == 0 || wcscmp(fd.cFileName, L"..") == 0) continue;
    char* n = utf16_to_utf8(fd.cFileName);
    list_push_owned(l, aiol_cstr(n));
    free(n);
  } while (FindNextFileW(h, &fd));
  FindClose(h);
#else
  DIR* d = opendir(STR(path)->d);
  if (!d) { aiol_release(l); return fs_error(errno, path); }
  struct dirent* e;
  while ((e = readdir(d))) {
    if (strcmp(e->d_name, ".") == 0 || strcmp(e->d_name, "..") == 0) continue;
    list_push_owned(l, aiol_text(e->d_name, (int64_t)strlen(e->d_name)));
  }
  closedir(d);
#endif
  rt_List_sort(&l);
  return ok_owned(l);
}
static int make_one_dir(const char* p) {
#ifdef _WIN32
  wchar_t* w = utf8_to_utf16(p);
  int r = _wmkdir(w);
  free(w);
  return r;
#else
  return mkdir(p, 0777);
#endif
}
/* The directory and any missing parents; fine if it already exists. */
static AV rt_std_fs_create_dir(AV path) {
  /* A link at the end counts by where it points: `out/l` -> /tmp is not a folder in `out`. */
  if (!fs_allowed(path, 1, 1)) return fs_denied(path);
  const char* p = STR(path)->d;
  int64_t n = STR(path)->len;
  char* buf = xmalloc((size_t)n + 1);
  memcpy(buf, p, (size_t)n + 1);
  for (int64_t i = 1; i <= n; i++) {
#ifdef _WIN32
    if (i < n && buf[i] != '/' && buf[i] != '\\') continue;
#else
    if (i < n && buf[i] != '/') continue; /* `\` is a character of a name on POSIX */
#endif
    char c = buf[i];
    buf[i] = 0;
    /* Each folder it makes must be allowed too (`x/../out/a` would make `x`). */
    if (g_fs_nroots[1] >= 0 && !path_is_dir(buf) && !fs_allowed_c(buf, 1, 0)) {
      free(buf);
      return fs_denied(path);
    }
    if (make_one_dir(buf) != 0 && errno != EEXIST) {
      int e = errno;
      free(buf);
      return fs_error(e, path);
    }
    buf[i] = c;
  }
  free(buf);
  if (!path_is_dir(p)) return fs_error(EEXIST, path);
  return aiol_ok(AV_UNIT);
}
/* A file, or an empty directory. */
static AV rt_std_fs_remove(AV path) {
  if (!fs_allowed(path, 1, 0)) return fs_denied(path);
#ifdef _WIN32
  wchar_t* w = utf8_to_utf16(STR(path)->d);
  BOOL ok = path_is_dir(STR(path)->d) ? RemoveDirectoryW(w) : DeleteFileW(w);
  free(w);
  if (!ok) return fs_error(win_errno(GetLastError()), path);
#else
  if (remove(STR(path)->d) != 0) return fs_error(errno, path);
#endif
  return aiol_ok(AV_UNIT);
}

/* ---------------------------------------------------------------- time, rand */
static AV rt_std_time_now_ms(void) {
#ifdef _WIN32
  FILETIME ft;
  GetSystemTimeAsFileTime(&ft);
  uint64_t t = ((uint64_t)ft.dwHighDateTime << 32) | ft.dwLowDateTime;
  return AV_INT((int64_t)(t / 10000 - 11644473600000ULL));
#else
  struct timespec ts;
  clock_gettime(CLOCK_REALTIME, &ts);
  return AV_INT((int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000);
#endif
}
static AV rt_std_time_sleep_ms(AV ms) {
  if (ms.u.i <= 0) return AV_UNIT;
#ifdef _WIN32
  Sleep((DWORD)ms.u.i);
#else
  struct timespec ts = {(time_t)(ms.u.i / 1000), (long)(ms.u.i % 1000) * 1000000L};
  nanosleep(&ts, NULL);
#endif
  return AV_UNIT;
}
static uint64_t g_rng = 0;
static uint64_t rng_next(void) {
  if (!g_rng) g_rng = (uint64_t)time(NULL) * 0x9E3779B97F4A7C15ULL ^ (uint64_t)(uintptr_t)&g_rng;
  g_rng ^= g_rng << 13;
  g_rng ^= g_rng >> 7;
  g_rng ^= g_rng << 17;
  return g_rng;
}
static AV rt_std_rand_int(AV lo, AV hi) {
  if (hi.u.i < lo.u.i) aiol_panic("rand.int: hi < lo");
  uint64_t span = (uint64_t)(hi.u.i - lo.u.i) + 1;
  return AV_INT(lo.u.i + (int64_t)(span ? rng_next() % span : rng_next()));
}
static AV rt_std_rand_float(void) { return AV_FLOAT((double)(rng_next() >> 11) / 9007199254740992.0); }

/* ---------------------------------------------------------------- storage */
static AV storage_path(AV key) {
  SB b = {0};
  sb_puts(&b, ".aiol-storage/");
  sb_add(&b, STR(key)->d, STR(key)->len);
  sb_puts(&b, ".json");
  return sb_done(&b);
}
static AV rt_std_storage_load(int td, AV key) {
  AV p = storage_path(key);
  AV r = fs_read_raw(p);
  aiol_release(p);
  if (!aiol_is_ok(r)) { aiol_release(r); return AV_NONE; }
  AV d = rt_std_json_decode(td, REC(r)->f[0]);
  aiol_release(r);
  AV out = aiol_is_ok(d) ? aiol_rt(REC(d)->f[0]) : AV_NONE;
  aiol_release(d);
  return out;
}
static AV rt_std_storage_save(int td, AV key, AV v) {
#ifdef _WIN32
  _mkdir(".aiol-storage");
#else
  mkdir(".aiol-storage", 0755);
#endif
  AV p = storage_path(key);
  AV text = rt_std_json_encode(td, v);
  AV r = fs_write_raw(p, text);
  aiol_release(r);
  aiol_release(text);
  aiol_release(p);
  return AV_UNIT;
}

/* ---------------------------------------------------------------- net */
#define NET_MAX 64
static AV g_net[NET_MAX];
static void aiol_push_net(AV p) {
  if (g_net_depth >= NET_MAX) aiol_panic("`with net` nested too deeply");
  g_net[g_net_depth++] = aiol_rt(p);
}
static void aiol_pop_net(void) {
  if (g_net_depth > 0) aiol_release(g_net[--g_net_depth]);
}
/* Takes the body's buffer: `body` as text and `body_bytes` as received. */
static AV http_response(int64_t status, SB* b) {
  AV fs[3] = {AV_INT(status), AV_UNIT, aiol_bytes_new(b->d ? b->d : "", b->len)};
  fs[1] = sb_done_text(b);
  return ok_owned(std_rec("std.http.Response", NULL, 3, fs));
}
static AV http_network_error(const char* msg) {
  AV m = aiol_cstr(msg);
  return err_owned(std_rec("std.http.Error", "Network", 1, &m));
}
static AV http_timeout(void) { return err_owned(std_rec("std.http.Error", "Timeout", 0, NULL)); }
static AV http_denied(const char* host) {
  AV h = aiol_cstr(host);
  for (int64_t i = 0; i < STR(h)->len; i++) STR(h)->d[i] = (char)tolower((unsigned char)STR(h)->d[i]);
  return err_owned(std_rec("std.http.Error", "Denied", 1, &h));
}
/* `host` is one of [capabilities.net] hosts (`*.example.org`: any name that ends in `.example.org`).
 * Case and a final dot do not matter; a percent sign (an encoded name) never matches. */
static int net_host_allowed(const char* host) {
  if (g_net_nhosts < 0) return 1;
  /* `localhost.` is another name, as in a browser: list it to allow it. */
  size_t a = strlen(host);
  if (a == 0 || a > 255 || memchr(host, '%', a)) return 0;
  char h[256];
  for (size_t i = 0; i < a; i++) h[i] = (char)tolower((unsigned char)host[i]);
  h[a] = 0;
  for (int i = 0; i < g_net_nhosts; i++) {
    const char* p = g_net_hosts[i];
    if (p[0] == '*' && p[1] == '.') {
      size_t b = strlen(p + 1);
      if (a > b && strcmp(h + a - b, p + 1) == 0) return 1;
    } else if (strcmp(h, p) == 0) {
      return 1;
    }
  }
  return 0;
}

#ifdef _WIN32
static char* str_dup_n(const char* p, size_t n) {
  char* d = xmalloc(n + 1);
  memcpy(d, p, n);
  d[n] = 0;
  return d;
}
/* A redirect's Location made absolute against the URL it came from. */
static char* http_join(const char* base, const char* loc) {
  size_t i = strcspn(loc, ":/?#");
  if (loc[i] == ':' && i > 0) return str_dup_n(loc, strlen(loc));
  const char* sep = strstr(base, "://");
  size_t scheme_end = sep ? (size_t)(sep - base) : 0;
  size_t origin_end = sep ? scheme_end + 3 + strcspn(base + scheme_end + 3, "/?#") : strlen(base);
  PBuf b = {0};
  if (loc[0] == '/' && loc[1] == '/') {
    pb_put(&b, base, scheme_end + 1);
  } else if (loc[0] == '/') {
    pb_put(&b, base, origin_end);
  } else {
    size_t path_end = origin_end + strcspn(base + origin_end, "?#");
    size_t dir_end = path_end;
    while (dir_end > origin_end && base[dir_end - 1] != '/') dir_end--;
    if (dir_end == origin_end) {
      pb_put(&b, base, origin_end);
      pb_put(&b, "/", 1);
    } else {
      pb_put(&b, base, dir_end);
    }
  }
  pb_put(&b, loc, strlen(loc));
  return b.d;
}
/* Redirects are followed here, one hop at a time, so every hop's host is checked. */
static AV http_request(const char* method, AV url, AV body) {
  int post = strcmp(method, "POST") == 0;
  char* cur = str_dup_n(STR(url)->d, (size_t)STR(url)->len);
  AV result;
  for (int hop = 0;; hop++) {
    if (hop > 10) { result = http_network_error("too many redirects"); break; }
    wchar_t* wurl = utf8_to_utf16(cur);
    URL_COMPONENTS uc;
    memset(&uc, 0, sizeof uc);
    uc.dwStructSize = sizeof uc;
    wchar_t host[256], path[4096];
    uc.lpszHostName = host;
    uc.dwHostNameLength = 256;
    uc.lpszUrlPath = path;
    uc.dwUrlPathLength = 4096;
    wchar_t extra[4096];
    uc.lpszExtraInfo = extra;
    uc.dwExtraInfoLength = 4096;
    if (!WinHttpCrackUrl(wurl, 0, 0, &uc)) { free(wurl); result = http_network_error("invalid URL"); break; }
    free(wurl);
    if (uc.nScheme != INTERNET_SCHEME_HTTP && uc.nScheme != INTERNET_SCHEME_HTTPS) { result = http_network_error("only http and https URLs can be fetched"); break; }
    char* h8 = utf16_to_utf8(host);
    if (!net_host_allowed(h8)) { result = http_denied(h8); free(h8); break; }
    free(h8);
    wchar_t full[8192];
    _snwprintf(full, 8192, L"%ls%ls", path, extra);
    HINTERNET s = WinHttpOpen(L"aiol/0.1", WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_NO_PROXY_NAME, WINHTTP_NO_PROXY_BYPASS, 0);
    HINTERNET c = s ? WinHttpConnect(s, host, uc.nPort, 0) : NULL;
    HINTERNET r = c ? WinHttpOpenRequest(c, post ? L"POST" : L"GET", full, NULL, WINHTTP_NO_REFERER, WINHTTP_DEFAULT_ACCEPT_TYPES, uc.nScheme == INTERNET_SCHEME_HTTPS ? WINHTTP_FLAG_SECURE : 0) : NULL;
    if (r) {
      WinHttpSetTimeouts(r, 30000, 30000, 30000, 30000);
      DWORD off = WINHTTP_DISABLE_REDIRECTS;
      WinHttpSetOption(r, WINHTTP_OPTION_DISABLE_FEATURE, &off, sizeof off);
    }
    const char* data = post && body.k == K_STR ? STR(body)->d : NULL;
    DWORD dlen = post && body.k == K_STR ? (DWORD)STR(body)->len : 0;
    int again = 0;
    if (!r || !WinHttpSendRequest(r, WINHTTP_NO_ADDITIONAL_HEADERS, 0, (LPVOID)data, dlen, dlen, 0) || !WinHttpReceiveResponse(r, NULL)) {
      DWORD e = GetLastError();
      result = e == ERROR_WINHTTP_TIMEOUT ? http_timeout() : http_network_error("request failed");
    } else {
      DWORD status = 0, sz = sizeof status;
      WinHttpQueryHeaders(r, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_HEADER_NAME_BY_INDEX, &status, &sz, WINHTTP_NO_HEADER_INDEX);
      wchar_t loc[8192];
      DWORD lsz = sizeof loc;
      if ((status == 301 || status == 302 || status == 303 || status == 307 || status == 308) &&
          WinHttpQueryHeaders(r, WINHTTP_QUERY_LOCATION, WINHTTP_HEADER_NAME_BY_INDEX, loc, &lsz, WINHTTP_NO_HEADER_INDEX) && loc[0]) {
        char* l8 = utf16_to_utf8(loc);
        char* next = http_join(cur, l8);
        free(l8);
        free(cur);
        cur = next;
        if (status == 303 || status == 301 || status == 302) post = 0;
        again = 1;
      } else {
        SB b = {0};
        DWORD avail = 0;
        while (WinHttpQueryDataAvailable(r, &avail) && avail > 0) {
          sb_grow(&b, avail);
          DWORD got = 0;
          if (!WinHttpReadData(r, b.d + b.len, avail, &got) || got == 0) break;
          b.len += got;
        }
        result = http_response(status, &b);
      }
    }
    if (r) WinHttpCloseHandle(r);
    if (c) WinHttpCloseHandle(c);
    if (s) WinHttpCloseHandle(s);
    if (!again) break;
  }
  free(cur);
  return result;
}
#else
/* libcurl is loaded at run time, so binaries have no build-time dependency on it. */
typedef void* (*curl_init_t)(void);
typedef int (*curl_setopt_t)(void*, int, ...);
typedef int (*curl_perform_t)(void*);
typedef int (*curl_getinfo_t)(void*, int, ...);
typedef void (*curl_cleanup_t)(void*);
typedef const char* (*curl_strerror_t)(int);
typedef void* (*curl_url_t)(void);
typedef int (*curl_url_set_t)(void*, int, const char*, unsigned);
typedef int (*curl_url_get_t)(void*, int, char**, unsigned);
typedef void (*curl_url_cleanup_t)(void*);
typedef void (*curl_free_t)(void*);
static struct {
  int tried;
  curl_init_t init;
  curl_setopt_t setopt;
  curl_perform_t perform;
  curl_getinfo_t getinfo;
  curl_cleanup_t cleanup;
  curl_strerror_t strerror_;
  curl_url_t url;
  curl_url_set_t url_set;
  curl_url_get_t url_get;
  curl_url_cleanup_t url_cleanup;
  curl_free_t free_;
} g_curl;
static int curl_load(void) {
  if (g_curl.tried) return g_curl.init != NULL;
  g_curl.tried = 1;
  const char* names[] = {"libcurl.so.4", "libcurl.so", "libcurl-gnutls.so.4", "libcurl.4.dylib", "libcurl.dylib", NULL};
  void* h = NULL;
  for (int i = 0; names[i] && !h; i++) h = dlopen(names[i], RTLD_NOW);
  if (!h) return 0;
  g_curl.setopt = (curl_setopt_t)dlsym(h, "curl_easy_setopt");
  g_curl.perform = (curl_perform_t)dlsym(h, "curl_easy_perform");
  g_curl.getinfo = (curl_getinfo_t)dlsym(h, "curl_easy_getinfo");
  g_curl.cleanup = (curl_cleanup_t)dlsym(h, "curl_easy_cleanup");
  g_curl.strerror_ = (curl_strerror_t)dlsym(h, "curl_easy_strerror");
  /* The URL parser (libcurl 7.62+): hosts are checked as libcurl itself reads them. */
  g_curl.url = (curl_url_t)dlsym(h, "curl_url");
  g_curl.url_set = (curl_url_set_t)dlsym(h, "curl_url_set");
  g_curl.url_get = (curl_url_get_t)dlsym(h, "curl_url_get");
  g_curl.url_cleanup = (curl_url_cleanup_t)dlsym(h, "curl_url_cleanup");
  g_curl.free_ = (curl_free_t)dlsym(h, "curl_free");
  if (!g_curl.url_set || !g_curl.url_get || !g_curl.url_cleanup || !g_curl.free_) g_curl.url = NULL;
  g_curl.init = (curl_init_t)dlsym(h, "curl_easy_init");
  return g_curl.init && g_curl.setopt && g_curl.perform && g_curl.getinfo && g_curl.cleanup;
}
static size_t curl_write_cb(char* p, size_t sz, size_t n, void* ud) {
  sb_add((SB*)ud, p, (int64_t)(sz * n));
  return sz * n;
}
/* AV_UNIT when `url` may be fetched: http or https, and a host [capabilities.net] allows. */
static AV net_check(const char* url) {
  /* The scheme first, as a browser reads it: `mailto:a@b` is not http, whatever curl makes of it. */
  size_t sl = 0;
  char sc[6] = {0};
  if (isalpha((unsigned char)url[0]))
    for (; isalnum((unsigned char)url[sl]) || url[sl] == '+' || url[sl] == '-' || url[sl] == '.'; sl++)
      if (sl < 5) sc[sl] = (char)tolower((unsigned char)url[sl]);
  if (url[sl] == ':' && !(sl == 4 && strcmp(sc, "http") == 0) && !(sl == 5 && strcmp(sc, "https") == 0))
    return http_network_error("only http and https URLs can be fetched");
  if (!g_curl.url) return g_net_nhosts < 0 ? AV_UNIT : http_network_error("cannot check the host for [capabilities.net]: this libcurl is older than 7.62");
  void* u = g_curl.url();
  char* scheme = NULL;
  char* host = NULL;
  AV r = AV_UNIT;
  /* CURLUPART_URL 0, SCHEME 1, HOST 5. */
  /* CURLU_NON_SUPPORT_SCHEME only: no scheme guessing, so `mailto:a@b` is mailto, not host `b`. */
  if (!u || g_curl.url_set(u, 0, url, 1u << 3) != 0 || g_curl.url_get(u, 1, &scheme, 0) != 0) {
    if (g_net_nhosts >= 0) r = http_network_error("invalid URL");
  } else if (strcmp(scheme, "http") != 0 && strcmp(scheme, "https") != 0) {
    r = http_network_error("only http and https URLs can be fetched");
  } else if (g_curl.url_get(u, 5, &host, 0) != 0) {
    if (g_net_nhosts >= 0) r = http_network_error("invalid URL");
  } else if (!net_host_allowed(host)) {
    r = http_denied(host);
  }
  if (scheme) g_curl.free_(scheme);
  if (host) g_curl.free_(host);
  if (u) g_curl.url_cleanup(u);
  return r;
}
/* Redirects are followed here, one hop at a time, so every hop's host is checked. */
static AV http_request(const char* method, AV url, AV body) {
  if (!curl_load()) return http_network_error("HTTP is unavailable: libcurl was not found on this system");
  int post = strcmp(method, "POST") == 0;
  size_t ulen = (size_t)STR(url)->len;
  char* cur = xmalloc(ulen + 1);
  memcpy(cur, STR(url)->d, ulen + 1);
  AV result;
  for (int hop = 0;; hop++) {
    result = net_check(cur);
    if (result.k != K_UNIT) break;
    if (hop > 10) { result = http_network_error("too many redirects"); break; }
    void* c = g_curl.init();
    if (!c) { result = http_network_error("could not start an HTTP request"); break; }
    SB b = {0};
    g_curl.setopt(c, 10002 /* URL */, cur);
    g_curl.setopt(c, 20011 /* WRITEFUNCTION */, curl_write_cb);
    g_curl.setopt(c, 10001 /* WRITEDATA */, &b);
    g_curl.setopt(c, 52 /* FOLLOWLOCATION */, 0L);
    g_curl.setopt(c, 181 /* PROTOCOLS */, 3L /* HTTP | HTTPS */);
    g_curl.setopt(c, 13 /* TIMEOUT */, 30L);
    g_curl.setopt(c, 10018 /* USERAGENT */, "aiol/0.1");
    if (post) {
      g_curl.setopt(c, 60 /* POSTFIELDSIZE */, (long)STR(body)->len);
      g_curl.setopt(c, 10015 /* POSTFIELDS */, STR(body)->d);
    }
    int rc = g_curl.perform(c);
    if (rc != 0) {
      free(b.d);
      result = rc == 28 ? http_timeout() : http_network_error(g_curl.strerror_ ? g_curl.strerror_(rc) : "request failed");
      g_curl.cleanup(c);
      break;
    }
    long status = 0;
    char* loc = NULL;
    g_curl.getinfo(c, 0x200002 /* RESPONSE_CODE */, &status);
    g_curl.getinfo(c, 0x10001F /* REDIRECT_URL */, &loc);
    if ((status == 301 || status == 302 || status == 303 || status == 307 || status == 308) && loc && *loc) {
      size_t n = strlen(loc);
      free(cur);
      cur = xmalloc(n + 1);
      memcpy(cur, loc, n + 1);
      free(b.d);
      g_curl.cleanup(c);
      /* As browsers and curl do: 303, and 301/302 after a POST, continue as a GET. */
      if (status == 303 || status == 301 || status == 302) post = 0;
      continue;
    }
    result = http_response(status, &b);
    g_curl.cleanup(c);
    break;
  }
  free(cur);
  return result;
}
#endif

static AV net_request(const char* method, AV url, AV body) {
  if (g_net_depth > 0) {
    AV p = g_net[g_net_depth - 1];
    if (p.k == K_REC && REC(p)->adt == ADT_NET) {
      SB b = {0};
      sb_add(&b, STR(REC(p)->f[1])->d, STR(REC(p)->f[1])->len);
      return http_response(REC(p)->f[0].u.i, &b);
    }
  }
  return http_request(method, url, body);
}
static AV rt_std_http_get(AV url) { return net_request("GET", url, AV_UNIT); }
static AV rt_std_http_post(AV url, AV body) { return net_request("POST", url, body); }

/* ---------------------------------------------------------------- HTTP server (`serve`)
 * One request at a time: `next` accepts a connection and reads one request, `reply` answers it
 * and closes the connection. Servers listen on 127.0.0.1 only. */
#ifdef _WIN32
typedef SOCKET asock;
#define ASOCK_BAD INVALID_SOCKET
#define asock_close closesocket
#define ASHUT_WR SD_SEND
#else
typedef int asock;
#define ASOCK_BAD (-1)
#define asock_close close
#define ASHUT_WR SHUT_WR
#endif
#ifndef MSG_NOSIGNAL
#define MSG_NOSIGNAL 0
#endif
#define SRV_MAX_HEAD (64 * 1024)
#define SRV_MAX_BODY (16 * 1024 * 1024)
typedef struct ASrv { asock fd; int port; asock pending; int head; } ASrv;
static ASrv* g_srv;
static int64_t g_nsrv;

static const char* srv_reason(int s) {
  switch (s) {
    case 200: return "OK"; case 201: return "Created"; case 202: return "Accepted"; case 204: return "No Content";
    case 301: return "Moved Permanently"; case 302: return "Found"; case 303: return "See Other"; case 304: return "Not Modified";
    case 307: return "Temporary Redirect"; case 308: return "Permanent Redirect";
    case 400: return "Bad Request"; case 401: return "Unauthorized"; case 403: return "Forbidden"; case 404: return "Not Found";
    case 405: return "Method Not Allowed"; case 406: return "Not Acceptable"; case 409: return "Conflict"; case 410: return "Gone";
    case 411: return "Length Required"; case 412: return "Precondition Failed"; case 413: return "Content Too Large";
    case 415: return "Unsupported Media Type"; case 422: return "Unprocessable Content"; case 429: return "Too Many Requests";
    case 431: return "Request Header Fields Too Large";
    case 500: return "Internal Server Error"; case 501: return "Not Implemented"; case 503: return "Service Unavailable";
    default: return "Status";
  }
}
static int srv_send_all(asock c, const char* d, size_t n) {
  while (n > 0) {
    int k = (int)send(c, d, (int)(n > 1 << 30 ? 1 << 30 : n), MSG_NOSIGNAL);
    if (k <= 0) return 0;
    d += k;
    n -= (size_t)k;
  }
  return 1;
}
static void srv_finish(asock c) {
  shutdown(c, ASHUT_WR);
  asock_close(c);
}
/* A short plain-text answer from the runtime itself (bad requests, a missing reply). */
static void srv_plain(asock c, int status, const char* body) {
  char h[256];
  int n = snprintf(h, sizeof h, "HTTP/1.1 %d %s\r\ncontent-type: text/plain; charset=utf-8\r\ncontent-length: %d\r\nconnection: close\r\n\r\n", status, srv_reason(status), (int)strlen(body));
  if (srv_send_all(c, h, (size_t)n)) srv_send_all(c, body, strlen(body));
  srv_finish(c);
}
/* Text from the network: invalid UTF-8 becomes U+FFFD. */
static AV srv_text(const char* s, int64_t n) {
  SB b = {0};
  sb_add(&b, s, n);
  return sb_done_text(&b);
}
static int srv_hex(char c) {
  if (c >= '0' && c <= '9') return c - '0';
  if (c >= 'a' && c <= 'f') return c - 'a' + 10;
  if (c >= 'A' && c <= 'F') return c - 'A' + 10;
  return -1;
}
/* `a+b%20c` → `a b c`; a bad `%` escape stays as it is. */
static AV srv_decode(const char* s, int64_t n) {
  SB b = {0};
  for (int64_t i = 0; i < n; i++) {
    if (s[i] == '+') sb_putc(&b, ' ');
    else if (s[i] == '%' && i + 2 < n && srv_hex(s[i + 1]) >= 0 && srv_hex(s[i + 2]) >= 0) {
      sb_putc(&b, (char)(srv_hex(s[i + 1]) * 16 + srv_hex(s[i + 2])));
      i += 2;
    } else sb_putc(&b, s[i]);
  }
  return sb_done_text(&b);
}
static int srv_ieq(const char* a, const char* b) {
  for (; *a && *b; a++, b++) if (tolower((unsigned char)*a) != tolower((unsigned char)*b)) return 0;
  return *a == *b;
}
/* Read one request from `c`. 0 = `*out` is the request; an HTTP status = answer that and drop
 * the connection; -1 = the client went away. */
static int srv_read(asock c, AV* out, int* is_head) {
  SB b = {0};
  int64_t end = -1;
  char buf[8192];
  while (end < 0) {
    int k = (int)recv(c, buf, sizeof buf, 0);
    if (k <= 0) { free(b.d); return -1; }
    sb_add(&b, buf, k);
    for (int64_t i = b.len - k < 3 ? 0 : b.len - k - 3; i + 3 < b.len; i++) {
      if (memcmp(b.d + i, "\r\n\r\n", 4) == 0) { end = i; break; }
    }
    if (end < 0 && b.len > SRV_MAX_HEAD) { free(b.d); return 431; }
  }
  /* Request line: METHOD SP TARGET SP HTTP/1.x */
  char* line_end = memchr(b.d, '\r', (size_t)end + 1);
  int64_t ll = line_end ? line_end - b.d : end;
  char* sp1 = memchr(b.d, ' ', (size_t)ll);
  char* sp2 = sp1 ? memchr(sp1 + 1, ' ', (size_t)(ll - (sp1 + 1 - b.d))) : NULL;
  if (!sp1 || !sp2 || sp1 == b.d || sp2 == sp1 + 1 || strncmp(sp2 + 1, "HTTP/1.", 7) != 0) { free(b.d); return 400; }
  AV method = srv_text(b.d, sp1 - b.d);
  const char* target = sp1 + 1;
  int64_t tn = sp2 - target;
  const char* q = memchr(target, '?', (size_t)tn);
  AV path = srv_text(target, q ? q - target : tn);
  AV query = aiol_map_new(0);
  if (q) {
    const char* p = q + 1;
    const char* qend = target + tn;
    while (p < qend) {
      const char* amp = memchr(p, '&', (size_t)(qend - p));
      const char* pe = amp ? amp : qend;
      if (pe > p) {
        const char* eq = memchr(p, '=', (size_t)(pe - p));
        AV k = srv_decode(p, (eq ? eq : pe) - p);
        AV v = eq ? srv_decode(eq + 1, pe - eq - 1) : aiol_cstr("");
        map_put(MAP(query), k, v);
        aiol_release(k);
        aiol_release(v);
      }
      p = pe + 1;
    }
  }
  /* Headers: lower-case names, values without surrounding spaces; a repeated name is joined with ", ". */
  AV headers = aiol_map_new(0);
  int64_t clen = 0;
  int chunked = 0, expect100 = 0;
  int64_t pos = ll + 2;
  while (pos < end) {
    char* e = memchr(b.d + pos, '\r', (size_t)(end - pos + 1));
    int64_t le = e ? e - b.d : end;
    char* colon = memchr(b.d + pos, ':', (size_t)(le - pos));
    if (!colon || colon == b.d + pos) { aiol_release(method); aiol_release(path); aiol_release(query); aiol_release(headers); free(b.d); return 400; }
    SB nb = {0};
    for (char* x = b.d + pos; x < colon; x++) sb_putc(&nb, (char)tolower((unsigned char)*x));
    const char* vs = colon + 1;
    const char* ve = b.d + le;
    while (vs < ve && (*vs == ' ' || *vs == '\t')) vs++;
    while (ve > vs && (ve[-1] == ' ' || ve[-1] == '\t')) ve--;
    AV name = sb_done(&nb);
    AV val = srv_text(vs, ve - vs);
    int64_t at = map_find(MAP(headers), name);
    if (at >= 0) {
      SB jb = {0};
      sb_add(&jb, STR(MAP(headers)->vals[at])->d, STR(MAP(headers)->vals[at])->len);
      sb_puts(&jb, ", ");
      sb_add(&jb, STR(val)->d, STR(val)->len);
      aiol_release(val);
      val = sb_done(&jb);
    }
    if (strcmp(STR(name)->d, "content-length") == 0) {
      clen = 0;
      if (STR(val)->len == 0 || STR(val)->len > 12) clen = -1;
      for (int64_t i = 0; clen >= 0 && i < STR(val)->len; i++) {
        char d = STR(val)->d[i];
        if (d < '0' || d > '9') clen = -1;
        else clen = clen * 10 + (d - '0');
      }
    }
    if (strcmp(STR(name)->d, "transfer-encoding") == 0) chunked = 1;
    if (strcmp(STR(name)->d, "expect") == 0 && srv_ieq(STR(val)->d, "100-continue")) expect100 = 1;
    map_put(MAP(headers), name, val);
    aiol_release(name);
    aiol_release(val);
    pos = le + 2;
  }
  int bad = chunked ? 411 : clen < 0 ? 400 : clen > SRV_MAX_BODY ? 413 : 0;
  if (bad) { aiol_release(method); aiol_release(path); aiol_release(query); aiol_release(headers); free(b.d); return bad; }
  /* The body: what came with the head, then the rest. */
  SB body = {0};
  int64_t have = b.len - (end + 4);
  if (have > clen) have = clen;
  sb_add(&body, b.d + end + 4, have);
  free(b.d);
  if (body.len < clen && expect100) srv_send_all(c, "HTTP/1.1 100 Continue\r\n\r\n", 25);
  while (body.len < clen) {
    int64_t want = clen - body.len;
    int k = (int)recv(c, buf, (int)(want < (int64_t)sizeof buf ? want : (int64_t)sizeof buf), 0);
    if (k <= 0) { free(body.d); aiol_release(method); aiol_release(path); aiol_release(query); aiol_release(headers); return -1; }
    sb_add(&body, buf, k);
  }
  *is_head = strcmp(STR(method)->d, "HEAD") == 0;
  AV raw = aiol_bytes_new(body.d ? body.d : "", body.len);
  AV fs[6] = {method, path, query, headers, sb_done_text(&body), raw};
  *out = std_rec("std.http.Request", NULL, 6, fs);
  return 0;
}

static AV rt_std_http_listen(AV port) {
  int64_t p = port.u.i;
  if (p < 0 || p > 65535) return http_network_error("the port must be from 0 to 65535");
#ifdef _WIN32
  static int wsa_ready;
  if (!wsa_ready) {
    WSADATA wd;
    if (WSAStartup(MAKEWORD(2, 2), &wd) != 0) return http_network_error("could not start networking");
    wsa_ready = 1;
  }
#endif
  asock fd = socket(AF_INET, SOCK_STREAM, 0);
  if (fd == ASOCK_BAD) return http_network_error("could not open a socket");
  int one = 1;
#ifdef _WIN32
  setsockopt(fd, SOL_SOCKET, SO_EXCLUSIVEADDRUSE, (const char*)&one, sizeof one);
#else
  setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, (const char*)&one, sizeof one);
#endif
  struct sockaddr_in a;
  memset(&a, 0, sizeof a);
  a.sin_family = AF_INET;
  a.sin_port = htons((uint16_t)p);
  a.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
  if (bind(fd, (struct sockaddr*)&a, sizeof a) != 0 || listen(fd, 64) != 0) {
    asock_close(fd);
    char m[96];
    snprintf(m, sizeof m, "cannot listen on port %lld (in use?)", (long long)p);
    return http_network_error(m);
  }
  socklen_t alen = sizeof a;
  getsockname(fd, (struct sockaddr*)&a, &alen);
  g_srv = realloc(g_srv, sizeof(ASrv) * (size_t)(g_nsrv + 1));
  g_srv[g_nsrv] = (ASrv){fd, ntohs(a.sin_port), ASOCK_BAD, 0};
  return ok_owned(AV_INT(g_nsrv++));
}
static AV rt_std_http_Server_port(AV srv) { return AV_INT(g_srv[srv.u.i].port); }
static AV rt_std_http_Server_next(AV srv) {
  ASrv* s = &g_srv[srv.u.i];
  if (s->pending != ASOCK_BAD) {
    srv_plain(s->pending, 500, "the server did not reply\n");
    s->pending = ASOCK_BAD;
  }
  fflush(stdout);
  fflush(stderr);
  for (;;) {
    asock c = accept(s->fd, NULL, NULL);
    if (c == ASOCK_BAD) continue;
    /* A client that stops sending is dropped after 10 seconds. */
#ifdef _WIN32
    DWORD ms = 10000;
    setsockopt(c, SOL_SOCKET, SO_RCVTIMEO, (const char*)&ms, sizeof ms);
#else
    struct timeval tv = {10, 0};
    setsockopt(c, SOL_SOCKET, SO_RCVTIMEO, (const char*)&tv, sizeof tv);
#endif
    AV req;
    int head = 0;
    int st = srv_read(c, &req, &head);
    if (st == 0) {
      s->pending = c;
      s->head = head;
      return req;
    }
    if (st > 0) srv_plain(c, st, srv_reason(st));
    else asock_close(c);
  }
}
/* A header name is an HTTP token; a value has no line break or NUL. */
static int srv_header_ok(AV name, AV val) {
  if (name.k != K_STR || val.k != K_STR || STR(name)->len == 0) return 0;
  for (int64_t i = 0; i < STR(name)->len; i++) {
    unsigned char ch = (unsigned char)STR(name)->d[i];
    if (!(isalnum(ch) || strchr("!#$%&'*+-.^_`|~", ch))) return 0;
  }
  for (int64_t i = 0; i < STR(val)->len; i++) {
    unsigned char ch = (unsigned char)STR(val)->d[i];
    if (ch == '\r' || ch == '\n' || ch == 0) return 0;
  }
  return 1;
}
static AV rt_std_http_Server_reply(AV srv, AV reply) {
  ASrv* s = &g_srv[srv.u.i];
  if (s->pending == ASOCK_BAD) aiol_panic("`reply` without a request: call `server.next()` first");
  asock c = s->pending;
  s->pending = ASOCK_BAD;
  ARec* r = REC(reply);
  /* Reply { status, body, body_bytes, headers } */
  int64_t status = r->f[0].u.i;
  int raw = r->f[2].k == K_BYTES;
  AV body = raw ? r->f[2] : r->f[1];
  AMap* hs = MAP(r->f[3]);
  for (int64_t i = 0; i < hs->len; i++) {
    if (!srv_header_ok(hs->keys[i], hs->vals[i])) {
      fflush(stdout);
      fprintf(stderr, "error: the reply header `%s` has a character that is not allowed; answered 500 instead\n", hs->keys[i].k == K_STR ? STR(hs->keys[i])->d : "?");
      srv_plain(c, 500, "the server's reply was not valid\n");
      return AV_UNIT;
    }
  }
  if (status < 100 || status > 599) {
    fflush(stdout);
    fprintf(stderr, "error: reply status %lld is not 100 to 599; answered 500 instead\n", (long long)status);
    srv_plain(c, 500, "the server's reply was not valid\n");
    return AV_UNIT;
  }
  int no_body = status == 204 || status == 304 || status < 200;
  SB h = {0};
  char t[160];
  snprintf(t, sizeof t, "HTTP/1.1 %d %s\r\n", (int)status, srv_reason((int)status));
  sb_puts(&h, t);
  int has_type = 0;
  for (int64_t i = 0; i < hs->len; i++) {
    const char* n = STR(hs->keys[i])->d;
    if (srv_ieq(n, "content-length") || srv_ieq(n, "connection") || srv_ieq(n, "transfer-encoding")) continue;
    if (srv_ieq(n, "content-type")) has_type = 1;
    sb_add(&h, n, STR(hs->keys[i])->len);
    sb_puts(&h, ": ");
    sb_add(&h, STR(hs->vals[i])->d, STR(hs->vals[i])->len);
    sb_puts(&h, "\r\n");
  }
  if (!has_type && !no_body) sb_puts(&h, raw ? "content-type: application/octet-stream\r\n" : "content-type: text/plain; charset=utf-8\r\n");
  if (!no_body) {
    snprintf(t, sizeof t, "content-length: %lld\r\n", (long long)STR(body)->len);
    sb_puts(&h, t);
  }
  sb_puts(&h, "connection: close\r\n\r\n");
  if (srv_send_all(c, h.d, (size_t)h.len) && !no_body && !s->head) srv_send_all(c, STR(body)->d, (size_t)STR(body)->len);
  free(h.d);
  srv_finish(c);
  return AV_UNIT;
}

/* ---------------------------------------------------------------- program entry */
static void aiol_init(int argc, char** argv, const ATd* tds, const AAdt* adts, int nadts) {
  g_argc = argc;
  g_argv = argv;
  g_tds = tds;
  g_adts = adts;
  g_nadts = nadts;
#ifdef _WIN32
  SetConsoleOutputCP(CP_UTF8);
  SetConsoleCP(CP_UTF8);
#endif
}
static int aiol_finish_main(AV r, int is_result) {
  if (is_result && r.k == K_REC && REC(r)->tag != 0) {
    AV s = aiol_show(REC(r)->f[0], -1);
    fflush(stdout);
    fprintf(stderr, "error: %s\n", STR(s)->d);
    return 1;
  }
  fflush(stdout);
  return 0;
}

/* ---------------------------------------------------------------- the program's stack
 * The program runs on a thread with a 1 GiB stack. It is reserved, not committed, so deep
 * recursion (a parser on 100 000 nested parentheses) works, and running past it is a panic
 * with a message instead of a bare segfault. */
#define AIOL_STACK ((size_t)1 << 30)
#define AIOL_GUARD ((size_t)1 << 20)
typedef int (*AMain)(void);
typedef struct AMainCall { AMain f; int r; } AMainCall;
#ifdef _WIN32
static DWORD WINAPI aiol_main_thread(LPVOID p) {
  AMainCall* c = p;
  c->r = c->f();
  return 0;
}
static int aiol_run_main(AMain f) {
  AMainCall c = {f, 0};
  HANDLE h = CreateThread(NULL, AIOL_STACK, aiol_main_thread, &c, STACK_SIZE_PARAM_IS_A_RESERVATION, NULL);
  if (!h) return f();
  WaitForSingleObject(h, INFINITE);
  CloseHandle(h);
  return c.r;
}
#else
static char* g_guard;
static void aiol_on_fault(int sig, siginfo_t* si, void* uc) {
  (void)uc;
  char* a = (char*)si->si_addr;
  if (g_guard && a >= g_guard && a < g_guard + AIOL_GUARD) {
    static const char m[] = "panic: stack overflow: the recursion is too deep\n";
    if (write(2, m, sizeof m - 1) < 0) _exit(101);
    _exit(101);
  }
  signal(sig, SIG_DFL); /* any other fault crashes as before */
}
static void* aiol_main_thread(void* p) {
  AMainCall* c = p;
  static char alt[1 << 16];
  stack_t ss;
  memset(&ss, 0, sizeof ss);
  ss.ss_sp = alt;
  ss.ss_size = sizeof alt;
  sigaltstack(&ss, NULL);
  struct sigaction sa;
  memset(&sa, 0, sizeof sa);
  sa.sa_sigaction = aiol_on_fault;
  sa.sa_flags = SA_SIGINFO | SA_ONSTACK;
  sigemptyset(&sa.sa_mask);
  sigaction(SIGSEGV, &sa, NULL);
  sigaction(SIGBUS, &sa, NULL);
  c->r = c->f();
  return NULL;
}
static int aiol_run_main(AMain f) {
  AMainCall c = {f, 0};
  char* m = mmap(NULL, AIOL_STACK, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON | MAP_NORESERVE, -1, 0);
  if (m == MAP_FAILED) return f();
  mprotect(m, AIOL_GUARD, PROT_NONE);
  pthread_attr_t at;
  pthread_t t;
  pthread_attr_init(&at);
  if (pthread_attr_setstack(&at, m + AIOL_GUARD, AIOL_STACK - AIOL_GUARD) != 0 || pthread_create(&t, &at, aiol_main_thread, &c) != 0) {
    munmap(m, AIOL_STACK);
    return f();
  }
  g_guard = m;
  pthread_join(t, NULL);
  return c.r;
}
#endif

/* ---------------------------------------------------------------- tests */
typedef AV (*ATestFn)(AV* args);
typedef struct ATest { const char* module; const char* name; ATestFn fn; int nparams; const int* params; } ATest;

static uint32_t g_tseed = 0x2545f491;
static double trnd(void) {
  g_tseed ^= g_tseed << 13;
  g_tseed ^= g_tseed >> 17;
  g_tseed ^= g_tseed << 5;
  return (double)g_tseed / 4294967296.0;
}
static int64_t trint(int64_t lo, int64_t hi) { return lo + (int64_t)floor(trnd() * (double)(hi - lo + 1)); }
static AV gen(int td, int size) {
  const ATd* d = &g_tds[td];
  switch (d->k) {
    case TD_INT: { double r = trnd(); return AV_INT(r < 0.1 ? 0 : r < 0.2 ? trint(-1, 1) : trint(-size * 10, size * 10)); }
    case TD_FLOAT: return AV_FLOAT(trnd() < 0.1 ? 0 : (trnd() - 0.5) * size * 20);
    case TD_BOOL: return AV_BOOL(trnd() < 0.5);
    case TD_STR: {
      static const char* cs[] = {"a", "b", "c", "x", "y", "z", " ", "A", "Z", "0", "9", "_", "-", "가", "나", "é"};
      int64_t n = trint(0, size);
      SB b = {0};
      for (int64_t i = 0; i < n; i++) sb_puts(&b, cs[trint(0, 15)]);
      return sb_done(&b);
    }
    case TD_BYTES: {
      int64_t n = trint(0, size);
      SB b = {0};
      for (int64_t i = 0; i < n; i++) sb_putc(&b, (char)trint(0, 255));
      return sb_done_bytes(&b);
    }
    case TD_OPT: return trnd() < 0.25 ? AV_NONE : gen(d->a, size);
    case TD_LIST: case TD_SET: {
      int64_t n = trint(0, size < 8 ? size : 8);
      AV l = d->k == TD_LIST ? aiol_list_new(n) : aiol_map_new(1);
      for (int64_t i = 0; i < n; i++) {
        AV e = gen(d->a, size >> 1);
        if (d->k == TD_LIST) list_push_owned(l, e);
        else { map_put(MAP(l), e, AV_UNIT); aiol_release(e); }
      }
      return l;
    }
    case TD_MAP: {
      int64_t n = trint(0, size < 6 ? size : 6);
      AV m = aiol_map_new(0);
      for (int64_t i = 0; i < n; i++) {
        AV k = gen(d->a, size >> 1), v = gen(d->b, size >> 1);
        map_put(MAP(m), k, v);
        aiol_release(k);
        aiol_release(v);
      }
      return m;
    }
    case TD_TUPLE: case TD_RECORD: {
      AV fs[32];
      int n = d->n < 32 ? d->n : 32;
      for (int i = 0; i < n; i++) fs[i] = gen(d->ts[i], d->k == TD_TUPLE ? size : size >> 1);
      AV r = aiol_rec(d->k == TD_TUPLE ? ADT_TUPLE : d->adt, 0, n, fs);
      for (int i = 0; i < n; i++) aiol_release(fs[i]);
      return r;
    }
    case TD_RESULT: return trnd() < 0.5 ? ok_owned(gen(d->a, size)) : err_owned(gen(d->b, size));
    case TD_ENUM: {
      const AAdt* a = &g_adts[d->adt];
      int vi = (int)trint(0, a->nvars - 1), off = 0;
      for (int i = 0; i < vi; i++) off += a->vars[i].n;
      AV fs[32];
      int n = a->vars[vi].n < 32 ? a->vars[vi].n : 32;
      for (int i = 0; i < n; i++) fs[i] = gen(d->ts[off + i], size >> 1);
      AV r = aiol_rec(d->adt, vi, n, fs);
      for (int i = 0; i < n; i++) aiol_release(fs[i]);
      return r;
    }
    case TD_UNIT: return AV_UNIT;
    default: return AV_NONE;
  }
}
static void json_print_str(SB* b, const char* s) { json_str_into(b, s, (int64_t)strlen(s)); }
static int aiol_run_tests(const ATest* tests, int n) {
  const char* filter = getenv("AIOL_TEST_FILTER");
  int json = getenv("AIOL_TEST_JSON") != NULL && getenv("AIOL_TEST_JSON")[0] != 0;
  int passed = 0, failed = 0;
  SB js = {0};
  SB txt = {0};
  sb_puts(&js, "\"tests\":[");
  int first = 1;
  for (int t = 0; t < n; t++) {
    const ATest* tc = &tests[t];
    if (filter && filter[0] && !strstr(tc->name, filter) && !strstr(tc->module, filter)) continue;
    int64_t start = rt_std_time_now_ms().u.i;
    int runs = tc->nparams ? 100 : 1;
    int fail = 0;
    AV inputs = AV_UNIT;
    for (int i = 0; i < runs && !fail; i++) {
      AV args[16];
      int np = tc->nparams < 16 ? tc->nparams : 16;
      for (int j = 0; j < np; j++) args[j] = gen(tc->params[j], 2 + (i % 20));
      jmp_buf jb;
      g_test_jmp = &jb;
      free(g_fail_msg);
      g_fail_msg = NULL;
      g_fail_parts = AV_UNIT;
      if (setjmp(jb) == 0) {
        AV r = tc->fn(args);
        if (r.k != K_UNIT) {
          AV s = show_nested(r);
          const char* pre = "test returned early: ";
          g_fail_msg = xmalloc(strlen(pre) + (size_t)STR(s)->len + 1);
          strcpy(g_fail_msg, pre);
          strcat(g_fail_msg, STR(s)->d);
          aiol_release(s);
          fail = 1;
        }
      } else {
        fail = 1;
      }
      g_test_jmp = NULL;
      while (g_net_depth > 0) aiol_pop_net();
      if (fail && np) {
        inputs = aiol_list_new(np);
        for (int j = 0; j < np; j++) list_push_owned(inputs, show_nested(args[j]));
      }
      for (int j = 0; j < np; j++) aiol_release(args[j]);
    }
    int64_t ms = rt_std_time_now_ms().u.i - start;
    if (fail) failed++; else passed++;
    /* text */
    sb_puts(&txt, fail ? "FAIL " : "PASS ");
    sb_puts(&txt, tc->module);
    sb_puts(&txt, ": ");
    sb_puts(&txt, tc->name);
    sb_putc(&txt, '\n');
    /* json */
    if (!first) sb_putc(&js, ',');
    first = 0;
    char num[64];
    sb_puts(&js, "{\"module\":");
    json_print_str(&js, tc->module);
    sb_puts(&js, ",\"name\":");
    json_print_str(&js, tc->name);
    snprintf(num, sizeof num, ",\"ok\":%s,\"ms\":%lld,\"error\":", fail ? "false" : "true", (long long)ms);
    sb_puts(&js, num);
    if (!fail) sb_puts(&js, "null");
    else {
      sb_puts(&txt, "     ");
      sb_puts(&txt, g_fail_msg ? g_fail_msg : "failed");
      sb_putc(&txt, '\n');
      sb_puts(&js, "{\"message\":");
      json_print_str(&js, g_fail_msg ? g_fail_msg : "failed");
      if (g_fail_parts.k == K_LIST) {
        sb_puts(&js, ",\"values\":[");
        for (int64_t i = 0; i < LEN(g_fail_parts); i++) {
          ARec* pr = REC(AT(g_fail_parts, i));
          if (i) sb_putc(&js, ',');
          sb_putc(&js, '[');
          json_print_str(&js, STR(pr->f[0])->d);
          sb_putc(&js, ',');
          json_print_str(&js, STR(pr->f[1])->d);
          sb_putc(&js, ']');
          sb_puts(&txt, "       ");
          sb_puts(&txt, STR(pr->f[0])->d);
          sb_puts(&txt, " = ");
          sb_puts(&txt, STR(pr->f[1])->d);
          sb_putc(&txt, '\n');
        }
        sb_putc(&js, ']');
      }
      if (inputs.k == K_LIST) {
        sb_puts(&js, ",\"inputs\":[");
        sb_puts(&txt, "       inputs: ");
        for (int64_t i = 0; i < LEN(inputs); i++) {
          if (i) { sb_putc(&js, ','); sb_puts(&txt, ", "); }
          json_print_str(&js, STR(AT(inputs, i))->d);
          sb_puts(&txt, STR(AT(inputs, i))->d);
        }
        sb_putc(&js, ']');
        sb_putc(&txt, '\n');
      }
      sb_putc(&js, '}');
    }
    sb_putc(&js, '}');
    aiol_release(inputs);
    aiol_release(g_fail_parts);
    g_fail_parts = AV_UNIT;
  }
  sb_putc(&js, ']');
  if (json) {
    printf("{\"passed\":%d,\"failed\":%d,", passed, failed);
    fwrite(js.d, 1, (size_t)js.len, stdout);
    printf("}\n");
  } else {
    if (txt.len) fwrite(txt.d, 1, (size_t)txt.len, stdout);
    printf("\n%d passed, %d failed\n", passed, failed);
  }
  free(js.d);
  free(txt.d);
  free(g_fail_msg);
  g_fail_msg = NULL;
  fflush(stdout);
  return failed ? 1 : 0;
}
