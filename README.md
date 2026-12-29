# AIOL

**AI-Optimized, All-In-One Language**
AI가 바이브 코딩으로 개발하기에 최적화된 언어, 그리고 하나의 코드로 Windows · Linux · Web · Android · iOS를 만드는 컴파일러.

> 상태: **Phase 2 툴체인·AIOL pilot·축소 비교(4개 언어, 32회) 완료, 본 비교 측정 대기.** 같은 `.aiol` 코드가 Linux·Windows 네이티브 바이너리(C 백엔드)와 웹(JS 백엔드)으로 빌드되고, AI 에이전트용 MCP 서버(`aiol mcp`), 질의·편집 CLI, LSP, 컴파일러로 검증되는 LLM 카드, AI-bench v0 하네스가 있다. UI(`view`)는 Phase 3e까지 들어가서 [examples/todo](examples/todo)가 `aiol build --target web`으로 브라우저에서, `--target linux|windows`로 데스크톱 창에서 돈다(`task`·`Router`·핫 리로드 포함). 에이전트는 화면을 못 보니까 `aiol ui tree`가 화면을 텍스트로 보여주고 레이아웃 문제를 경고한다. Android·iOS는 Phase 4. 자세한 범위는 [로드맵](docs/05-roadmap.md).

## 빠른 시작

```bash
cd compiler && cargo build --release      # → compiler/target/release/aiol
```

```bash
aiol new hello && cd hello
aiol run -- 세계                           # 이 기계에서 빌드 + 실행
aiol test                                  # 네이티브(C)로 테스트, --target web 은 JS로
aiol build --target web                    # dist/web/index.html + app.js
aiol build --target windows                # dist/windows/hello.exe (Linux에선 zig 필요)
aiol ui tree --do 'click "Add"'           # view 앱 화면을 텍스트로 (위젯·좌표·레이아웃 경고)
aiol check                                 # 진단 + 자동 수정안 (--json: 프로그램용, 압축 JSON)
aiol std search "read a file"              # 표준 라이브러리를 말로 검색
aiol context weather.fetch                 # 편집에 필요한 최소 컨텍스트
aiol mcp                                   # 위 기능 전부를 AI 에이전트용 MCP 도구로
```

필요한 것: C 컴파일러(gcc/clang) 또는 zig. 웹 빌드를 터미널에서 실행·테스트하려면 Node.js. `aiol doctor`가 툴체인을 점검한다.

---

## 왜 만드는가

1. **AI가 틀리는 이유는 대부분 "안 보이는 정보"다.** 타입, 예외, 부작용, 숨은 동작(데코레이터·DI·매크로)이 안 보이면 AI는 추측하고, 추측은 버그가 된다.
   → AIOL은 **함수 시그니처 한 줄에 타입·에러·부작용을 전부** 드러낸다.
2. **플랫폼마다 언어가 다르다.** 웹은 TS, 안드로이드는 Kotlin, iOS는 Swift.
   → AIOL은 **하나의 언어 + 빌드 타깃 플래그**로 해결한다.
3. **AI 개발은 "생성 → 검사 → 수정" 루프다.** 루프가 빠르고 에러가 정확할수록 개발이 빠르다.
   → AIOL 컴파일러는 **AI를 1급 사용자**로 설계한다(JSON 진단, 자동 수정안, MCP 서버).

---

## 맛보기

```aiol
use std.http
use std.json

@derive(Json)
pub type Weather = { temp_c: Float, summary: Str }

/// 시그니처만 보면 다 안다: 입력, 출력, 실패 종류, 네트워크 사용.
pub fn fetch(city: Str) -> Result<Weather, http.Error | json.DecodeError> uses net {
  let res = http.get(url"https://api.example.com/weather?city=${city}")?   // city 자동 인코딩
  Ok(json.decode(res.body)?)
}

test "응답을 디코딩한다" {
  with net = FakeNet.respond(200, r"""{"temp_c": 21.5, "summary": "맑음"}""") {
    expect fetch("Seoul")?.temp_c == 21.5
  }
}
```

```aiol
pub view Counter() {
  state count = 0
  Column(gap: 8) {
    Text("눌린 횟수: ${count}")
    Button("+1", on_click: || count += 1)
  }
}
```

---

## "이걸 ○○로 만들어줘"

| 요청 | AI가 실행하는 것 | 결과 |
|---|---|---|
| 웹사이트로 만들어줘 | `aiol build --target web` | `dist/web/` |
| 윈도우 프로그램으로 만들어줘 | `aiol build --target windows` | `.exe` |
| 리눅스 프로그램으로 만들어줘 | `aiol build --target linux` | ELF 바이너리 |
| 안드로이드 앱으로 만들어줘 | `aiol build --target android` | `.apk` |
| 아이폰 앱으로 만들어줘 | `aiol build --target ios` | Xcode 프로젝트 / `.ipa` (macOS 필요) |
| 전부 되는지 확인해줘 | `aiol check --target all --json` | 플랫폼별 비호환 지점 + 수정안 |

