# 02. 언어 설계 — AIOL 언어 사양 초안 (v0)

> [01-analysis.md](01-analysis.md)의 원칙 P1~P10을 적용한 언어 설계 초안이다.
> 각 결정 옆의 `(P#)` 표시는 근거가 된 원칙이다. 미결 사항은 문서 끝에 모아둔다.

---

## 1. 한눈에 보기

```aiol
use std.http
use std.json

/// 사용자 한 명.
@derive(Json)
pub type User = {
  id: Int
  name: Str
  email: Email
  nickname: Str? = none
}

/// '@'를 포함해야 하는 이메일 문자열. Email.parse(s)로만 만들 수 있다.
pub type Email = Str where self.contains("@")

pub enum LoadError {
  NotFound(id: Int)
  Network(http.Error)
  Decode(json.DecodeError)
}

/// 서버에서 사용자를 불러온다.
pub fn fetch_user(id: Int) -> Result<User, LoadError> uses net {
  let res = http.get(url"https://api.example.com/users/${id}")
    .map_err(|e| LoadError.Network(e))?
  if res.status == 404 {
    return Err(.NotFound(id))
  }
  json.decode(res.body).map_err(|e| LoadError.Decode(e))
}

pub fn display_name(u: User) -> Str {
  u.nickname ?? u.name
}

test "nickname이 있으면 nickname을 보여준다" {
  let u = User { id: 1, name: "김철수", email: Email.parse("a@b.c")?, nickname: "철수" }
  expect display_name(u) == "철수"
}
```

---

## 2. 소스 구조

### 2.1 파일 = 모듈 (P2, P5)
- 확장자는 `.aiol`.
- **파일 경로가 곧 모듈 이름**이다. `module` 선언문은 없다(정보 중복 제거).
  - 현재 패키지의 모듈은 `app.`으로 시작한다(Rust의 `crate` 역할): `src/model.aiol` → `app.model`, `src/ui/cart.aiol` → `app.ui.cart`
  - 표준 라이브러리는 `std.`, 의존 패키지는 패키지 이름으로 시작한다: `std.http`, `csv.reader`
- 모듈 간 **순환 import 금지.** (의존 그래프가 항상 DAG → 증분 컴파일·국소 추론에 유리)

### 2.2 프로젝트 레이아웃
```
my-app/
├─ aiol.toml          # 패키지 메타데이터, 타깃, 권한 상한선
├─ aiol.lock          # 의존성 잠금 (해시 포함)
├─ AGENTS.md          # aiol new가 생성. LLM 요약 카드 포함
├─ assets/            # 아이콘, 이미지, 폰트
└─ src/
   ├─ main.aiol       # 진입점: fn main() (CLI/서버) 또는 view Main() (GUI 앱)
   └─ ...
```

### 2.3 import (P3, P5)
```aiol
use std.http                     // 모듈: http.get(...), http.Error
use std.ui.{Column, Text}        // 타입·view는 이름으로 가져올 수 있음
use app.model.{Filter, Todo}
use app.weather                  // weather.fetch(city)
```
- **와일드카드 import 없음.** 모든 이름의 출처가 파일 상단에 보인다.
- **함수·상수는 항상 `모듈.이름`으로 호출한다**(Go 방식). 이름만 따로 import할 수 없다. 같은 모듈 안에서는 그냥 이름으로 호출.
  → `weather.fetch(city)`만 보고도 어느 파일에 있는지 안다. 함수 이름에 모듈 이름을 반복할 필요도 없다(`fetch_weather` → `weather.fetch`).
- 타입·view·interface는 이름으로 import하거나 `모듈.Type`으로 쓴다. 이름이 겹칠 때(`http.Error` vs `fs.Error`)는 모듈 경유.

---

## 3. 어휘

### 3.1 키워드
```
use pub fn let var const type enum interface impl
if else match for in while loop break continue return
and or not is as self Self true false none
uses requires ensures where mut
test expect with
view state bind key task
scope spawn actor extern
remote                       // 예약 (Phase 6 풀스택용)
```

