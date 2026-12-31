# 05. 로드맵

> 원칙: **가장 빨리 "가설 검증"이 가능한 순서로.**
> AIOL의 핵심 가설은 "AI가 이 언어로 개발하면 기존 언어보다 더 정확하고 빠르다"이다.
> 그래서 UI·모바일보다 **코어 언어 + AI 툴체인 + 검증(AI-bench)**을 먼저 만든다.

---

## 전체 흐름

```mermaid
flowchart LR
  P0["Phase 0<br/>설계"] --> P1["Phase 1<br/>코어 컴파일러<br/>CLI · Web 로직"]
  P1 --> P2["Phase 2<br/>AI 툴체인<br/>+ AI-bench 검증"]
  P2 --> P3["Phase 3<br/>UI<br/>Web · Windows · Linux"]
  P3 --> P4["Phase 4<br/>모바일<br/>Android · iOS"]
  P4 --> P5["Phase 5<br/>성능<br/>Perceus · WASM · 네이티브 UI"]
  P5 --> P6["Phase 6<br/>생태계<br/>레지스트리 · 풀스택"]
```

---

## Phase 0 — 설계 (완료)

| 산출물 | 상태 |
|---|---|
| AI 관점 분석 및 설계 원칙 ([01](01-analysis.md)) | 완료 |
| 언어 사양 초안 ([02](02-language-design.md)) | 완료 |
| 컴파일러 아키텍처 ([03](03-compiler-architecture.md)) | 완료 |
| 플랫폼 타깃 설계 ([04](04-platform-targets.md)) | 완료 |
| 토큰 예산 규칙 ([06](06-token-budget.md)) | 완료 (Phase 2 측정 후 추가) |
| LLM 요약 카드 초안 ([llm-card.md](llm-card.md)) | 완료 |
| 예제 코드 ([examples/](../examples)) | 완료 |

**완료 조건**: 핵심 결정(README의 결정 요약 표) 확정, 미결 사항 Q1~Q7의 Phase 1 범위 결정.

---

## Phase 1 — 코어 컴파일러 MVP

**목표: 같은 `.aiol` 코드가 Linux·Windows 네이티브 바이너리와 웹(JS)에서 동일하게 동작.**

| 영역 | 범위 |
|---|---|
| 문법 | `spec/grammar.ebnf` 확정. lexer, 오류 복구 파서, 무손실 CST, 공식 포매터 |
| 의미 분석 | 이름 해석, 모듈 그래프(순환 검출), 명명 규칙, shadowing 금지 |
| 타입 | 레코드, enum, `T?`, `Result`, 에러 유니온, 제네릭(기본), interface(기본), 완전성 검사 |
| 효과 | 내장 효과 선언·추론·검사, 권한 상한선(`aiol.toml`), 타깃 호환성 검사 |
| 백엔드 | AIR, C 백엔드(단순 RC), JS 백엔드 |
| 런타임 | C 런타임 + PAL(Linux, Windows), JS 런타임(최소) |
| 표준 라이브러리 | `io`, `fs`, `env`, `str`, `list`, `map`, `set`, `json`, `http`(클라이언트), `time`, `rand` |
| 툴 | `aiol new/check/build/run/test/fmt/fix/explain`, `--json` 진단, 자동 수정안 20종 이상 |
| 테스트 | `test` 블록, `expect` power-assert, 효과 교체(`with`) |

### Phase 1 진행 결과 (완료)

