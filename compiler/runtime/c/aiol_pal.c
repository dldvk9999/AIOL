/* AIOL C runtime: platform layer (Linux, macOS, Windows), effects, panics,
 * program entry and the test runner. */
#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <winhttp.h>
#include <direct.h>
#include <io.h>
#include <shellapi.h>
#else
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

static AV rt_std_io_read_all(void) {
  SB b = {0};
  char buf[65536];
  size_t n;
  fflush(stdout);
  while ((n = fread(buf, 1, sizeof buf, stdin)) > 0) {
    for (size_t i = 0; i < n; i++) sb_putc(&b, buf[i]);
  }
  return sb_done_text(&b);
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
static AV rt_std_fs_read_text(AV path) {
  FILE* f = open_file(STR(path)->d, "rb");
  if (!f) return fs_error(errno, path);
  SB b = {0};
  char buf[65536];
  size_t n;
  while ((n = fread(buf, 1, sizeof buf, f)) > 0) sb_add(&b, buf, (int64_t)n);
  fclose(f);
  return ok_owned(sb_done_text(&b));
}
static AV rt_std_fs_write_text(AV path, AV text) {
  FILE* f = open_file(STR(path)->d, "wb");
  if (!f) return fs_error(errno, path);
  fwrite(STR(text)->d, 1, (size_t)STR(text)->len, f);
  fclose(f);
  return aiol_ok(AV_UNIT);
}
static AV rt_std_fs_exists(AV path) {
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
static AV rt_std_fs_is_dir(AV path) { return AV_BOOL(path_is_dir(STR(path)->d)); }
#ifdef _WIN32
static int win_errno(DWORD e) {
  if (e == ERROR_FILE_NOT_FOUND || e == ERROR_PATH_NOT_FOUND || e == ERROR_INVALID_NAME) return ENOENT;
  if (e == ERROR_ACCESS_DENIED || e == ERROR_SHARING_VIOLATION) return EACCES;
  if (e == ERROR_DIR_NOT_EMPTY) return ENOTEMPTY;
  if (e == ERROR_DIRECTORY) return ENOTDIR;
  return EIO;
}
#endif
static AV rt_std_fs_list_dir(AV path) {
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
  const char* p = STR(path)->d;
  int64_t n = STR(path)->len;
  char* buf = xmalloc((size_t)n + 1);
  memcpy(buf, p, (size_t)n + 1);
  for (int64_t i = 1; i <= n; i++) {
    if (i < n && buf[i] != '/' && buf[i] != '\\') continue;
    char c = buf[i];
    buf[i] = 0;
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
  AV r = rt_std_fs_read_text(p);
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
  AV r = rt_std_fs_write_text(p, text);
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
static AV http_response(int64_t status, AV body) {
  AV fs[2] = {AV_INT(status), body};
  return ok_owned(std_rec("std.http.Response", NULL, 2, fs));
}
static AV http_network_error(const char* msg) {
  AV m = aiol_cstr(msg);
  return err_owned(std_rec("std.http.Error", "Network", 1, &m));
}
static AV http_timeout(void) { return err_owned(std_rec("std.http.Error", "Timeout", 0, NULL)); }

#ifdef _WIN32
static AV http_request(const char* method, AV url, AV body) {
  wchar_t* wurl = utf8_to_utf16(STR(url)->d);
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
  if (!WinHttpCrackUrl(wurl, 0, 0, &uc)) { free(wurl); return http_network_error("invalid URL"); }
  free(wurl);
  wchar_t full[8192];
  _snwprintf(full, 8192, L"%ls%ls", path, extra);
  AV result;
  HINTERNET s = WinHttpOpen(L"aiol/0.1", WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_NO_PROXY_NAME, WINHTTP_NO_PROXY_BYPASS, 0);
  HINTERNET c = s ? WinHttpConnect(s, host, uc.nPort, 0) : NULL;
  wchar_t* wm = utf8_to_utf16(method);
  HINTERNET r = c ? WinHttpOpenRequest(c, wm, full, NULL, WINHTTP_NO_REFERER, WINHTTP_DEFAULT_ACCEPT_TYPES, uc.nScheme == INTERNET_SCHEME_HTTPS ? WINHTTP_FLAG_SECURE : 0) : NULL;
  free(wm);
  if (r) WinHttpSetTimeouts(r, 30000, 30000, 30000, 30000);
  const char* data = body.k == K_STR ? STR(body)->d : NULL;
  DWORD dlen = body.k == K_STR ? (DWORD)STR(body)->len : 0;
  if (!r || !WinHttpSendRequest(r, WINHTTP_NO_ADDITIONAL_HEADERS, 0, (LPVOID)data, dlen, dlen, 0) || !WinHttpReceiveResponse(r, NULL)) {
    DWORD e = GetLastError();
    result = e == ERROR_WINHTTP_TIMEOUT ? http_timeout() : http_network_error("request failed");
  } else {
    DWORD status = 0, sz = sizeof status;
    WinHttpQueryHeaders(r, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_HEADER_NAME_BY_INDEX, &status, &sz, WINHTTP_NO_HEADER_INDEX);
    SB b = {0};
    DWORD avail = 0;
    while (WinHttpQueryDataAvailable(r, &avail) && avail > 0) {
      sb_grow(&b, avail);
      DWORD got = 0;
      if (!WinHttpReadData(r, b.d + b.len, avail, &got) || got == 0) break;
      b.len += got;
    }
    result = http_response(status, sb_done_text(&b));
  }
  if (r) WinHttpCloseHandle(r);
  if (c) WinHttpCloseHandle(c);
  if (s) WinHttpCloseHandle(s);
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
static struct { int tried; curl_init_t init; curl_setopt_t setopt; curl_perform_t perform; curl_getinfo_t getinfo; curl_cleanup_t cleanup; curl_strerror_t strerror_; } g_curl;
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
  g_curl.init = (curl_init_t)dlsym(h, "curl_easy_init");
  return g_curl.init && g_curl.setopt && g_curl.perform && g_curl.getinfo && g_curl.cleanup;
}
static size_t curl_write_cb(char* p, size_t sz, size_t n, void* ud) {
  sb_add((SB*)ud, p, (int64_t)(sz * n));
  return sz * n;
}
static AV http_request(const char* method, AV url, AV body) {
  if (!curl_load()) return http_network_error("HTTP is unavailable: libcurl was not found on this system");
  void* c = g_curl.init();
  if (!c) return http_network_error("could not start an HTTP request");
  SB b = {0};
  g_curl.setopt(c, 10002 /* URL */, STR(url)->d);
  g_curl.setopt(c, 20011 /* WRITEFUNCTION */, curl_write_cb);
  g_curl.setopt(c, 10001 /* WRITEDATA */, &b);
  g_curl.setopt(c, 52 /* FOLLOWLOCATION */, 1L);
  g_curl.setopt(c, 13 /* TIMEOUT */, 30L);
  g_curl.setopt(c, 10018 /* USERAGENT */, "aiol/0.1");
  if (strcmp(method, "POST") == 0) {
    g_curl.setopt(c, 60 /* POSTFIELDSIZE */, (long)STR(body)->len);
    g_curl.setopt(c, 10015 /* POSTFIELDS */, STR(body)->d);
  }
  int rc = g_curl.perform(c);
  AV result;
  if (rc != 0) {
    free(b.d);
    result = rc == 28 ? http_timeout() : http_network_error(g_curl.strerror_ ? g_curl.strerror_(rc) : "request failed");
  } else {
    long status = 0;
    g_curl.getinfo(c, 0x200002 /* RESPONSE_CODE */, &status);
    result = http_response(status, sb_done_text(&b));
  }
  g_curl.cleanup(c);
  return result;
}
#endif

static AV net_request(const char* method, AV url, AV body) {
  if (g_net_depth > 0) {
    AV p = g_net[g_net_depth - 1];
    if (p.k == K_REC && REC(p)->adt == ADT_NET) return http_response(REC(p)->f[0].u.i, aiol_rt(REC(p)->f[1]));
  }
  return http_request(method, url, body);
}
static AV rt_std_http_get(AV url) { return net_request("GET", url, AV_UNIT); }
static AV rt_std_http_post(AV url, AV body) { return net_request("POST", url, body); }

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
