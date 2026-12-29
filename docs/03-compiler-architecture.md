# 03. 컴파일러 아키텍처

> 하나의 `.aiol` 코드를 Windows / Linux / Web / Android / iOS로 내보내는 컴파일러·툴체인 설계.
> 핵심 요구사항은 세 가지다: **① 빠른 피드백(P10)**, **② 기계 친화 출력(P9)**, **③ 멀티 타깃(P8)**.

---

## 1. 목표

| 목표 | 기준 (목표치, 측정 전) |
|---|---|
| 빠른 증분 검사 | 파일 1개 수정 후 `aiol check` 200ms 이내 |
| 전체 검사 | 5만 줄 프로젝트 2초 이내 |
| 기계 친화 진단 | 모든 진단에 안정적인 에러 코드 + JSON + 가능한 경우 자동 수정안 |
| 결정적 빌드 | 같은 입력 → 같은 바이너리 (재현 가능 빌드) |
| 오류 허용 분석 | 문법 오류가 있어도 나머지 코드의 타입 정보·진단 제공 (AI가 작성 중인 코드도 분석) |
| 단일 바이너리 | `aiol` 하나로 check / build / test / fmt / mcp 전부 |

---

## 2. 구현 언어: Rust

| 후보 | 장점 | 단점 | 판단 |
|---|---|---|---|
| **Rust** | 빠름, 단일 정적 바이너리, 크로스 플랫폼, **WASM으로도 빌드 가능**(브라우저 플레이그라운드), 컴파일러용 생태계(rowan, salsa, LSP) | 컴파일러 자체 개발 시 borrow checker 마찰 (트리 변환은 arena/인덱스로 회피) | **채택** |
| TypeScript | 프로토타이핑 빠름 | 대형 프로젝트 검사 속도 한계, Node 런타임 필요 | 기각 |
| Go | 빠른 컴파일, 단순 | 합 타입·패턴 매칭 부재로 컴파일러 코드가 장황 | 기각 |
| OCaml | 컴파일러 작성에 최적 | 생태계·배포·윈도우 지원 약함 | 기각 |
| AIOL 자체 (셀프호스팅) | 언어 검증 | 언어가 없음 | Phase 6 이후 검토 |

---

## 3. 전체 파이프라인

```mermaid
flowchart LR
  SRC[".aiol 소스"] --> LEX["Lexer"]
  LEX --> PAR["Parser<br/>무손실 CST"]
  PAR --> FMT["포매터"]
  PAR --> HIR["이름 해석<br/>HIR"]
  HIR --> TC["타입·효과 검사"]
  TC --> TGT["타깃 호환성 검사"]
  TC --> DIAG["진단<br/>텍스트 / JSON / fix-it"]
  TGT --> AIR["AIR 생성<br/>단형화 · ANF"]
  AIR --> OPT["최적화<br/>인라인 · DCE · Perceus"]
  OPT --> CB["C 백엔드"]
  OPT --> JSB["JS 백엔드"]
  OPT -.-> WB["WASM 백엔드 (예정)"]
  OPT -.-> LB["LLVM 백엔드 (검토)"]
  CB --> CC["clang / zig cc / NDK / Xcode"]
  CC --> PKG["타깃별 패키저"]
  JSB --> PKG
  PKG --> OUT["exe · ELF · dist/ · apk · ipa"]
```

---

## 4. 단계별 설계

### 4.1 Lexer / Parser
- **손으로 작성한 재귀 하강 파서.** 파서 생성기보다 에러 복구와 에러 메시지 품질을 직접 통제할 수 있다.
- **무손실 CST(Concrete Syntax Tree)**: 공백·주석까지 보존 (rust-analyzer의 rowan 방식).
  - 포매터, 심볼 단위 편집(`aiol edit`), 자동 수정안 적용이 모두 이 트리 위에서 동작한다.