### 3.2 주석
```aiol
// 일반 주석
/// 문서 주석 (다음 선언에 붙음, 마크다운, 안의 ```aiol 예제는 테스트로 실행됨)
```

### 3.3 문장 구분 (P1, P7)
- **세미콜론 없음.** 문장은 줄바꿈으로 끝난다.
- 줄 끝이 이항 연산자(`+`, `and`, `.` 등)나 여는 괄호면 다음 줄로 이어진다. 줄 **시작**이 `.`이면 앞 줄에 이어진다(메서드 체인).
- 블록은 **중괄호**. 들여쓰기는 의미 없음(포매터가 정리). → 부분 편집 시 공백 실수로 의미가 바뀌지 않는다.

### 3.4 명명 규칙 — 컴파일러가 강제 (P2)
| 대상 | 규칙 | 예 |
|---|---|---|
| 타입, enum, 변형(variant), interface, view | `PascalCase` | `User`, `LoadError.NotFound`, `TodoApp` |
| 함수, 변수, 필드, 모듈 | `snake_case` | `fetch_user`, `max_items` |
| 상수 | `SCREAMING_SNAKE_CASE` | `MAX_ITEMS` |

위반은 경고가 아니라 **에러**이며, 자동 수정안(이름 변경)이 함께 제공된다.

### 3.5 리터럴
```aiol
42  1_000_000  0xFF            // Int
3.14  1e-9                     // Float
19.99d                         // Decimal (돈 계산용, 아래 4.2 참고)
true  false                    // Bool
"안녕 ${name}"                  // Str, ${} 보간
"중괄호는 그냥 글자: {a: 1}"     // `${`만 보간. 글자 `${`는 `\${`
r"보간 없음 {그대로}"             // raw 문자열
"""
여러 줄 문자열
"""
[1, 2, 3]                      // List
["a": 1, "b": 2]   [:]         // Map, 빈 Map
(1, "a")                       // 튜플
0..10   0..=10                 // 범위 (끝 제외 / 끝 포함)
```

**타입이 있는 문자열 리터럴** (P7) — 보간 값이 자동으로 안전하게 처리된다.
```aiol
url"https://api.example.com/search?q=${query}"     // query는 퍼센트 인코딩됨 → Url
url"${base}/search?q=${query}"                    // 맨 앞의 Url 값(base)은 그대로, 나머지는 인코딩
sql"SELECT * FROM users WHERE id = ${id}"          // id는 바인딩 파라미터가 됨 → Sql
```

---

## 4. 바인딩과 기본 타입

### 4.1 바인딩 (P3, P5)
```aiol
let name = "kim"        // 불변 (기본)
var count = 0           // 가변 (지역 변수만)
const MAX_ITEMS: Int = 100   // 컴파일 타임 상수 (모듈 최상위)
```
- **전역 가변 변수 없음.** 모듈 최상위에는 `const`만 허용.
- **같은 함수 안에서 이름 재선언(shadowing) 금지.** 모든 지역 이름이 함수 내에서 유일 → 검색·치환이 안전하다.

### 4.2 기본 타입
| 타입 | 설명 |
|---|---|
| `Int` | 64비트 부호 정수. **오버플로는 항상 검사**(패닉). 의도적 순환은 `a.wrapping_add(b)` |
| `Float` | 64비트 부동소수 |
| `Decimal` | 정확한 10진수(임의 정밀도). **가격·금액은 Decimal** (Float 금액 필드는 경고 W2002). `+ - *`는 정확, `/`는 소수 20자리에서 반올림(0에서 먼 쪽), 소수 자릿수는 최대 30. 값은 자릿수를 유지(`2.50d` → `"2.50"`)하지만 비교는 값으로(`2.5d == 2.50d`). Decimal이 기대되는 곳의 Int 리터럴은 Decimal(`price * 2`), Float와 섞으면 에러 + `1.5d` 자동 수정 |
| `Bool` | `true` / `false` |
| `Str` | 불변 UTF-8 문자열. **`len()` 없음** — 모호하므로 `byte_len()` / `char_count()`로 명시 |
| `Bytes` | 바이트 배열(불변). `b[i]`·`a + b`·`slice`·`uint_be`/`uint_le`, `fs.read_bytes`·`http` 응답·`Reply.body_bytes`, JSON에선 base64 |
| `()` | 유닛 (반환값 없음) |

- **암묵적 형변환 없음.** `Int` + `Float`는 에러. `x.to_float()`처럼 명시. (예외: `T` → `T?` 승격만 허용)
- 크기 지정 숫자(`I8`~`I64`, `U8`~`U64`, `F32`)는 `std.num`에서 성능·FFI 용도로 제공.

---

## 5. 복합 타입

### 5.1 레코드 (구조체)
```aiol
pub type Point = { x: Float, y: Float }      // 한 줄일 땐 쉼표

pub type User = {                             // 여러 줄일 땐 줄바꿈
  id: Int
  name: Str
  tags: List<Str> = []                        // 기본값
}

let p = Point { x: 1.0, y: 2.0 }
let u = User { id, name }                     // 필드 이름 = 변수 이름이면 생략
let u2 = User { ...u, name: "lee" }           // 복사 + 일부 변경
```

### 5.2 열거형 (대수적 데이터 타입)
```aiol
pub enum Shape {
  Circle(radius: Float)
  Rect(w: Float, h: Float)
  Empty
}
pub enum Filter { All, Active, Done }

let s = Shape.Circle(radius: 2.0)
let f: Filter = .Active           // 기대 타입을 알면 타입 이름 생략 가능
```

### 5.3 Optional — null 대신 (P3)
```aiol
let nick: Str? = none
let shown = nick ?? "익명"                   // 기본값
let len = user.profile?.bio?.char_count()   // 옵셔널 체이닝 → Int?