| 영역 | 상태 |
|---|---|
| 문법·파서·포매터 | 완료: `spec/grammar.ebnf`, 오류 복구 파서, `aiol fmt`, 골든 테스트 |
| 의미 분석·타입 | 완료: 모듈 그래프, 명명 규칙, shadowing 금지, 양방향 추론, 에러 유니온, 제네릭, interface 기본, 완전성 검사(Maranget) |
| 효과 | 완료: 선언·추론·검사, 권한 상한선(E3002 + `aiol.toml` 자동 수정), 효과 × 타깃 검사(E3104, 호출 경로 표시) |
| 백엔드 | 완료: AIR(ANF), **C 백엔드**(RC + copy-on-write로 값 의미론), **JS 백엔드**(Node·브라우저 공용) |
| 런타임 | 완료: C 런타임 + PAL(Linux·macOS·Windows; HTTP는 libcurl 동적 로드 / WinHTTP), JS 런타임 |
| 표준 라이브러리 | 완료: `core`(Int/Float/Str/List/Map/Set/Opt/Result 메서드), `io`, `env`, `fs`, `json`, `http`, `time`, `rand`, `storage` |
| 툴 | 완료: `aiol new/check/build/run/test/fmt/fix/explain/spec/doctor`, `--json` |
| 테스트 | 완료: `test` 블록, power-assert `expect`, 속성 기반 테스트(100회), `with net = FakeNet...` |
| 크로스 빌드 | 완료: `zig cc`로 Linux에서 Windows `.exe` 빌드 |

검증:
- `compiler/tests/conformance`의 언어 적합성 테스트 29개가 **C 백엔드와 JS 백엔드 양쪽에서 모두 통과** (`cargo test`가 둘 다 실행).
- 같은 프로그램의 출력이 C/JS에서 바이트 단위로 동일. C 쪽은 AddressSanitizer·UBSan·LeakSanitizer 클린.
- `examples/hello`, `examples/weather-cli`: Linux 바이너리, Windows `.exe`(크로스), 웹 빌드 모두 생성·실행.

Phase 1에서 미룬 것: `view`/UI(Phase 3), `scope`/`spawn`/`actor`, `Decimal` 연산(→ Phase 2에서 완료), `Bytes`(→ 12-31 완료), `ensures`, `@target`, `sql`/`RelPath`/`Secret`(→ `RelPath`만 Phase 2에서 완료), 웹 개발 서버 핫 리로드, Android·iOS(Phase 4).

**완료 조건**
- [`examples/weather-cli`](../examples/weather-cli)가 Linux·Windows 바이너리로 빌드되어 실행됨.
- 같은 로직 모듈이 웹 타깃에서 테스트 통과.
- 컴파일러 자체 테스트: 골든 테스트(파서·포매터·진단 출력) + 예제 프로젝트 빌드.

---

## Phase 2 — AI 툴체인 + AI-bench (핵심 가설 검증)

**목표: "AI에게 더 좋은 언어"라는 주장을 숫자로 검증하고, 결과로 언어를 조정한다.**

| 영역 | 범위 |
|---|---|
| MCP 서버 | `check`, `query_symbol`, `find_references`, `context_pack`, `replace_symbol`, `apply_fix`, `run_tests`, `std_search`, `explain_error` |
| 질의·편집 | `aiol query/refs/callers/context/edit`, `aiol std search` |
| LLM 카드 | 에디션 기준 자동 생성 + 카드 내 예제 컴파일 검증 CI |
| LSP | 사람용 IDE 지원(기본 기능) |
| **AI-bench v0** | 아래 참고 |

### AI-bench 설계
- **과제**: 30개 내외. CLI 도구, JSON API 클라이언트, 데이터 변환, 입력 검증, 상태 기계, 간단한 서버 등 (UI 과제는 Phase 3 이후 추가).
- **비교 대상**: 같은 과제를 TypeScript, Python, (선택) Rust로.
- **조건**: 같은 AI 에이전트, 같은 과제 설명. AIOL은 LLM 카드 + MCP 도구 제공, 비교 언어는 일반 개발 환경.
- **측정 지표**

| 지표 | 의미 |
|---|---|
| 1회차 컴파일(또는 실행) 성공률 | 처음 생성한 코드가 바로 도는가 |
| 테스트 통과까지 반복 횟수 | 수정 루프 길이 |
| 입력/출력 토큰 수 | 비용·속도 |
| 숨은 테스트 통과율 | 런타임 버그 (공개 안 된 테스트로 평가) |
| 보안 스캐너 발견 건수 | 인젝션·시크릿 노출 등 |
| 기존 코드 수정 과제 성공률 | 큰 코드베이스에서의 국소 수정 능력 |