- **오류 복구**: 깨진 구문은 `Error` 노드로 감싸고 계속 파싱. AI가 반쯤 쓴 파일도 나머지 부분은 정상 분석된다.
- 문법은 **LL(1)에 가깝게** 설계한다(표현식 위치 제네릭 금지, `and`/`or` 단어 연산자 등은 이 목적도 있음). 문맥 의존 파싱이 없어야 파서가 빠르고 에러 위치가 정확하다.

### 4.2 이름 해석 → HIR
- 파일 = 모듈 규칙으로 모듈 그래프 구성, **순환 import 검출**.
- 이름 → 정의 위치 매핑. 실패 시 **편집 거리 기반 did-you-mean 제안**과 "이 이름을 가진 모듈" 후보 제공.
- 명명 규칙 검사, shadowing 금지 검사도 여기서.

### 4.3 타입·효과 검사
- **양방향 타입 검사(bidirectional type checking)**: 공개 시그니처는 명시되어 있으므로 함수 단위로 독립 검사 가능 → 병렬화·증분화에 유리.
- 지역 변수·클로저·비공개 함수는 지역 추론(HM 계열, 함수 경계 밖으로 새지 않음).
- **효과 추론**: 함수 본문의 호출들에서 효과 집합을 모으고, 공개 함수는 선언과 비교. 고차 함수는 효과 변수(row)로 투명하게 전파.
- **완전성 검사**: `match`의 모든 경우 처리 여부, 누락 시 빠진 패턴 목록을 수정안으로 생성.
- **중단 가능성 분석**: 중단 가능 효과(`net`, `fs`, `time`, ...)를 가진 함수를 표시 → 백엔드가 async 변환/코루틴 처리에 사용.
- 계약(`requires`/`ensures`)은 검사 코드로 lowering(디버그/테스트 빌드).

### 4.4 타깃 호환성 검사
- 입력: 프로젝트의 효과 사용 정보 + 타깃별 지원 효과 표 ([04-platform-targets.md](04-platform-targets.md)).
- 출력: 불가능한 조합에 대한 에러 + **호출 경로**.
  ```
  error[E3104]: effect `proc` is not available on target `web`
    --> src/export.aiol:14:5
     |
  14 |     proc.run("zip", args)?
     |     ^^^^^^^^^^^^^^^^^^^^^^ requires `proc`
     = path: main.Main → export.ExportButton → export.zip_files → proc.run
     = help: use `std.archive.zip` (pure, available on all targets)
  ```
- `aiol check --target all`은 모든 활성 타깃에 대해 한 번에 검사한다.

### 4.5 AIR (AIOL Intermediate Representation)
타입이 붙은 저수준 IR. 모든 백엔드의 공통 입력이다.
- **단형화**: 제네릭을 구체 타입별로 펼친다(런타임 비용 0).
- **ANF(A-Normal Form)**: 모든 중간값에 이름이 붙은 형태 → RC 삽입·최적화가 쉬움.
- **클로저 변환**: 캡처 변수를 명시적 환경 레코드로.
- **명시적 중단 지점**: 중단 가능 호출을 표시.
- **명시적 RC 연산**: Perceus 패스 이후 `inc`/`dec`/`reuse`가 IR 명령으로 존재.

### 4.6 최적화 패스
| 패스 | 내용 |
|---|---|
| 인라이닝 | 작은 함수, 단일 호출 함수 |
| DCE / 트리 셰이킹 | 쓰지 않는 함수·타입 제거 (웹 번들 크기에 중요) |
| 상수 접기 | `const`, 리터럴 연산 |
| Perceus | RC 삽입 → borrow 추론(불필요한 inc/dec 제거) → reuse 분석(유일한 값의 제자리 수정) |
| 꼬리 호출 | 자기 재귀 꼬리 호출 → 루프 |
| 값 언박싱 | 작은 레코드(`Point`)는 스택/레지스터에 직접 |