if let n = nick {                            // 값이 있을 때만
  io.print(n)
}

let n = nick else { return }                 // 없으면 조기 탈출 (let-else)

match nick {                                 // match에서는 none과 내부 값 패턴을 바로 사용
  none => "익명"
  n => n
}
```
- `T` 값은 `T?` 자리에 그대로 넣을 수 있다. **이것이 언어의 유일한 자동 승격**이다.

### 5.4 컬렉션
| 타입 | 설명 |
|---|---|
| `List<T>` | 동적 배열. `list[i]`는 범위 밖이면 패닉, `list.get(i)`는 `T?` |
| `Map<K, V>` | **삽입 순서 유지**(순회 결과가 항상 같음 → 테스트 재현성) |
| `Set<T>` | 삽입 순서 유지 |

모든 컬렉션은 **값 의미론**이다(10장). 대입하면 논리적으로 복사되고, 실제 복사는 필요할 때만 일어난다.

### 5.5 검증된 타입 (Refined newtype) (P7)
```aiol
pub type Email = Str where self.contains("@")
pub type Port = Int where self >= 1 and self <= 65535

let e = Email.parse(input)?        // Result<Email, ValidationError> (자동 생성)
let p: Port = 8080                 // 리터럴은 컴파일 타임에 검증
```
- `Email`은 `Str`처럼 읽을 수 있지만, `Str`을 `Email` 자리에 넣을 수는 없다. 검증 안 된 데이터가 도메인 안으로 들어오지 못한다.

---

## 6. 함수와 메서드

### 6.1 함수
```aiol
pub fn greet(name: Str, loud: Bool = false) -> Str {
  let msg = "안녕, ${name}"
  if loud { msg.to_upper() } else { msg }     // 마지막 식이 반환값
}

greet("kim")
greet("kim", loud: true)        // 이름 있는 인자
```
- **공개(`pub`) 함수: 파라미터·반환 타입·효과 명시 필수.** 비공개 함수: 반환 타입과 효과 추론 허용. (P4) → "공개 경계에서는 명시, 내부에서는 추론"
- **함수 오버로딩 없음.** 같은 이름은 하나. 기본값 파라미터로 대체. (P2)
- **`Bool` 리터럴을 위치 인자로 넘기면 에러.** `greet("kim", true)` ✗ → `greet("kim", loud: true)` ✓ (자동 수정안 제공)
- `return`은 조기 반환에만 사용.

### 6.2 클로저
```aiol
let double = |x| x * 2
list.map(|x| x * 2).filter(|x| x > 10)
button_action(|| io.print("클릭"))
let add = |a: Int, b: Int| -> Int { a + b }
```

### 6.3 메서드
```aiol
impl User {
  pub fn display(self) -> Str { "${self.name} (#${self.id})" }
  pub fn add_tag(mut self, tag: Str) { self.tags.push(tag) }   // var 수신자에만 호출 가능
  pub fn guest() -> User { User { id: 0, name: "guest" } }     // 정적 함수: User.guest()
}
```
- 메서드는 **해당 타입의 `impl` 블록 또는 interface 구현에서만** 정의된다. 확장 함수·UFCS 없음 → "이 메서드 어디 있지?"의 답이 항상 정해져 있다. (P5)

### 6.4 가변 인자 전달은 호출부에서도 표시 (P3)
```aiol
fn shuffle(mut deck: List<Card>) uses rand { ... }