---

## 핵심 설계 결정

| 항목 | 결정 | 이유 |
|---|---|---|
| 문법 계열 | Rust / Swift / Kotlin / TS의 교집합 | 새 언어는 학습 데이터가 0 → 친숙함이 곧 정확도 |
| 블록 · 문장 | 중괄호, 세미콜론 없음 | 부분 편집에 강하고 토큰 절약 |
| 타입 | 정적 타입. 공개 시그니처는 명시, 내부는 추론 | 시그니처 = 문서 = 컨텍스트 압축 |
| null · 예외 | 없음. `T?`와 `Result<T, E>` + `?` | 런타임 버그 1순위 제거 |
| 부작용 | **효과 시스템** `uses net, fs` | 보안 리뷰, 플랫폼 호환 검사, 권한 자동 생성, 테스트 목킹 |
| async | 키워드 없음. 효과로 자동 추론 | 함수 색깔 문제·await 누락 제거 |
| 메모리 | 값 의미론 + Perceus 참조 카운팅 | GC 정지 없음, borrow checker와 싸울 일 없음 |
| 재사용 | 상속 없음. interface + 조합 | 국소 추론 |
| 메타프로그래밍 | 사용자 매크로 없음. 고정 derive만 | 보이는 코드 = 실행되는 코드 |
| 보안 | `url"..."`, `sql"..."`, `Secret<T>`, 권한 상한선 | 기억이 아니라 타입으로 |
| UI | 선언형 `view` + `state`, 컴파일된 세밀 반응성 | SwiftUI/Compose 친숙도, 가상 DOM 없음 |
| 백엔드 | C(네이티브 전부) + JS(웹), 이후 WASM/LLVM | 모든 플랫폼에 C 컴파일러가 이미 있음 |
| GUI 호스트 | 1단계 시스템 WebView, 2단계 네이티브 위젯 | 5개 플랫폼을 현실적 비용으로 |
| 컴파일러 구현 | Rust | 속도, 단일 바이너리, WASM 빌드 가능 |
| 툴체인 | JSON 진단 + 자동 수정안 + MCP 서버 | AI가 1급 사용자 |

---

## 문서

| 문서 | 내용 |
|---|---|
| [docs/01-analysis.md](docs/01-analysis.md) | AI 관점 분석: AI가 코드 짤 때 실제로 힘든 것, 기존 언어 평가, 설계 원칙 P1~P10 |
| [docs/02-language-design.md](docs/02-language-design.md) | 언어 사양 초안: 문법, 타입, 에러, 효과, 메모리, 동시성, UI, 테스트, 보안 |
| [docs/03-compiler-architecture.md](docs/03-compiler-architecture.md) | 컴파일러 파이프라인, IR, 백엔드, 증분 컴파일, 진단, AI 인터페이스(MCP) |
| [docs/04-platform-targets.md](docs/04-platform-targets.md) | 5개 플랫폼 빌드 전략, UI 아키텍처, 효과 × 타깃 표, 권한 자동 매핑 |
| [docs/05-roadmap.md](docs/05-roadmap.md) | 단계별 계획, AI-bench 검증 방법, 리스크 |
| [docs/llm-card.md](docs/llm-card.md) | AI 컨텍스트에 넣는 언어 요약 카드 (영문) |

## 예제

| 예제 | 내용 |
|---|---|
| [examples/hello](examples/hello) | 가장 작은 프로그램 |
| [examples/weather-cli](examples/weather-cli) | CLI · 네트워크 · 에러 처리 · 효과 목킹 테스트 |
| [examples/todo](examples/todo) | 5개 플랫폼 대상 GUI 앱 · 상태 · 저장소 · 속성 기반 테스트 (웹·Linux·Windows에서 실행: `aiol build --target web|linux|windows`) |

## AI-bench

[bench/ai-bench](bench/ai-bench) — 같은 과제·같은 프롬프트로 AIOL과 Python·TypeScript·Rust에서 AI 에이전트의 성공률, 첫 시도 성공률, 보안 케이스 통과율, 툴 호출 수, 토큰을 비교하는 벤치마크(과제 16개, 숨은 케이스 184개). [도그푸딩 기록](bench/ai-bench/DOGFOOD.md).

## 컴파일러

[compiler/README.md](compiler/README.md) — 크레이트 구조, 런타임, 테스트 방법.