**단계적 도입**: Phase 1은 단순 RC(+ 단순 reuse)로 시작하고, Perceus 최적화는 Phase 5에서 완성한다.

### 4.7 백엔드

#### C 백엔드 (네이티브 전 타깃)
- AIR → **C11 소스** → 플랫폼 C 컴파일러.
- **왜 C인가**: Windows(MSVC/clang), Linux(gcc/clang), Android(NDK clang), iOS(Xcode clang) 등 **모든 타깃에 성숙한 C 컴파일러가 이미 있다.** 최적화는 clang/gcc가 해준다. Nim, Koka, Lean 4 등이 같은 전략을 검증했다.
- **크로스 컴파일**: `zig cc`를 툴체인으로 번들/다운로드 → Linux 한 대에서 Windows·Linux(x64/arm64) 바이너리를 바로 생성.
- 디버깅: `#line` 지시문으로 C 디버거가 `.aiol` 소스 줄을 가리키게 함.

#### JS 백엔드 (웹)
- AIR → **ES2022 모듈**.
- 웹 UI는 DOM과 직접 맞닿아야 하므로 JS가 가장 작고 빠르다(WASM↔JS 경계 비용 없음, 번들 작음).
- JS는 GC가 있으므로 RC 연산은 생략. 값 의미론은 **컴파일러의 유일성 분석 + 필요할 때만 복사(copy-on-write)**로 구현.
- 중단 가능 함수에는 `async`/`await` 자동 삽입.

#### WASM 백엔드 (Phase 5)
- C 백엔드 출력 → `clang --target=wasm32` 경로로 우선 구현(추가 백엔드 작성 비용 최소).
- 웹에서 연산이 무거운 모듈(이미지 처리, 파서 등)만 WASM으로 컴파일해 JS 백엔드 출력과 함께 번들.

#### LLVM 백엔드 (검토)
- C 백엔드의 한계(컴파일 속도, 디버그 정보 품질)가 문제가 되면 도입.

### 4.8 런타임
| 런타임 | 구성 |
|---|---|
| **C 런타임** (`aiol_rt`) | 객체 헤더(RC + 타입 태그), 문자열/컬렉션, 패닉 처리, 코루틴 스케줄러, **PAL(Platform Abstraction Layer)**: 파일·소켓·시간·스레드를 OS별로 구현 |
| **JS 런타임** (`aiol_rt.js`) | 반응성 엔진(시그널), DOM 바인딩, 라우터, 브리지 클라이언트, 소수의 헬퍼 (목표: hello world 번들 gzip 10KB 이하) |
| **호스트 셸** | 플랫폼별 GUI 앱 껍데기 (WebView2 / WebKitGTK / Android / iOS). [04-platform-targets.md](04-platform-targets.md) 참고 |

### 4.9 비동기 구현 전략
| 단계 | 네이티브 | 웹 |
|---|---|---|
| Phase 1 (단순) | 중단 가능 호출 = 블로킹 호출, `spawn` = 스레드 풀 | `async`/`await` 자동 삽입 |
| Phase 5 (최적) | 스택리스 상태 기계 변환 또는 경량 코루틴 + 이벤트 루프(epoll/IOCP/kqueue) | 동일 + Web Worker 병렬 |

언어 표면(문법)은 바뀌지 않으므로 런타임 교체가 사용자 코드에 영향을 주지 않는다.

---

## 5. 증분 컴파일

- **질의 기반(query-based) 아키텍처** (rust-analyzer의 salsa 방식): "이 함수의 타입은?" 같은 질의 결과를 캐시하고, 입력이 바뀐 부분만 다시 계산.
- 공개 시그니처가 명시되어 있으므로, **함수 본문만 바뀌면 그 함수만 재검사**한다(호출자는 시그니처만 보므로 재검사 불필요). 이것이 "공개 경계 명시" 규칙(P4)의 성능상 이점이다.
- `aiol check --watch`와 LSP/MCP 서버는 메모리에 상주하며 캐시를 유지한다.