var deck = new_deck()
shuffle(mut deck)        // 호출부에 mut가 보여야 함 → 읽는 쪽이 "deck이 바뀐다"를 바로 앎
```

### 6.5 연산자
- 산술 `+ - * / %`, 비교 `== != < <= > >=`, 논리 `and or not`, 옵셔널 `?? ?.`, 에러 전파 `?`, 패턴 검사 `is`.
- 논리 연산은 단어(`and`/`or`/`not`)만. `&&`/`||`/`!` 없음 → `||`(빈 클로저)와의 모호성 제거.
- 비트 연산은 메서드(`a.bit_and(b)`, `a.shl(2)`). 일반 앱 코드에서 드물고, 기호 충돌을 없앤다.
- **사용자 정의 연산자 없음.** 기존 연산자만 표준 interface(`Add`, `Mul`, `Eq`, `Ord` 등) 구현으로 확장 가능.

---

## 7. 에러 처리 (P3, P4, P6)

### 7.1 Result와 `?`
```aiol
pub fn parse_port(s: Str) -> Result<Port, ParseError> {
  let n = Int.parse(s)?              // 실패하면 즉시 Err 반환
  Port.parse(n).map_err(|_| ParseError.OutOfRange(n))
}
```
- **예외(throw/catch) 없음.** 실패 가능성은 반드시 반환 타입에 드러난다.
- **`Result`를 무시하면 컴파일 에러.** 정말 무시하려면 `let _ = ...`로 명시.
- `match`는 **완전성 검사**: 모든 경우를 처리하지 않으면 에러, 수정안으로 빠진 분기를 생성해준다.

### 7.2 에러 유니온 — 변환 보일러플레이트 제거
```aiol
pub fn load_config(path: RelPath) -> Result<Config, fs.Error | json.DecodeError> uses fs {
  let text = fs.read_text(path)?      // fs.Error → 유니온으로 자동 확장
  Ok(json.decode(text)?)              // json.DecodeError → 유니온으로 자동 확장
}
```
- `?`는 에러 타입이 호출자 에러 유니온의 **멤버**일 때만 자동 확장된다. 그 외에는 `map_err`로 명시 변환. (숨은 변환 규칙 없음)
- 호출자는 `match`로 유니온의 각 멤버를 구분해 처리할 수 있다.

### 7.3 패닉 — 버그 전용
```aiol
panic("도달하면 안 됨")
assert(list.is_empty() == false)
```
패닉은 **프로그래머 버그**(범위 밖 인덱스, 오버플로, assert 실패)에만 쓴다. 복구 가능한 실패는 항상 `Result`.

---

## 8. 효과 시스템 (P4, P7, P8)

AIOL의 핵심 차별점이다. 함수가 **외부 세계에 하는 일(부작용)**을 시그니처에 `uses`로 선언한다.

### 8.1 내장 효과
| 효과 | 의미 | 예시 API |
|---|---|---|
| `io` | 표준 입출력, 로그 | `io.print`, `io.read_line` |
| `fs` | 파일 시스템 | `fs.read_text`, `fs.write` |
| `net` | 네트워크 클라이언트 | `http.get`, `ws.connect` |
| `serve` | 네트워크 서버 (포트 열기) | `http.listen`, `server.next`, `server.reply` |
| `time` | 현재 시각, 타이머, 대기 | `time.now`, `time.sleep` |
| `rand` | 난수 | `rand.int` |
| `env` | 환경변수, 명령행 인자 | `env.get`, `env.args` |
| `proc` | 하위 프로세스 실행 | `proc.run` |
| `storage` | 앱 로컬 저장소 (키-값/DB) | `storage.load`, `storage.save` |
| `ui` | 화면 렌더링 | `view` |
| `device.camera` / `device.location` / `device.notify` / `device.mic` | 기기 기능 | `camera.capture` |
| `ffi` | 외부 코드 호출 (안전성 경계) | `extern` 함수 |

### 8.2 규칙
1. **공개 함수·view는 사용하는 효과를 모두 선언.** 비공개 함수는 추론. (`uses`가 없으면 순수 함수)
2. 효과 E를 쓰는 함수를 호출하려면 호출자도 E를 가져야 한다. 빠지면 에러 + "`uses net` 추가" 수정안.
3. **고차 함수는 효과 투명**: `list.map(f)`는 `f`의 효과를 그대로 호출자에게 전파한다. 별도 표기 불필요.
4. **패키지 권한 상한선**: `aiol.toml`의 `[capabilities] allow`에 없는 효과는 앱 어디에서도 쓸 수 없다. AI가 몰래 `net`을 추가하면 빌드가 멈추고 사람이 매니페스트를 승인해야 한다. 의존 패키지도 자기 효과를 선언하며, 상한선을 넘으면 설치 거부 → **공급망 공격 방어**.
   - **경로·호스트 단위 상한선**: `[capabilities.fs] read = ["public"]`, `write = ["out"]`(시작 폴더 기준 또는 절대 경로)와 `[capabilities.net] hosts = ["localhost", "*.example.org"]`를 쓰면 런타임이 그 밖을 막는다. 경로는 `.`·`..`·심볼릭 링크를 운영체제와 같은 방식으로 푼 뒤 비교해서 `public/../secret`도, `public/` 안에서 밖을 가리키는 링크도 `Err(Denied(path))`(`fs.exists`는 false). `[capabilities.fs]`가 있으면 거기 없는 폴더는 전부 막히고, `write` 폴더는 읽기도 된다. 호스트는 libcurl(Windows는 WinHTTP, JS는 WHATWG `URL`)이 실제로 접속할 이름으로 비교하고, 리다이렉트는 런타임이 한 단계씩 따라가며 매 단계 검사한다: 막힌 호스트에는 요청이 하나도 가지 않고 `Err(http.Error.Denied(host))`. 프로그램 로직에 경로 검사 버그가 있어도 매니페스트가 최후의 벽이 된다. 한계: 검사와 실제 접근 사이에 다른 프로세스가 파일을 바꾸는 경쟁은 막지 못하고, Windows는 링크·정션을 풀지 않는다(`..`만 처리). 브라우저에선 리다이렉트를 볼 수 없어서 호스트를 제한한 프로그램은 리다이렉트를 거절한다.
5. **타깃 호환성 검사**: 빌드 타깃이 지원하지 않는 효과를 쓰면 컴파일 에러(예: `web` 타깃에서 `proc`). 에러에는 문제의 호출 경로가 포함된다. ([04-platform-targets.md](04-platform-targets.md))
6. **권한 자동 생성**: `device.camera`를 쓰면 Android `CAMERA` 권한과 iOS `NSCameraUsageDescription`이 자동으로 매니페스트에 들어간다.
7. **테스트에서 교체 가능**: 각 효과는 표준 interface로 구현되어 있고, 테스트에서 가짜 구현으로 바꿀 수 있다 → DI 프레임워크가 필요 없다.

```aiol
test "fetch_user는 404를 NotFound로 바꾼다" {
  with net = FakeNet.respond(404, "") {
    expect fetch_user(7) is Err(LoadError.NotFound(7))
  }
}
```

### 8.3 async/await 키워드 없음 (P2, P3)
`net`, `fs`, `time`, `storage`, `device.*`, `proc` 효과는 **중단 가능(suspendable)** 효과다.
컴파일러는 효과 정보로 "이 함수가 중단될 수 있는가"를 이미 정확히 알기 때문에, **async 표시를 컴파일러가 자동으로 처리**한다.
- 웹(JS) 백엔드: 해당 함수에 `async`/`await`를 자동 삽입.
- 네이티브 백엔드: 코루틴 스케줄러 위에서 실행.

→ 개발자(=AI)는 동기 코드처럼 쓰고, 함수 색깔(async 전염) 문제와 `await` 누락 버그가 사라진다.

---

## 9. 인터페이스와 제네릭

### 9.1 인터페이스 (상속 대신) (P3, P5)
```aiol
pub interface Area {
  fn area(self) -> Float
  fn describe(self) -> Str { "넓이 ${self.area()}" }   // 기본 구현 허용
}

