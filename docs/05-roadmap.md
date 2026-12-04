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

Phase 1에서 미룬 것: `view`/UI(Phase 3), `scope`/`spawn`/`actor`, `Decimal` 연산(→ Phase 2에서 완료), `Bytes`, `ensures`, `@target`, `sql`/`RelPath`/`Secret`(→ `RelPath`만 Phase 2에서 완료), 웹 개발 서버 핫 리로드, Android·iOS(Phase 4).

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

### Phase 2 진행 결과 (툴체인 완료, 측정 대기)

| 영역 | 상태 |
|---|---|
| 심볼 인덱스 | 완료: 새 크레이트 `aiol_query`. 함수·타입·variant·상수·interface의 정의와 참조(호출, 값, 타입 표기, 생성, 패턴)를 전부 찾는다. 경로 일부(`fetch`, `Stack.push`)로 조회 |
| 질의·편집 CLI | 완료: `aiol query/refs/callers/context/edit`, `aiol std search "<자연어>"`. 모두 `--json`. `context`는 토큰 예산 안에서 소스, 쓰는 심볼의 시그니처, 호출자, 관련 테스트를 묶는다. `edit`은 선언 하나를 교체한 뒤 포맷하고 재검사 |
| MCP 서버 | 완료: `aiol mcp`(stdio, 프로토콜 2024-11-05~2025-06-18). 도구 12개: `aiol_check`, `aiol_apply_fix`(진단 id로), `aiol_query`, `aiol_refs`, `aiol_callers`, `aiol_context`, `aiol_edit`, `aiol_test`, `aiol_build`, `aiol_std_search`, `aiol_explain`, `aiol_spec`. 매 호출마다 디스크에서 다시 읽음 |
| LSP | 완료: `aiol lsp`. 진단(편집 중 오버레이), hover, 정의 이동, 참조(지역 변수 포함), 문서 심볼, 포맷, 코드 액션(자동 수정안 → WorkspaceEdit) |
| LLM 카드 | 완료: 표준 라이브러리 절은 `std/*.aiol`에서 자동 생성(`aiol spec std`). `cargo test`가 카드의 모든 코드 블록 파싱, 완전한 프로그램 블록의 타입 검사, 나열된 명령의 존재, 8K 토큰 이하를 검사 |
| 진단 | 진단마다 안정된 id(`CODE@파일:줄:열`). MCP·LSP가 id로 수정안 적용 |
| AI-bench v0 | 하네스·과제·레퍼런스 완료([bench/ai-bench](../bench/ai-bench)). 과제 16개(편집 과제 1개 포함), 숨은 케이스 184개(보안 케이스 11개). Python·AIOL 레퍼런스가 전부 통과. 비교 언어: Python, TypeScript, **Rust**(`rustc`, 크레이트 없음). 툴체인 호출 로깅, "첫 시도" 스냅숏 채점, 토큰 집계, **보안 케이스 통과율**, 리포트 생성. 에이전트 작업 공간은 저장소 밖(`--work-dir`), 중첩 세션용 `--clean-env` |
| 도그푸딩 수정 | AIOL 레퍼런스를 직접 짜며 걸린 마찰 26건을 언어·표준 라이브러리·진단·카드에서 수정([DOGFOOD.md](../bench/ai-bench/DOGFOOD.md)). 1차: `while let`, `env.exit`, `io.read_all`, `Float.to_fixed`, `Str.is_ascii_digit/letter`, 미-import 모듈 자동 수정, `{` 오류 폭포 제거 등. 2차: 아래 |
| `Decimal` | 완료: 임의 정밀도 정확 연산(C는 10⁹진 limb, JS는 BigInt). `+ - * / %`, 비교, `round`/`to_fixed`/`parse`, JSON, `List.sum`. `/`는 소수 20자리 반올림. Int 리터럴은 Decimal 자리에 그대로, Float 리터럴은 `1.5d` 자동 수정, Int 섞기는 `.to_decimal()` 자동 수정. Python `decimal`과 무작위 3000건 대조, C/JS 동일. W2002(돈에 Float) 재활성화 |
| 진단 추가 | W2003(옵셔널 보간 → `?? 기본값` 수정안), `let ... else`에 `Result` → `.ok()` 수정안, Rust식 `f()?.g()` → `(f()?).g()` 수정안, 본문에 에러가 있으면 W3001 생략 |
| 검증된 타입 | 설계대로 base 타입으로 읽힘(`Email`을 `Str` 자리에, `Str` 메서드 호출). `fs.RelPath`(경로 탈출 차단, `dir.join(name)?`) 구현. 카드는 실제로 있는 보안 타입만 안내 |
| 표준 라이브러리 | `Str.words`, `pad_start`/`pad_end`, `strip_prefix`/`strip_suffix` |

**아직 안 한 것**: 실제 AI 에이전트로 AI-bench를 돌린 결과. 하네스는 가짜 에이전트로 검증만 했다(AIOL·Rust 파이프라인 포함). 모델 실행에는 API 키(또는 사용량 동의)가 필요해 측정 명령만 문서화했다([README](../bench/ai-bench/README.md#running-an-agent)). 이 결과가 나와야 Phase 2 완료 조건(리포트 발행)이 충족된다. 과제는 계획한 30개 중 16개다.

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

1. **AI-bench 실측**: Claude Code로 AIOL(카드만 / 카드 + MCP), Python, TypeScript, Rust를 과제당 3회 이상 실행하고 `run.py report`로 리포트 발행. 클라우드 세션에서는 환경 변수 `ANTHROPIC_API_KEY`가 있어야 한다.
2. 결과에 따라 **언어·툴 수정 후 재측정**: 첫 시도 빌드 실패의 상위 원인을 진단·자동 수정안·카드로 흡수.
3. 알려진 빈틈: `std.fs`에 디렉터리 목록·생성·삭제가 없음, 테스트에서 panic을 기대하는 방법이 없음, `sql"..."`·`Secret<T>` 미구현.
4. AI-bench 확장: 과제 30개(서버·HTTP 클라이언트 과제는 가짜 네트워크로), 다른 에이전트.
5. 그다음 Phase 3(UI).
