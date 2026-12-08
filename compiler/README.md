# AIOL 컴파일러

Rust로 작성된 AIOL 컴파일러와 런타임. 바이너리 이름은 `aiol`.

```bash
cargo build --release
cargo test                 # 파서 골든 테스트 + 컨포먼스(C·JS 백엔드 둘 다) + 질의·MCP·LSP·LLM 카드 검사
AIOL_BLESS=1 cargo test -p aiol_cli --test card   # std를 바꾼 뒤 docs/llm-card.md의 std 절 재생성
```

## AI용 인터페이스

| 명령 | 내용 |
|---|---|
| `aiol query <심볼>` | 시그니처, 효과, 문서 주석, 위치 (`fetch`, `weather.fetch`, `Str.trim`처럼 경로 일부로) |
| `aiol refs <심볼>` / `aiol callers <함수>` | 모든 참조 / 호출 위치와 호출한 함수·테스트 |
| `aiol context <심볼> [--budget N]` | 편집에 필요한 최소 컨텍스트(소스, 쓰는 심볼 시그니처, 호출자, 관련 테스트) |
| `aiol edit <심볼> --replace-with <파일\|->` | 선언 하나 교체 → 포맷 → 재검사 |
| `aiol std search "<필요한 것>"` | 표준 라이브러리 자연어 검색 |
| `aiol mcp [-C dir]` | 위 기능 + check/apply_fix/test/build/explain/spec을 MCP 도구로 (stdio) |
| `aiol lsp` | 에디터용 LSP (진단, hover, 정의, 참조, 심볼, 포맷, 코드 액션) |
| `aiol spec std` | LLM 카드의 표준 라이브러리 절 출력 |

모든 진단은 `CODE@파일:줄:열` 형식의 id가 있고, MCP의 `aiol_apply_fix`와 LSP 코드 액션이 이 id로 수정안을 적용한다.

## 파이프라인

```
.aiol ─▶ aiol_syntax ─▶ aiol_sema ─▶ aiol_air ─┬─▶ aiol_codegen_c  ─▶ cc / zig cc ─▶ Linux · Windows · macOS 실행 파일
         lexer/parser    이름·타입·     ANF IR    └─▶ aiol_codegen_js ─▶ app.js (브라우저 · Node)
         formatter       효과·타깃 검사
```

| 크레이트 | 역할 |
|---|---|
| `aiol_diag` | 진단 구조(코드, 라벨, 수정안), 텍스트/JSON 렌더링, 에러 코드 레지스트리(`aiol explain`) |
| `aiol_syntax` | lexer, 오류 복구 파서, AST, 포매터 |
| `aiol_sema` | 모듈 수집·import, 타입 추론/검사, 패턴 완전성, 효과 추론, 권한 상한선, 효과 × 타깃 검사 |
| `aiol_air` | AIR(문장 구조 IR)로 내리기: 클로저 lifting, `mut` 인자 write-back, 장소 기반 변경, 타입 기술자 |
| `aiol_codegen_c` | AIR → C11 한 파일(런타임 포함) |
| `aiol_codegen_js` | AIR → JS 한 파일(런타임 포함), 일시 중단 가능한 함수는 `async` |
| `aiol_driver` | 패키지 로딩(`aiol.toml`), 표준 라이브러리 내장, 빌드·툴체인 탐색 |
| `aiol_query` | 심볼 인덱스: 조회, 참조, 호출자, 컨텍스트 팩, 선언 교체, 표준 라이브러리 검색, 위치 질의(hover·정의), 카드용 std 레퍼런스 생성. `ops`는 CLI·MCP가 같이 쓰는 명령 구현 |
| `aiol_cli` | `aiol` 명령, `aiol mcp`(MCP 서버, `src/mcp.rs`), `aiol lsp`(LSP 서버, `src/lsp.rs`) |

## 런타임

- `runtime/c/`: 값은 16바이트 `AV`. 힙 값은 참조 카운팅, 변경은 copy-on-write → 복사 비용 없이 값 의미론. HTTP는 Linux/macOS에서 libcurl을 **실행 시** 로드(빌드 의존성 없음), Windows는 WinHTTP.
- `runtime/js/aiol.js`: 같은 의미론의 JS 구현. 웹에서 `io.print`는 페이지의 `<pre id="aiol-out">`에 출력.
- 표준 라이브러리 선언은 `std/*.aiol`(`extern "aiol"`), 구현은 각 런타임의 `rt_*` / `$rt.*`.

두 백엔드는 같은 출력을 내야 한다. 새 기능은 `tests/conformance`에 AIOL 테스트로 추가하면 `cargo test`가 양쪽에서 돌린다.

## 알려진 제한

- 웹 타깃의 `Int`는 ±2^53 범위(벗어나면 panic). 네이티브는 64비트.
- 웹 타깃의 `Map`/`Set` 키는 기본 타입(Int, Float, Str, Bool)만 값으로 비교된다.
- `to_upper`/`to_lower`는 네이티브에서 라틴·그리스·키릴 문자까지만 변환.
- 웹 타깃의 `Map`/`Set` 키로 쓴 `Decimal`은 값이 아니라 참조로 비교된다(레코드 키와 같은 제한).
- `std.fs`는 텍스트 파일 읽기·쓰기, 존재·디렉터리 확인, 디렉터리 목록·생성, 삭제만 있다(이름 바꾸기·크기·수정 시각·권한 없음). 웹 타깃에는 `fs`가 없다.
- 미구현: `view`/UI, `scope`/`spawn`/`actor`, `Bytes`, `ensures`, `@target`, `sql"..."`/`Secret`/`Html`, `aiol audit`.