impl Area for Shape {
  fn area(self) -> Float {
    match self {
      Circle(radius) => PI * radius * radius
      Rect(w, h) => w * h
      Empty => 0.0
    }
  }
}
```
- **클래스 상속 없음.** 동작 공유는 interface + 조합으로만.
- 동적 디스패치가 필요하면 `any Area` 타입을 쓴다: `let shapes: List<any Area> = [...]`

### 9.2 제네릭
```aiol
pub fn largest<T: Ord>(items: List<T>) -> T? { ... }
pub fn index_by<T, K: Hash + Eq>(items: List<T>, key: fn(T) -> K) -> Map<K, T> { ... }
```
- 제네릭 함수는 **단형화(monomorphization)**되어 런타임 비용이 없다.
- 타입은 인자나 기대 타입(변수 주석, 반환, 매개변수)으로 추론한다. 제네릭 **함수**는 `json.decode<Store>(text)`처럼 타입 인자를 직접 받을 수도 있다(Rust·TS 습관, 사용자 결정 2026-12-11). 함수 이름 바로 뒤 `<...>(`일 때만 타입 인자로 읽고, 그 밖의 `<`는 비교다. 타입·리터럴(`Map<Str, Int>.new()`, `[:]`)은 여전히 변수에 타입을 적는다.

### 9.3 자동/명시 derive (P3)
- 레코드·enum은 모든 필드가 지원하면 `Eq`, `Hash`, `Show`(문자열 표현)를 **자동 구현**한다.
- 그 외는 명시: `@derive(Json, Ord, Default)`.
- derive 목록은 **컴파일러에 고정**되어 있다. 사용자 정의 매크로는 없다.

---

## 10. 메모리 모델 — GC도 borrow checker도 없이 (P6, 실행 성능)

### 10.1 값 의미론
모든 타입(레코드, enum, 컬렉션, 문자열)은 **값처럼 동작**한다. `let b = a` 후 `b`를 바꿔도 `a`는 안 바뀐다.
→ "누가 이 리스트를 몰래 바꿨지?" 같은 앨리어싱 버그가 원천적으로 없다. 순환 참조도 만들어지지 않는다.

### 10.2 Perceus 참조 카운팅
- 컴파일러가 **참조 카운트 증감을 컴파일 타임에 정밀하게 삽입**하고, 마지막 사용 지점에서 즉시 해제한다(GC 일시정지 없음).
- 참조가 하나뿐인(유일한) 값을 수정하면 **복사 없이 제자리 수정**(in-place reuse)한다.
  → "함수형처럼 안전하게 쓰고, 명령형처럼 빠르게 돈다."
- 개발자는 수명(lifetime)을 전혀 신경 쓰지 않는다. borrow checker와 싸우는 수정 루프가 없다.
- 근거: Koka, Lean 4가 사용하는 방식 (Reinking et al., "Perceus: Garbage Free Reference Counting with Reuse", PLDI 2021).

### 10.3 공유 가변 상태가 꼭 필요할 때
- 단일 태스크 내: `Shared<T>` (명시적 참조 타입, 순환이 필요하면 `Weak<T>`).
- 태스크 간: `actor` (11장).
- 두 경우 모두 **타입 이름에 드러나므로** 검색으로 전부 찾을 수 있다.

---

## 11. 동시성 (P3, P7)

### 11.1 구조적 동시성
```aiol
pub fn load_dashboard(id: Int) -> Result<Dashboard, LoadError> uses net {
  scope {
    let user = spawn fetch_user(id)        // 동시에 시작
    let posts = spawn fetch_posts(id)
    Ok(Dashboard { user: user.join()?, posts: posts.join()? })
  }                                         // scope를 벗어나면 남은 태스크는 자동 취소
}
```
- `spawn`은 `scope` 안에서만 쓸 수 있다. 고아 태스크(누가 기다리는지 모르는 백그라운드 작업)가 생기지 않는다.
- 태스크 간에는 **값만** 전달된다(값 의미론이므로 데이터 경쟁 불가).

### 11.2 액터 — 공유 상태
```aiol
pub actor Counter {
  var count: Int = 0
  pub fn inc(mut self) { self.count += 1 }
  pub fn get(self) -> Int { self.count }
}
```
액터의 메서드는 한 번에 하나씩 실행된다. 락을 직접 다루지 않는다.

### 11.3 플랫폼별 실행
- 네이티브: 스레드 풀 위의 코루틴.
- 웹: 이벤트 루프 위의 Promise (CPU 병렬 작업은 이후 Web Worker로).

---

## 12. UI (P1, P8)

SwiftUI / Jetpack Compose와 비슷한 **선언형 UI**. 컴파일 결과는 가상 DOM 없는 **세밀 반응성**(Svelte/Solid 방식)이다.

### 12.1 view와 state
```aiol
use std.ui.{Column, Row, Text, TextField, Button, Checkbox}
use app.model
use app.model.{Filter, Todo}

pub view TodoApp() uses storage {
  state todos: List<Todo> = model.load_todos()
  state draft = ""
  state filter = Filter.All

  let shown = model.visible(todos, filter)  // state가 바뀌면 자동 재계산

  Column(gap: 12, padding: 16) {
    Text("할 일 (${shown.len()})", style: .Title)
    Row(gap: 8) {
      TextField(bind draft, placeholder: "무엇을 할까요?")
      Button("추가", on_click: || add())
    }
    for todo in shown key todo.id {         // key 필수 (빠지면 컴파일 에러)
      Row {
        Checkbox(checked: todo.done, on_change: |_| toggle(todo.id))
        Text(todo.title)
      }
    }
  }

  fn add() {
    let title = draft.trim()
    if title.is_empty() { return }
    todos.push(Todo { id: model.next_id(todos), title })
    draft = ""
    model.save_todos(todos)
  }

  fn toggle(id: Int) { ... }
}
```
| 요소 | 의미 |
|---|---|
| `view` | UI를 그리는 함수. 효과 `ui`를 암묵적으로 가진다 |
| `state` | 반응형 상태. 값이 바뀌면 그 값을 읽는 부분만 갱신 |
| `let` (view 안) | 파생 값. 의존하는 state가 바뀌면 자동 재계산 |
| `bind x` | 양방향 바인딩 (입력 필드 ↔ state) |
| `for ... key ...` | 반복 렌더링. **key 필수** (React에서 AI가 자주 빼먹는 것) |
| 뒤따르는 블록 `{ ... }` | 컴포넌트의 `content` 파라미터 (자식 뷰). 인자가 없으면 `Row { ... }`처럼 괄호 생략 |
| view 안 `fn` | view 맨 위 수준에 선언. state를 바꿀 수 있고 클로저(`on_click: \|\| add()`)가 부른다 |

- 뷰는 view 본문과 그 안 뷰들의 `{ ... }` 자식 블록에서만 그린다. 함수·클로저에서 뷰를 부르면 E2026.
- 그리는 `for`에 `key`가 없으면 E2025, `bind`가 state가 아니거나 파라미터가 `Binding<T>`가 아니면 E2027.
- 구현(3a): view의 값 파라미터는 호출자가 thunk로 넘겨서, 자식이 그 값을 효과 안에서 읽으면 호출자의 state 변화를 따라간다. 그리는 `if`/`match`는 읽은 값이 바뀌면 그 분기만 다시 그리고, 키 리스트는 키와 값이 같은 항목의 위젯을 그대로 둔다.

### 12.2 비동기 로딩: `task`
```aiol
pub view WeatherCard(city: Str) uses net {
  state result: Result<Weather, LoadError>? = none

  task(city) {                       // 마운트 시 실행, city가 바뀌면 재실행, 언마운트 시 취소
    result = fetch_weather(city)
  }

  match result {
    none => Spinner()
    Ok(w) => Text("${city}: ${w.temp_c}°C")
    Err(e) => Text("불러오기 실패: ${e}", color: .Danger)
  }
}
```
- 구현(3b): `task`는 view 맨 위 수준에만 쓴다(아니면 E2026). 의존 값(`city`)을 읽어서 값이 바뀌면 다시 돌고, 새 실행이 시작되거나 view가 사라지면 이전 실행이 state에 쓰는 건 버려진다(늦게 온 응답이 화면을 덮지 않음). 진행 중인 요청 자체를 끊는 건 아직 아님.

### 12.3 스타일링 — 전역 CSS 없음 (P5)
- 스타일은 **타입이 있는 속성**으로만: `Text("안녕", style: .Title, color: .Primary)`, `Button("삭제", on_click: ..., style: .Danger)`.
- 색·크기는 테마 토큰(`Color`: `Default Muted Primary Danger Success`, `TextStyle`: `Body Title Caption`, `ButtonStyle`: `Default Primary Danger Plain`)만 쓴다. 라이트·다크 모드를 따라간다. 한 컴포넌트의 스타일 변경이 다른 곳에 새지 않는다.
- 반응형 레이아웃: `if screen.width > 600 { Row { ... } } else { Column { ... } }`

### 12.4 내비게이션 — enum 기반 라우팅
```aiol
pub enum Route {
  Home
  Detail(id: Int)
}

pub view Main() uses storage, net {
  state route = Route.Home
  Router(bind route) {
    match route {
      Home => HomePage(open: |id| route = .Detail(id: id))
      Detail(id) => DetailPage(id: id, route: bind route)
    }
  }
}
```
- 라우트는 그냥 view의 `state`다. 이동은 그 state를 바꾸는 것(`route = .Detail(id: 5)`), 하위 화면에는 `bind route`(`Binding<Route>`)나 클로저로 넘긴다. 새 문법 없이 state·bind 규칙 그대로.
- 웹에서는 주소(`#/`, `#/detail/5`: 첫 variant가 `/`, 나머지는 이름을 kebab-case로 + 필드 값)로 매핑돼서 새로고침·뒤로가기·링크가 된다. 모르는 주소면 지금 route로 되돌린다. 모바일에서는 스택 내비게이션으로 매핑할 예정.
- 라우트가 enum이므로 **없는 페이지로 이동하는 코드는 컴파일이 안 된다**.

### 12.5 접근성 기본값 (P7)
- 아이콘만 있는 `Button`은 `label` 인자가 필수(아이콘 버튼이 생길 때).
- `Image`는 `alt` 필수(장식용이면 `alt: none` 명시). 빠지면 E2005에 이유와 `alt: none` 안내.

---

## 13. 보안 타입 (P7)

| 타입 | 막는 것 | 사용법 |
|---|---|---|
| `Url` | URL 인젝션 | `url"https://x.com/search?q=${q}"` — 보간 값 자동 인코딩 |
| `Sql` | SQL 인젝션 | `db.query(sql"SELECT * FROM t WHERE id = ${id}")` — 보간 값은 바인딩 파라미터 |
| `Html` | XSS | UI의 `Text`는 항상 이스케이프. 원시 HTML은 `Html.unsafe_raw(s)`만 가능 |
| `RelPath` | 경로 탈출(`../`) | `base.join(user_input)?` — 기준 디렉터리 밖이면 `Err` |
| `Secret<T>` | 시크릿 노출 | 출력/로그/JSON 직렬화 시 `***`. 실제 값은 `.expose()`로만 |

- 문자열(`Str`)을 `Sql`/`Url`/`Html`로 직접 바꾸는 방법은 `unsafe_` 접두어 함수뿐이다.
- `aiol audit`은 모든 `unsafe_*` 호출, `ffi` 효과, 권한 상한선 변경을 한 번에 보여준다 → 사람이 리뷰할 지점이 명확해진다.

---

## 14. 테스트·계약·문서 (P6, P9)

### 14.1 인라인 테스트
```aiol
test "visible은 완료된 항목만 거른다" {
  let items = [Todo { id: 1, title: "a" }, Todo { id: 2, title: "b", done: true }]
  expect visible(items, .Done).len() == 1
}
```
- `expect`가 실패하면 **하위 식의 값까지 전부 출력**한다(power assert). AI가 디버깅 로그를 따로 넣을 필요가 없다.
- 테스트 본문에서 `?`를 쓰면 `Err`는 테스트 실패로 처리된다.

### 14.2 속성 기반 테스트
```aiol
test "두 번 뒤집으면 원래대로" for (xs: List<Int>) {
  expect xs.reverse().reverse() == xs
}
```
`for (...)`가 붙은 테스트는 입력을 자동 생성해 수백 번 실행하고, 실패하면 최소 반례로 축소한다.

### 14.3 계약
```aiol
pub fn clamp(x: Int, lo: Int, hi: Int) -> Int
  requires lo <= hi
  ensures |r| r >= lo and r <= hi
{
  if x < lo { lo } else if x > hi { hi } else { x }
}
```
- 디버그/테스트 빌드에서 검사, 릴리스에서는 제거(옵션으로 유지 가능).
- 속성 기반 테스트의 입력 생성기가 `requires`를 만족하는 입력만 만든다.

### 14.4 결정적 테스트
`time`, `rand`가 효과이므로 테스트는 기본적으로 고정 시계·고정 시드를 쓴다. **같은 테스트는 항상 같은 결과.**

### 14.5 실행되는 문서
`///` 문서 주석 안의 ```` ```aiol ```` 예제는 `aiol test`가 실행한다. 문서와 코드가 어긋나지 않는다.

---

## 15. 플랫폼 분기와 FFI

### 15.1 플랫폼 분기 (가급적 쓰지 않음)
```aiol
@target(web)
fn open_link(url: Url) uses ui { browser.open(url) }

@target(windows, linux, android, ios)
fn open_link(url: Url) uses proc { system.open(url) }
```
- 컴파일러는 **각 타깃에 정확히 하나의 정의가 있고 시그니처가 같은지** 검사한다.
- 대부분은 표준 라이브러리가 플랫폼 차이를 흡수하므로 앱 코드에서 분기할 일이 거의 없어야 한다.

### 15.2 FFI (탈출구)
```aiol
extern "c" fn sqlite3_libversion() -> CStr uses ffi
extern "js" fn alert(msg: Str) uses ffi          // web 타깃 전용
```
- FFI는 항상 `ffi` 효과를 가지며 `aiol audit`에 표시된다.
- `extern "c"`는 네이티브 타깃(및 이후 WASM)에서, `extern "js"`는 웹 타깃에서만 유효. 타깃 검사가 자동 적용된다.

---

## 16. 의도적으로 없는 것

| 없는 기능 | 이유 |
|---|---|
| null | 런타임 버그 1순위 → `T?` |
| 예외 (throw/catch) | 숨은 제어 흐름 → `Result` |
| 클래스 상속 | 비지역적 의미 → interface + 조합 |
| 사용자 정의 매크로 / 데코레이터 / 런타임 리플렉션 | 보이는 코드 ≠ 실행되는 코드 |
| 암묵적 형변환 | 예측 불가 → 명시 변환 |
| 함수 오버로딩 | 어떤 함수가 불리는지 모호 → 기본값 파라미터 |
| 사용자 정의 연산자 | 의미 추측 불가 |
| 전역 가변 변수 | 비지역적 상태 → state / actor |
| 와일드카드 import, 순환 import | 출처 불명, 국소 추론 불가 |
| 같은 함수 내 shadowing | 부분 편집 시 모호 |
| 의미 있는 들여쓰기 | 부분 편집 시 공백 실수 |
| `async`/`await` 키워드 | 효과에서 자동 추론 |
| `Str.len()` | 바이트 수인지 글자 수인지 모호 |
| 포매터·린터 설정 | 설정이 다르면 스타일이 갈린다 |
| `&&` `||` `!` | `and` `or` `not` 하나로 통일 |

---

## 17. 미결 사항 (Open Questions)

| # | 질문 | 현재 기울기 |
|---|---|---|
| Q1 | 세미콜론 없는 문장 구분의 경계 사례(여러 줄 식) | Go/Kotlin식 규칙 + 포매터가 정규화. EBNF 작성 시 확정 |
| Q2 | 사용자 정의 효과(algebraic effects) 허용 여부 | v1은 내장 효과만. 수요 보고 v2 검토 |
| Q3 | 앱 전역 상태 모델 (`store` 선언?) | 결정(12-26, 3b): 새 문법 없이 상태는 view(보통 `Main`)에 두고 `bind`·인자로 내려준다. UI 벤치 과제에서 넘기는 게 마찰로 나오면 `store`를 다시 검토 |
| Q4 | 문자열 보간 `{}`가 JSON 등과 충돌 | 해결: 보간은 `${expr}`, 중괄호는 그냥 글자. 1차 비교에서 에이전트가 `"(a[b]{c})"`의 `{c}`를 보간으로 만든 사고 이후 변경. `{지역변수}`는 W2004로 `${}` 수정안 |
| Q5 | 숫자 타입 세분화 범위 | 기본 `Int`/`Float`/`Decimal`, 나머지는 `std.num` |
| Q6 | `Float`의 `==`(NaN 처리) | IEEE 동치 + 린트 경고 검토 |
| Q7 | 비공개 함수 효과 추론 시 에러 메시지 위치 | 최초 발생 지점 + 호출 경로 표시 |

다음 문서: [03-compiler-architecture.md](03-compiler-architecture.md)