**완료 조건**: AI-bench 리포트 발행. 지표가 나쁜 영역은 원인(문법 낯섦, 에러 메시지, 카드 누락 등)을 분석해 **언어/툴을 수정**하고 재측정.

> 이 단계에서 문법이 바뀔 수 있다. 그래서 UI·모바일보다 먼저 한다. 사용자가 많아진 뒤에 문법을 바꾸면 비싸다.

### Phase 2 진행 결과 (툴체인·비교·마찰 수정 반복 중, 새 과제로 측정 대기)

| 영역 | 상태 |
|---|---|
| 심볼 인덱스 | 완료: 새 크레이트 `aiol_query`. 함수·타입·variant·상수·interface의 정의와 참조(호출, 값, 타입 표기, 생성, 패턴)를 전부 찾는다. 경로 일부(`fetch`, `Stack.push`)로 조회 |
| 질의·편집 CLI | 완료: `aiol query/refs/callers/context/edit`, `aiol std search "<자연어>"`. 모두 `--json`. `context`는 토큰 예산 안에서 소스, 쓰는 심볼의 시그니처, 호출자, 관련 테스트를 묶는다. `edit`은 선언 하나를 교체한 뒤 포맷하고 재검사 |
| MCP 서버 | 완료: `aiol mcp`(stdio, 프로토콜 2024-11-05~2025-06-18). 도구 12개: `aiol_check`, `aiol_apply_fix`(진단 id로), `aiol_query`, `aiol_refs`, `aiol_callers`, `aiol_context`, `aiol_edit`, `aiol_test`, `aiol_build`, `aiol_std_search`, `aiol_explain`, `aiol_spec`. 매 호출마다 디스크에서 다시 읽음 |
| LSP | 완료: `aiol lsp`. 진단(편집 중 오버레이), hover, 정의 이동, 참조(지역 변수 포함), 문서 심볼, 포맷, 코드 액션(자동 수정안 → WorkspaceEdit) |
| LLM 카드 | 완료: 표준 라이브러리 절은 `std/*.aiol`에서 자동 생성(`aiol spec std`). `cargo test`가 카드의 모든 코드 블록 파싱, 완전한 프로그램 블록의 타입 검사, 나열된 명령의 존재, 8K 토큰 이하를 검사 |
| 진단 | 진단마다 안정된 id(`CODE@파일:줄:열`). MCP·LSP가 id로 수정안 적용 |
| AI-bench v0 | 하네스·과제·레퍼런스 완료([bench/ai-bench](../bench/ai-bench)). CLI 과제 30개(편집 과제 3개, 어려운 과제 3개, HTTP 클라이언트 1개, HTTP 서버 2개 포함)와 UI 과제 3개, 숨은 케이스 695개(보안 케이스 36개). `pkg-search`는 `run.py`가 케이스마다 띄우는 로컬 가짜 HTTP 서버(`tools/fake_http.py`)와 통신. Python·AIOL 레퍼런스가 전부 통과. 비교 언어: Python, TypeScript, **Rust**(`rustc`, 크레이트 없음). 툴체인 호출 로깅, "첫 시도" 스냅숏 채점, 토큰 집계, **보안 케이스 통과율**, 리포트 생성. 에이전트 작업 공간은 저장소 밖(`--work-dir`), 중첩 세션용 `--clean-env` |
| 도그푸딩 수정 | AIOL 레퍼런스를 직접 짜며 걸린 마찰 26건을 언어·표준 라이브러리·진단·카드에서 수정([DOGFOOD.md](../bench/ai-bench/DOGFOOD.md)). 1차: `while let`, `env.exit`, `io.read_all`, `Float.to_fixed`, `Str.is_ascii_digit/letter`, 미-import 모듈 자동 수정, `{` 오류 폭포 제거 등. 2차: 아래 |
| `Decimal` | 완료: 임의 정밀도 정확 연산(C는 10⁹진 limb, JS는 BigInt). `+ - * / %`, 비교, `round`/`to_fixed`/`parse`, JSON, `List.sum`. `/`는 소수 20자리 반올림. Int 리터럴은 Decimal 자리에 그대로, Float 리터럴은 `1.5d` 자동 수정, Int 섞기는 `.to_decimal()` 자동 수정. Python `decimal`과 무작위 3000건 대조, C/JS 동일. W2002(돈에 Float) 재활성화 |
| 진단 추가 | W2003(옵셔널 보간 → `?? 기본값` 수정안), `let ... else`에 `Result` → `.ok()` 수정안, Rust식 `f()?.g()` → `(f()?).g()` 수정안, 본문에 에러가 있으면 W3001 생략 |
| 검증된 타입 | 설계대로 base 타입으로 읽힘(`Email`을 `Str` 자리에, `Str` 메서드 호출). `fs.RelPath`(경로 탈출 차단, `dir.join(name)?`) 구현. 카드는 실제로 있는 보안 타입만 안내 |
| 표준 라이브러리 | `Str.words`, `pad_start`/`pad_end`, `strip_prefix`/`strip_suffix`, `Str.code_points`/`from_code_point`, `fs.is_dir`/`list_dir`/`create_dir`/`remove` |
| 에이전트 pilot | API 키 없이 대화형 세션의 서브에이전트로 실행(`run.py prepare`/`score`). 1차: AIOL 과제 8개 전부 해결. 로그에서 마찰 11건을 찾아 수정(아래). 2차: 마찰이 많던 4개를 다시 실행해 4개 모두 해결, 3개는 처음 컴파일한 코드가 숨은 케이스를 전부 통과(1차는 같은 4개 중 첫 컴파일 빌드 성공 1개). 남은 1개의 원인 2건도 수정. 과제당 1회라 비교 리포트가 아니라 마찰 찾기용([README](../bench/ai-bench/README.md#pilot-runs)) |
| pilot 반영 | `Some(x)` 표현식 허용, match 갈래에 `return`/`break`/`continue`, `env.exit -> Never`, 테스트용 `panics(\|\| ...)`, Rust식 raw string 진단(E0016), `json.decode`를 JSON 문법대로 엄격하게(두 런타임 동일, `Int`는 정수 리터럴만), `--target all` = 패키지 타깃, `aiol query Decimal`, 중첩 패턴의 이름은 `T?` 전체를 묶음, 줄 첫 `.Variant`는 새 식, 카드 보강([DOGFOOD.md](../bench/ai-bench/DOGFOOD.md) 3차) |
| 축소 비교 | pilot에 안 쓴 과제 8개 × AIOL·Python·TypeScript·Rust × 1회 = 32회(서브에이전트, 같은 프롬프트). 정답률은 동률: 셋이 놓친 건 과제 문구에 없던 `\r\n` 케이스 하나뿐이었다(문구 수정). 첫 시도 빌드는 AIOL 7/8, 나머지 8/8(AIOL은 문자열 속 `{c}`가 보간됨). 비용은 AIOL이 토큰 약 23%, 시간 약 1.5배 더 들었다. 대부분 표준 라이브러리 조회(과제당 약 6회)와 카드 때문([README](../bench/ai-bench/README.md#first-cross-language-comparison-reduced)) |
| 비교 반영 | `aiol --version`, 네이티브에서 잘못된 UTF-8 입력을 Node처럼 U+FFFD로 바꿈(전엔 뒤 글자를 삼키고 두 백엔드가 달랐음), 카드에 `Int` `/`·`%` 반올림, `main` 에러 출력, `slice`는 문자 단위. 문자열 보간을 `${expr}`로 변경(중괄호는 그냥 글자, `"{x}"`에 지역 변수면 W2004로 `${x}` 수정안, 모든 소스·카드·문서 이전)([DOGFOOD.md](../bench/ai-bench/DOGFOOD.md) 4차) |
| 본 비교 | pilot 과제 8개(보안 케이스 11개, 편집 과제 포함) × 4언어 × 3회 = 96회. 정답은 AIOL 24/24, 나머지 21~22/24인데 놓친 건 전부 vending의 탭만 있는 줄 케이스(과제 문구 버그, 수정). 그걸 빼면 4언어 전부 24/24, 보안 케이스 100%. 첫 시도 빌드는 AIOL 22/24(둘 다 Rust 습관 문법), 토큰은 AIOL이 약 27% 더 듦([README](../bench/ai-bench/README.md#full-comparison)) |
| 본 비교 반영 | `let Some(x) = opt else` 허용(= `let x = opt else`), `f<T>(...)`는 에러 하나 + 수정 안내로 복구, 카드에 `-> Never` 헬퍼와 타입 주석으로 decode, vending 문구 수정([DOGFOOD.md](../bench/ai-bench/DOGFOOD.md) 5차) |

**그 뒤(12-11~12-26)**: 5차 재측정, 어려운 과제 3개(`sheet-eval`·`cron-next`·`reg-vm`, 정답은 4언어 전부 100%), 토큰 절감(카드 2단 구조·Rust 대비 표), 언어 설계 1~6단계, DOGFOOD 63~81 수정과 같은 세션 A/B 측정 3번. `sheet-eval`에서 AIOL 토큰은 Python 대비 +55% → +22%. 정답률은 여전히 언어가 안 갈리고, 차이는 비용과 첫 시도 마찰이다. 자세한 숫자는 [README](../bench/ai-bench/README.md).

---

## Phase 3 — UI: Web · Windows · Linux

| 영역 | 범위 |
|---|---|
| 언어 | `view`, `state`, `bind`, `key`, `task`, 라우터, 앱 전역 상태 모델(Q3 결정) |
| 컴파일 | UI IR, 컴파일된 세밀 반응성, DOM 렌더러 |
| 컴포넌트 | 레이아웃(`Column`, `Row`, `Stack`, `Scroll`, `Grid`), 기본 입력 컴포넌트, 테마 토큰 |
| 웹 | 번들러, 개발 서버, 핫 리로드(state 유지) |
| 데스크톱 | WebView2 셸(Windows), WebKitGTK 셸(Linux), capability 브리지 |
| AI 툴 | `aiol ui tree` (레이아웃 텍스트 덤프, 겹침·넘침·대비 경고), UI 스냅샷 테스트 |

**완료 조건**: [`examples/todo`](../examples/todo)가 웹·Windows·Linux에서 동일하게 동작. AI-bench에 UI 과제 추가.

| 단계 | 내용 | 상태 |
|---|---|---|
| 3a | `view`·`state`·파생 `let`·`bind`·`key`·view 안 `fn`, `Row { ... }` 자식 블록, `std.ui` 위젯 8개, 세밀 반응성 JS 런타임(시그널·키 리스트·분기 영역), `view Main` 진입점, `aiol build --target web`, `aiol spec ui`, 진단 E2025~E2027 | 완료 (12-26, todo가 브라우저에서 추가·체크·필터·저장까지 동작) |
| 3b | `task`(의존 값 바뀌면 재실행, 밀려난 실행의 쓰기 버림), `Router(bind route)`(enum 라우트 ↔ `#/detail/5`, 뒤로가기·새로고침), 테마 색(`Color`, `ButtonStyle`, 다크 모드), `Scroll`·`Image`(alt 필수)·`Spinner`·`Divider`, 전역 상태(Q3: view에 두고 `bind`로 내려주기) | 완료 (12-26) |
| 3c | 개발 서버 + 핫 리로드: `aiol run --target web`이 src/를 감시해서 다시 빌드하고, 페이지는 view별 state를 타입 있는 JSON으로 저장했다가 새로고침 후 같은 state에 돌려줌(타입이 바뀐 state만 처음부터). 컴파일 에러는 페이지 위에 띄우고 마지막으로 성공한 빌드 유지 | 완료 (12-26) |
| 3d | 데스크톱 셸: `view Main` 앱을 `aiol build --target linux\|windows`로 빌드하면 웹 빌드를 exe 안에 넣은 작은 C 셸이 나옴. Linux는 GTK3 + WebKitGTK(`aiol://app/`), Windows는 Win32 + WebView2(`https://aiol.localhost/`, SDK 없이 빌드해서 zig로 크로스 빌드). 셸이 `std.storage`를 사용자 데이터 폴더의 파일로 받음(capability 브리지 `window.__aiolHost`). 외부 링크는 브라우저로 | 완료 (12-29, Linux는 Xvfb에서 추가·체크·저장·다시 열기·라우팅 확인. Windows는 빌드와 COM 슬롯 번호 대조까지, 실제 실행은 Windows PC에서) |
| 3e | `aiol ui tree`: 앱의 웹 빌드를 헤드리스 Chrome/Edge 안 지정 크기 프레임에 띄우고(드라이버 없이 `--dump-dom`), 위젯 트리·상태·좌표와 경고(넘침·겹침·WCAG 대비·24px 미만 터치 영역·줄바꿈된 버튼·깨진 이미지·가로 스크롤)를 텍스트로. `--do`로 click/type/submit/wait/back, 앱이 idle(타이머·fetch·DOM 변화 없음)해질 때까지 기다림. `--page`로 아무 웹 페이지나. MCP `aiol_ui_tree`. 스냅샷 테스트 `tests/ui/*.ui` → `.tree`(좌표 없이, 기계마다 같음), `aiol test`에 포함. `aiol new --template ui`. AI-bench UI 과제 `cart`(AIOL vs TypeScript, 27케이스, 보안 1) | 완료 (12-29, 도구가 todo 테마의 대비 부족·작은 체크박스를 바로 찾아서 고침. 두 정답 27/27) |

---

## Phase 4 — 모바일: Android · iOS

| 영역 | 범위 |
|---|---|
| Android | Kotlin WebView 셸, Gradle 프로젝트 생성 → APK/AAB, 서명 키 관리 |
| iOS | Swift WKWebView 셸, Xcode 프로젝트 생성, macOS에서 시뮬레이터 빌드 |
| 공통 | 효과 → 권한 자동 매핑, `device.*` 효과(카메라·위치·알림·마이크), `aiol doctor` |

**완료 조건**: todo 예제가 Android 기기와 iOS 시뮬레이터에서 실행.

---

## Phase 5 — 성능

| 영역 | 범위 |
|---|---|
| 메모리 | Perceus 완성: borrow 추론, reuse 분석, 값 언박싱 |
| 비동기 | 네이티브 코루틴 스케줄러 + 이벤트 루프(epoll/IOCP/kqueue) |
| 웹 | C→WASM 경로, 무거운 모듈의 WASM 분리 |
| UI | 네이티브 위젯 렌더러 (Android → iOS → 데스크톱 순) |
| 백엔드 | LLVM 백엔드 필요성 평가 |

**완료 조건 (목표치)**: CLI 벤치마크에서 Go와 같은 급, 웹 hello world 번들 gzip 10KB 이하, 모바일 앱 콜드 스타트 1초 이내.

---

## Phase 6 — 생태계

- 패키지 레지스트리 (효과 선언·서명 필수, 존재 검증 API)
- `remote fn` 풀스택, `server` 타깃 강화
- 브라우저 플레이그라운드 (컴파일러를 WASM으로 빌드)
- 셀프호스팅(컴파일러를 AIOL로) 검토

---

## 리스크

| # | 리스크 | 확률 | 영향 | 대응 |
|---|---|---|---|---|
| R1 | **학습 데이터 0** → AI가 기존 언어보다 못함 | 높음 | 치명적 | 주류 문법 교집합(P1), LLM 카드, 강한 진단, MCP. **Phase 2에서 측정 후 조정** |
| R2 | 범위 폭발 (5개 플랫폼 × UI) | 높음 | 높음 | C/JS 두 백엔드로 커버, WebView 우선, 단계별 완료 조건 |
| R3 | iOS 빌드 환경 제약 | 확정 | 중간 | Xcode 프로젝트 생성 + CI macOS 러너 |
| R4 | 라이브러리 생태계 부재 | 높음 | 높음 | 표준 라이브러리를 넓게(배터리 포함), C/JS FFI |
| R5 | WebView UI 성능 기대 미달 | 중간 | 중간 | 컴파일된 반응성, Phase 5 네이티브 렌더러 |
| R6 | Perceus·효과 추론 구현 복잡도 | 중간 | 중간 | 단순 RC부터 시작, v1은 내장 효과만 |
| R7 | 문법 변경 비용 | 중간 | 높음 | 에디션 시스템 + `aiol migrate` 자동 마이그레이션 |

---

## 바로 다음 할 일

(2026-12-26 기준)

1. ~~새 과제로 측정~~ (12-26 완료: 10런 전부 100%, AIOL 토큰 +25%·+16%, 마찰 2건 수정. DOGFOOD 11차). 남은 것: `http`에 리다이렉트 안 따라가는 옵션, 그리고 HTTP 과제에서 AIOL이 std 문서를 9~16번 찾아보는 비용 줄이기.
2. ~~과제 확장~~ (12-30 완료: CLI 과제 21개 → 30개. HTTP 서버 2개(`kv-server`·`link-server`, `http.listen`·`serve` 효과 새로 넣음), 12파일 편집 `shop-edit`, 상태 기계·데이터 변환 6개. 케이스 695개(보안 36). 4언어 × 9과제 × 1런: 정답률 같음(에러 출력 위치를 안 쓴 과제 문구 탓 실패 빼면 AIOL 230/230, 나머지 229/230), AIOL 토큰 Python 대비 +35%·TS +32%·Rust +24%. 격차 약 2/5는 `mut self`가 리스트를 매번 복사하던 성능 버그(고침). 마찰 13개 수정, DOGFOOD 16차). 고친 버전으로 AIOL만 다시 측정(12-30: 9런 전부 230/230, 752k→645k, Python 대비 +16%·TS +13%·Rust +7%. 서버 2개는 동률 이하. 남은 격차는 과제당 10~15k로 카드 크기 수준. `Map.remove` 느린 것 하나 더 찾아 고침).
2-1. ~~권한·보안 과제~~ (12-30 완료: `aiol.toml`에 `[capabilities.fs] read`/`write`(폴더)와 `[capabilities.net] hosts` 추가. 두 런타임이 `..`·심볼릭 링크를 운영체제처럼 풀고 비교, 리다이렉트도 한 단계씩 호스트 검사, `http.Error.Denied` 추가. 보안 과제 3개(`static-server` 경로 탈출, `unpack` zip-slip, `link-check` SSRF, 케이스 65개 중 보안 29개)와 하네스 사후 검사(파일 내용·폴더 밖 변경·내부 서버 접근 0회). 4언어 × 3과제 × 2런: 전부 130/130(보안 포함). AIOL 6런 전부 매니페스트로 스스로 가둠. 서버 코드는 AIOL이 제일 짧음(183줄 vs 266~683). 토큰은 Python 대비 +18%·TS +33%·Rust +8%: `static-server`는 동률, 격차는 `unpack`·`link-check`에서 문서가 제한 동작·리다이렉트 규칙을 안 알려줘서 직접 검사한 탓(문서 고침). DOGFOOD 17차). 고친 문서로 AIOL만 다시 측정(12-31: 4런 + Python 대조군 2런 전부 만점, AIOL 토큰 −6%·−3%, 도구 호출 1/5 줄고 `link-check` 코드 232→129줄. 남은 우회 원인 2개(링크 끝 `create_dir`가 밖을 가리켜도 `Ok`, 리다이렉트 `mailto:`를 호스트로 읽음) 고침, DOGFOOD 18차). 그다음 공격 설명을 뺀 버전 3개(`file-server`·`extract`·`url-check`, 목적 한 줄만 남김)로 4언어 측정(12-31: 24런 중 23런 만점, 보안 케이스는 전부 통과. 공격 이름 없이도 모델이 알아서 막아서 정답률로는 언어 차이가 안 남. 토큰은 처음으로 동률(AIOL 534k vs 527~547k). 차이는 직접 짜는 방어 코드 양: AIOL은 6런 전부 매니페스트로 가두고 `url-check` 50~153줄 vs Python·Rust 521~711줄(URL 파서 직접 구현). 실패 1개는 `RelPath.join`이 `.` 거부한 탓, 마찰 3개 고침, DOGFOOD 19차).
2-2. ~~`Bytes`와 바이너리 과제~~ (12-31 완료: 불변 `Bytes` 타입(`b[i]`·`+`·`slice`·`uint_be/le`·`int_be/le`·`from_uint_be/le`), `fs.read_bytes`/`write_bytes`, `io.read_all_bytes`/`write_bytes`, `http.Response.body_bytes`·`Request.body_bytes`·`Reply.body_bytes`(기본 `application/octet-stream`), JSON에선 base64. 카드엔 이름만(필요할 때 `aiol spec std Bytes`). 바이너리 과제 3개(`image-info` 헤더 파싱, `asset-server` 이미지 서빙, `pixel-bmp` BMP 쓰기, 케이스 71개)와 하네스 바이트 비교. 4언어 × 3과제 × 2런: 24런 전부 만점. 토큰은 AIOL +22%(Python 대비): 짧은 CLI 과제에서 `Bytes` 조회 같은 고정비가 큼. 6런 전부 직접 짠 헬퍼(LE 인코더·부호 변환)를 std에 넣고, 이름 인자 뒤 `width` 같은 맨 이름 허용, DOGFOOD 20차). 다음: 고친 버전으로 AIOL만 다시 측정.
3. 알려진 빈틈: `sql"..."`·`Secret<T>` 미구현, `std.fs`에 이름 바꾸기·수정 시각 없음(크기·링크는 `fs.info`), 웹 타깃에 HTTP 서버 없음(의도), 서버 Windows 실행 미확인, 웹 타깃 깊은 재귀(Node 스택 그대로).
4. Phase 3(UI): 3a~3e 완료, `cart` 측정 완료(12-29: AIOL·TypeScript 6런 전부 27/27, 첫 시도도 100%. AIOL 토큰 +8%, 차이는 거의 카드+UI 안내 크기. 코드 줄은 AIOL이 적음. 마찰 4건 수정, DOGFOOD 12차). 모바일로 넓히기 전에(개발 지침 7) UI 과제 2개 추가 측정(12-29: `contacts` 여러 화면·폼, `catalog` 비동기 로딩. 둘 다 정답률 같음, AIOL 토큰 +47%·+28%. 정답 쓰면서 빈틈 5개, 런에서 마찰 6개 수정. DOGFOOD 13차). 고친 버전으로 다시 측정(12-29: 12런 전부 100%, `catalog` 격차 +28%→+15%, `contacts`는 +47% 그대로. 남은 격차는 우회가 아니라 문서 다시 읽기·단위 테스트·check 반복. 마찰 5개 수정, DOGFOOD 14차). 그다음 `Router(on_change:)`·`ui tree` 네트워크 단계(`offline`·`hold`·`online`) 넣고 `contacts`만 다시 측정(12-30: 6런 전부 첫 시도 100%, 격차 +47%→+15%. DOGFOOD 15차). 데스크톱 쪽 남은 것: 앱 아이콘(`[app] icon`), Windows 실기 확인, 설치 파일, 창 앱에 `public/` 넣기.