---

## 6. 진단 시스템 (P6, P9)

### 6.1 에러 코드 체계
| 범위 | 분류 |
|---|---|
| `E0xxx` | 문법 |
| `E1xxx` | 이름·모듈 (미정의, 순환, 명명 규칙, shadowing) |
| `E2xxx` | 타입 (불일치, 완전성, 미사용 Result, Bool 위치 인자) |
| `E3xxx` | 효과·타깃 (미선언 효과, 권한 상한선 초과, 타깃 비호환) |
| `E4xxx` | 동시성·메모리 |
| `E5xxx` | 보안 (안전 타입 위반, unsafe 사용 정책) |
| `Wxxxx` | 린트 경고 (Float 금액 필드 등) |

에러 코드는 **절대 재사용하지 않는다.** AI와 문서가 코드 번호로 안정적으로 참조할 수 있어야 한다.

### 6.2 두 가지 출력 형식
**사람용 (기본)**
```
error[E3001]: function `fetch` uses effect `net` but does not declare it
  --> src/weather.aiol:12:13
   |
 9 | pub fn fetch(city: Str) -> Result<Weather, http.Error> {
   |                                                       - add `uses net` here
...
12 |   let res = http.get(url)?
   |             ^^^^^^^^^^^^^ `http.get` requires `net`
   = note: public functions must declare every effect they use
   = fix: add `uses net` to the signature  [auto-applicable]
```

**기계용 (`--json`)**
```json
{
  "code": "E3001",
  "severity": "error",
  "message": "function `fetch` uses effect `net` but does not declare it",
  "file": "src/weather.aiol",
  "range": { "start": { "line": 12, "col": 13 }, "end": { "line": 12, "col": 26 } },
  "symbol": "app.weather.fetch",
  "explain": "Public functions must declare every effect they use in a `uses` clause.",
  "related": [
    { "file": "src/weather.aiol", "line": 9, "message": "signature declared here" }
  ],
  "fixes": [
    {
      "title": "Add `uses net` to the signature",
      "auto_applicable": true,
      "edits": [
        { "file": "src/weather.aiol", "range": { "start": { "line": 9, "col": 55 }, "end": { "line": 9, "col": 55 } }, "insert": " uses net" }
      ]
    }
  ]
}
```

### 6.3 진단 작성 규칙
1. **무엇이** 틀렸는지 + **왜** 규칙이 있는지 + **어떻게** 고치는지(가능하면 자동 수정안).
2. 수정안은 **에러 위치 근처의 국소 편집**이어야 한다(P6). 전역 재설계를 요구하는 에러는 설계 결함으로 간주하고 언어 쪽을 고친다.
3. 진단 메시지 기본 언어는 **영어**(LLM 정확도가 가장 높음). `--lang ko` 등 사람용 로케일 옵션 제공.
4. `aiol explain E3001`은 규칙 설명 + 올바른 예/틀린 예를 출력한다.
5. `aiol fix`는 `auto_applicable` 수정안을 일괄 적용한다.

---

## 7. AI 인터페이스 — AI를 1급 사용자로 (P9)

### 7.1 CLI 명령
| 명령 | 용도 |
|---|---|
| `aiol new <name> --template cli\|app\|server\|lib` | 프로젝트 생성 (AGENTS.md에 LLM 요약 카드 포함) |
| `aiol check [--target T\|all] [--json] [--watch]` | 타입·효과·타깃 검사 |
| `aiol build --target T [--release]` | 빌드 |
| `aiol run [--target T]` | 실행 (web은 개발 서버 + 핫 리로드) |
| `aiol test [--filter F] [--json]` | 인라인 테스트, 속성 테스트, 문서 예제 |
| `aiol fmt` | 공식 포매터 (설정 없음) |
| `aiol fix` | 자동 적용 가능한 수정안 일괄 적용 |
| `aiol explain <code>` | 에러 코드 설명 |
| `aiol query <symbol>` | 시그니처·문서·효과·위치 |
| `aiol refs <symbol>` / `aiol callers <symbol>` | 참조·호출자 |
| `aiol context <symbol> [--budget N]` | **수정에 필요한 최소 컨텍스트 묶음** (아래 7.3) |
| `aiol edit <symbol> --replace-with <file>` | **심볼 단위 편집** (아래 7.4) |
| `aiol std search "<질문>"` | 표준 라이브러리 검색 (API 환각 방지) |
| `aiol ui tree [--size WxH] [--do STEPS] [--page DIR]` | `view Main` 앱(또는 아무 웹 페이지)을 헤드리스 Chrome/Edge에서 띄워 위젯 트리·상태·좌표와 경고(넘침·겹침·대비·작은 터치 영역·줄바꿈된 버튼·깨진 이미지·가로 스크롤)를 텍스트로. `--do`로 클릭·입력 단계 실행. MCP `aiol_ui_tree` (3e 완료) |
| `aiol ui test [--bless]` | `tests/ui/*.ui` 화면 스냅샷 테스트 (`aiol test`에도 포함) |
| `aiol audit` | 효과 상한선, `unsafe_*`, `ffi`, 의존성 권한 요약 |
| `aiol spec --llm` | LLM 요약 카드 출력 (현재 에디션 기준) |
| `aiol doctor [--target T]` | 타깃별 툴체인(NDK, Xcode, WebView2 SDK 등) 점검 |
| `aiol mcp` | MCP 서버 모드 |
| `aiol lsp` | 사람용 IDE 언어 서버 |

### 7.2 MCP 서버 (`aiol mcp`)
Claude 등 에이전트가 파일을 직접 grep하는 대신 **컴파일러에게 의미 단위로 질문**한다.

| MCP 도구 | 입력 | 출력 |
|---|---|---|
| `check` | 타깃 | 진단 JSON 목록 |
| `query_symbol` | 심볼 경로 | 시그니처, 문서, 효과, 위치 |
| `find_references` | 심볼 경로 | 참조 위치 목록 |
| `context_pack` | 심볼 경로, 토큰 예산 | 최소 컨텍스트 묶음 |
| `replace_symbol` | 심볼 경로, 새 소스 | 적용 결과 + 새 진단 |
| `apply_fix` | 진단 ID, 수정안 번호 | 적용 결과 |
| `run_tests` | 필터 | 테스트 결과 JSON (실패 시 power-assert 값 포함) |
| `build` | 타깃 | 산출물 경로 또는 진단 |
| `std_search` | 자연어 질의 | 관련 표준 API 시그니처 + 예제 |
| `ui_tree` | view 경로, 화면 크기 | 레이아웃 트리 텍스트 |
| `explain_error` | 에러 코드 | 규칙 설명 + 예제 |

### 7.3 컨텍스트 팩 (`aiol context`)
함수 하나를 고칠 때 필요한 **최소 정보**만 모아준다.
```
$ aiol context app.cart.checkout --budget 3000
# 대상 (전체 소스)
pub fn checkout(cart: Cart, pay: PayMethod) -> Result<Order, CheckoutError> uses net, storage { ... }

# 이 함수가 쓰는 것 (시그니처만)
pub type Cart = { items: List<Item>, coupon: Coupon? }                                   // app.cart
pub fn total(items: List<Item>, coupon: Coupon?) -> Decimal                              // app.price
pub fn charge(method: PayMethod, amount: Decimal) -> Result<Receipt, Error> uses net     // app.payment

# 이 함수를 쓰는 곳 (호출 위치 3곳)
src/ui/cart_page.aiol:42  ...

# 관련 테스트
test "쿠폰 적용 후 결제" (src/cart.aiol:88)
```
→ 시그니처가 타입·에러·효과를 다 담고 있기 때문에(P4) 본문 없이도 충분하다.

### 7.4 심볼 단위 편집 (`aiol edit`)
AI가 문자열 치환으로 편집하다 실패하는 문제(대상 모호, 공백 불일치)를 없앤다.
1. 심볼 경로(`app.cart.checkout`)로 대상을 지정 — 이름 재선언 금지 규칙 덕분에 항상 유일.
2. 새 소스를 파싱 → 포매팅 → 해당 CST 노드만 교체.
3. 즉시 증분 검사 후 진단을 반환.

### 7.5 LLM 요약 카드
- 언어 전체를 **8K 토큰 이하**로 압축한 문서([llm-card.md](llm-card.md)). 에디션마다 자동 생성·검증(카드 안의 예제는 실제로 컴파일되는지 CI에서 검사).
- `aiol new`가 프로젝트의 `AGENTS.md`/`CLAUDE.md`에 포함시킨다 → 어떤 AI 도구로 열어도 첫 턴부터 언어를 안다.

---

## 8. 패키지 관리 (P7)

```toml
# aiol.toml
[package]
name = "weather"
version = "0.1.0"
edition = "2026"

[capabilities]
allow = ["io", "env", "net"]      # 이 앱(및 의존성)이 쓸 수 있는 효과 상한선

[dependencies]
csv = "1.2"

[targets]
build = ["linux", "windows"]
```
- **패키지도 효과를 선언**한다. 의존성이 앱의 `allow` 밖의 효과를 쓰면 설치 거부.
- `aiol add <pkg>`는 레지스트리에서 **존재·서명·효과**를 확인하고 추가한다. 존재하지 않는 이름(AI 환각)은 비슷한 이름 후보와 함께 거부.
- 잠금 파일(`aiol.lock`)에 콘텐츠 해시 기록.
- 의존성 업데이트로 효과가 늘어나면(예: 파서 라이브러리가 갑자기 `net`을 요구) 업데이트가 멈추고 사람의 승인을 요구한다.

---

## 9. 저장소 구조 (계획)

```
AIOL/
├─ docs/                      # 설계 문서 (현재)
├─ examples/                  # 예제 프로젝트
├─ spec/
│  └─ grammar.ebnf            # 문법 명세 (Phase 1)
├─ compiler/                  # Cargo 워크스페이스
│  ├─ aiol_syntax/            # lexer, parser, CST, formatter
│  ├─ aiol_hir/               # 이름 해석, 모듈 그래프
│  ├─ aiol_types/             # 타입·효과 검사, 완전성 검사
│  ├─ aiol_targets/           # 타깃 정의, 효과 × 타깃 표
│  ├─ aiol_air/               # IR, lowering, 단형화
│  ├─ aiol_opt/               # 최적화, Perceus
│  ├─ aiol_codegen_c/
│  ├─ aiol_codegen_js/
│  ├─ aiol_diag/              # 진단, JSON 스키마, fix-it
│  ├─ aiol_query/             # 증분 질의 DB
│  ├─ aiol_pkg/               # 패키지 관리, 타깃별 패키저
│  ├─ aiol_mcp/               # MCP 서버
│  ├─ aiol_lsp/               # LSP 서버
│  └─ aiol_cli/               # `aiol` 바이너리
├─ runtime/
│  ├─ c/                      # aiol_rt (C), PAL
│  └─ js/                     # aiol_rt.js, 반응성 엔진
├─ std/                       # 표준 라이브러리 (.aiol)
├─ hosts/                     # 플랫폼 셸 템플릿
│  ├─ windows/                # WebView2
│  ├─ linux/                  # GTK + WebKitGTK
│  ├─ android/                # Kotlin + WebView
│  └─ ios/                    # Swift + WKWebView
└─ bench/
   └─ ai-bench/               # AI 개발 성능 벤치마크
```

다음 문서: [04-platform-targets.md](04-platform-targets.md)
