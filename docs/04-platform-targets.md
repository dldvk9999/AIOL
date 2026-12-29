# 04. 플랫폼 타깃 설계

> "이걸 웹사이트로 만들어줘" → `aiol build --target web`
> "이걸 윈도우 프로그램으로 만들어줘" → `aiol build --target windows`
>
> 앱 코드는 그대로, **타깃만 바뀐다** (P8).

---

## 1. 타깃 개념

| 축 | 값 |
|---|---|
| **타깃 플랫폼** | `windows`, `linux`, `web`, `android`, `ios` (+ 보너스 `macos`) |
| **앱 종류** | `cli` (콘솔), `app` (GUI), `server` (HTTP 서버), `lib` (라이브러리) |
| **아키텍처** | 기본값 자동 선택. 필요 시 `--target linux-arm64`, `windows-x64` 등 |

앱 종류는 진입점으로 자동 판별한다.
- `src/main.aiol`에 `pub fn main()` → `cli` (서버 API를 쓰면 `server`)
- `src/main.aiol`에 `pub view Main()` → `app`

---

## 2. 타깃 매트릭스

| 타깃 | 산출물 | 코드 경로 | GUI 호스트 (Phase 3~4) | 필요한 툴체인 | 빌드 머신 |
|---|---|---|---|---|---|
| **Windows** | `.exe` (+ 설치 파일은 이후) | C 백엔드 → clang/zig cc (x86_64-windows) | WebView2 (Edge) 셸 | zig cc (자동 다운로드) | Windows / Linux / macOS |
| **Linux** | ELF 바이너리 (CLI는 musl 정적 링크 가능), 이후 AppImage/.deb | C 백엔드 → clang/zig cc | GTK + WebKitGTK 셸 | zig cc | Linux / macOS / Windows |
| **Web** | `dist/` (index.html, app.js, 에셋, 필요 시 .wasm) | JS 백엔드 (+ C→WASM, Phase 5) | 브라우저 | 없음 (내장) | 어디서나 |
| **Android** | `.apk` / `.aab` | JS(UI) + C→NDK `.so`(선택) | Kotlin Activity + WebView | Android SDK + NDK (`aiol doctor`가 설치 안내) | Windows / Linux / macOS |
| **iOS** | Xcode 프로젝트 → `.ipa` | JS(UI) + C→arm64-apple-ios 정적 라이브러리(선택) | Swift + WKWebView | Xcode | **macOS 필수** (Apple 정책) |
| macOS (보너스) | `.app` | C 백엔드 | WKWebView 셸 | Xcode CLT | macOS |

---

## 3. 앱 종류별 빌드 전략

### 3.1 CLI / 서버 — 가장 빠른 경로
- 전부 **C 백엔드 → 네이티브 바이너리**. 런타임 의존성 없는 단일 파일.
- 실행 성능 목표: Go와 같은 급. (값 의미론 + 단형화 + GC 없음)

### 3.2 GUI 앱 — 단계적 전략
UI는 "하나의 언어로 모든 플랫폼"에서 가장 어려운 부분이다. 선택지를 비교했다.

| 방식 | 예 | 장점 | 단점 |
|---|---|---|---|
| 자체 렌더러 | Flutter | 모든 플랫폼에서 픽셀 단위 동일 | 렌더링 엔진 직접 구현 = 거대한 작업량, 네이티브 느낌 부족 |
| 네이티브 위젯 매핑 | React Native | 진짜 네이티브 UI | 플랫폼마다 어댑터 구현, 동작 차이 |
| 시스템 WebView | Tauri, Capacitor | 렌더러 하나(DOM)만 구현하면 5개 플랫폼 커버, 작은 용량(시스템 WebView 재사용) | 네이티브 대비 성능·느낌 열세 |

**결정: Phase 3~4는 시스템 WebView, Phase 5에서 네이티브 위젯 렌더러 추가.**
핵심은 UI 코드가 **HTML/CSS를 직접 노출하지 않는 추상 컴포넌트**(`Column`, `Text`, `Button`)라는 점이다. 그래서 나중에 렌더러만 갈아끼우면 앱 코드는 그대로 네이티브 UI가 된다.

```mermaid
flowchart TB
  subgraph APP["AIOL 앱 코드 (플랫폼 중립)"]
    V["view / state"] --> UIR["UI IR<br/>뷰 트리 + 반응성 그래프"]
    L["로직 함수"]
  end
  UIR --> DOM["DOM 렌더러<br/>(Phase 3)"]
  UIR -.-> NAT["네이티브 위젯 렌더러<br/>(Phase 5)"]
  DOM --> BR["브라우저 (web)"]
  DOM --> WV["시스템 WebView 셸"]
  WV --> W1["WebView2 · Windows"]
  WV --> W2["WebKitGTK · Linux"]
  WV --> W3["Android WebView"]
  WV --> W4["WKWebView · iOS"]
  NAT -.-> N1["Android Views / Compose"]
  NAT -.-> N2["UIKit / SwiftUI"]
  NAT -.-> N3["WinUI · GTK"]
  L --> BRG["capability 브리지"]
  BRG --> HOST["호스트 셸의 네이티브 API<br/>파일 · 알림 · 카메라 · 위치"]
```

### 3.3 GUI 앱의 코드 배치 (Phase 3~4)
- view와 로직은 **JS 백엔드로 컴파일**되어 WebView 안에서 실행된다.
- 브라우저에 없는 기능(`fs`, `device.*`, `proc` 등)은 **capability 브리지**를 통해 호스트 셸이 네이티브로 처리한다.
- 무거운 연산 모듈은 Phase 5부터 C→WASM 또는 C→네이티브 `.so`로 분리 가능(`@native` 모듈 표시).

---

## 4. Capability 브리지

WebView 안의 앱 코드가 호스트의 네이티브 기능을 호출하는 통로.

```
[WebView: app.js]                         [호스트 셸: C / Kotlin / Swift]
fs.read_text(path)
  └─ bridge.call("fs.read_text", {path}) ──JSON──▶ 권한 확인 → 네이티브 파일 읽기
                                          ◀──JSON── { ok: "..."} 또는 { err: {...} }
```
- 모든 브리지 호출은 **중단 가능 효과**이므로 언어 차원에서 자동으로 비동기 처리된다(사용자는 신경 쓸 필요 없음).
- 호스트는 매니페스트의 `[capabilities] allow`에 있는 효과만 노출한다. WebView에 악성 스크립트가 주입돼도 허용 목록 밖의 기능은 호출 불가.
- 브리지 메시지 스키마는 컴파일러가 효과 정의에서 자동 생성 → 셸 4종과 앱 코드가 항상 일치.

---

## 5. 효과 × 타깃 지원 표

컴파일러의 타깃 호환성 검사가 이 표를 사용한다.
(◎ 네이티브 지원 / ○ 브리지·대체 구현 / △ 제한적 / × 미지원 → **컴파일 에러**)

| 효과 | Windows | Linux | Web | Android | iOS | 비고 |
|---|---|---|---|---|---|---|
| `io` | ◎ | ◎ | △ | △ | △ | 웹·모바일은 콘솔/로그 출력만 (stdin 없음) |
| `fs` | ◎ | ◎ | △ | ○ | ○ | 웹: 파일 선택 대화상자 + OPFS만. 모바일: 앱 샌드박스 |
| `net` | ◎ | ◎ | ○ | ◎ | ◎ | 웹: fetch 기반 (CORS 제약) |
| `serve` | ◎ | ◎ | × | △ | × | 포트 열기 |
| `time` | ◎ | ◎ | ◎ | ◎ | ◎ | |
| `rand` | ◎ | ◎ | ◎ | ◎ | ◎ | 암호학적 난수는 `rand.secure` |
| `env` | ◎ | ◎ | × | × | × | 환경변수·명령행 인자 |
| `proc` | ◎ | ◎ | × | × | × | 하위 프로세스 |
| `storage` | ◎ | ◎ | ◎ | ◎ | ◎ | 웹: IndexedDB, 네이티브: SQLite/파일 |
| `ui` | ○ | ○ | ◎ | ○ | ○ | Phase 3~4는 WebView 셸 |
| `device.notify` | ○ | ○ | △ | ◎ | ◎ | 웹: 브라우저 권한 필요 |
| `device.camera` | △ | △ | ○ | ◎ | ◎ | 웹: getUserMedia |
| `device.location` | △ | △ | ○ | ◎ | ◎ | |
| `device.mic` | △ | △ | ○ | ◎ | ◎ | |
| `ffi` (`extern "c"`) | ◎ | ◎ | × (Phase 5: WASM) | ◎ | ◎ | |
| `ffi` (`extern "js"`) | × | × | ◎ | × | × | |

△는 컴파일은 되지만 **경고**를 낸다(예: 웹에서 `io.read_line`). ×는 **에러**.

---

## 6. 권한 자동 매핑

효과를 쓰면 플랫폼 매니페스트가 자동으로 만들어진다. AI가 `AndroidManifest.xml`이나 `Info.plist`를 직접 만질 일이 없다.

| 효과 | Android | iOS |
|---|---|---|
| `net` | `android.permission.INTERNET` | (불필요, ATS 기본 정책 적용) |
| `device.camera` | `android.permission.CAMERA` | `NSCameraUsageDescription` |
| `device.location` | `android.permission.ACCESS_FINE_LOCATION` | `NSLocationWhenInUseUsageDescription` |
| `device.mic` | `android.permission.RECORD_AUDIO` | `NSMicrophoneUsageDescription` |
| `device.notify` | `android.permission.POST_NOTIFICATIONS` (Android 13+) | 런타임 권한 요청 코드 자동 삽입 |

iOS는 권한 사용 이유 문구가 필수다. `aiol.toml`에 없으면 **컴파일 에러** + 수정안:
```toml
[permissions.usage]
camera = "프로필 사진을 촬영하기 위해 카메라를 사용합니다."
```

---

## 7. 플랫폼별 상세

### 7.1 Windows
- CLI: 콘솔 서브시스템 `.exe`. `zig cc`로 Linux에서도 크로스 컴파일.
- GUI(3d 완료): `view Main` 앱은 Win32 창 + WebView2. 셸은 C 파일 하나(`compiler/runtime/shell/webview2.c`)이고 웹 빌드를 exe 안에 바이트로 넣어서 `https://aiol.localhost/`로 메모리에서 서빙. WebView2 SDK 없이 빌드됨: 쓰는 COM 메서드는 슬롯 번호로 부르고(SDK 헤더와 대조함), 런타임은 SDK 로더처럼 EdgeUpdate 레지스트리에서 찾음(옆에 `WebView2Loader.dll`이 있으면 그걸 씀). 그래서 Linux에서 zig로 크로스 빌드 가능. WebView2 런타임은 Windows 11과 최신 Windows 10에 기본 포함이고, 없으면 다운로드 주소를 띄움. 저장소는 `%LOCALAPPDATA%\<app id>\storage\`.
- 이후: 코드 서명(signtool), MSIX/설치 프로그램.

### 7.2 Linux
- CLI: glibc 동적 링크 또는 **musl 정적 링크**(어느 배포판에서나 실행).
- GUI(3d 완료): GTK3 + WebKitGTK 4.1 창(`compiler/runtime/shell/gtk.c`). 웹 빌드를 `aiol://app/` 스킴으로 메모리에서 서빙. Linux에서만 빌드(`sudo apt install libwebkit2gtk-4.1-dev pkg-config`). 저장소는 `~/.local/share/<app id>/storage/`. `AIOL_SHELL_SNAPSHOT=out.png`(+`AIOL_SHELL_EVAL`)로 화면 캡처 후 종료(테스트용), `AIOL_DEVTOOLS=1`로 개발자 도구.
- 이후: AppImage, `.deb`, Flatpak.

### 7.3 Web
- `aiol build --target web` → `dist/`
  ```
  dist/
  ├─ index.html
  ├─ app.[hash].js
  ├─ app.[hash].wasm     # Phase 5, 필요한 경우만
  └─ assets/
  ```
- `aiol run --target web`: 개발 서버 + 핫 리로드(state 유지).
- enum 라우트 → URL 자동 매핑, 정적 사이트 생성(SSG) 옵션은 이후.
- **풀스택 (Phase 6)**: `remote fn`으로 선언한 함수는 서버 타깃에서 HTTP 엔드포인트로, 웹 타깃에서 `fetch` 호출 스텁으로 자동 생성된다. API 연결 코드(라우트, 직렬화, 클라이언트)를 손으로 쓸 필요가 없다.
  ```aiol
  pub remote fn add_todo(title: Str) -> Result<Todo, ApiError> uses storage {
    ...   // 서버에서 실행
  }
  // 클라이언트 view에서는 그냥 호출: add_todo("우유 사기")?
  ```

### 7.4 Android
- 호스트 셸: 미리 만들어둔 Kotlin `Activity` + `WebView` + 브리지 구현.
- 패키징: Phase 4 초기에는 **Gradle 프로젝트를 생성해 빌드**(안정적), 이후 aapt2/d8/apksigner를 직접 호출하는 빠른 경로 추가.
- 서명 키: `aiol keys` 명령으로 생성·보관, 키 파일은 저장소 밖에 저장하고 경로만 `aiol.toml`에서 참조.

### 7.5 iOS
- 호스트 셸: Swift `UIViewController` + `WKWebView` + 브리지.
- `aiol build --target ios`: **Xcode 프로젝트 생성** → macOS에서는 `xcodebuild`로 시뮬레이터 빌드/`.ipa`까지 진행.
- 제약:
  - **macOS + Xcode 필수** (Apple 정책). Linux/Windows에서는 Xcode 프로젝트 생성까지만 가능 → CI의 macOS 러너 활용.
  - 배포에는 Apple Developer 계정·서명 필요.
  - App Store 심사 지침 4.2(최소 기능)는 웹사이트를 단순히 포장한 앱을 거절할 수 있다. 기기 기능 활용 + Phase 5 네이티브 렌더러로 대응.

---

## 8. 시나리오: "이걸 안드로이드 앱으로 만들어줘"

기존에 웹으로 만든 할 일 앱이 있다고 하자. AI가 하는 일:

```bash
aiol check --target android --json
```
1. 진단이 없으면 바로 빌드. 진단이 있으면(예: 웹 전용 `extern "js"` 사용) 진단의 수정안대로 표준 API로 교체하거나 `@target` 분기 추가.
2. 권한 문구가 필요하면 `aiol.toml`의 `[permissions.usage]` 추가 (진단이 정확히 알려줌).
3. 빌드:
   ```bash
   aiol build --target android
   ```
4. 결과: `dist/android/todo.apk`

**AI가 Kotlin, Gradle, AndroidManifest.xml을 전혀 몰라도 된다.** 그 지식은 호스트 셸 템플릿과 패키저 안에 한 번만 구현되어 있다.

---

## 9. 리스크와 대응

| 리스크 | 영향 | 대응 |
|---|---|---|
| WebView 기반 UI의 성능·네이티브 느낌 부족 | 모바일 체감 품질 | 컴파일된 세밀 반응성(가상 DOM 없음)으로 최소화, Phase 5 네이티브 렌더러 |
| iOS 빌드에 macOS 필요 | Linux/Windows 사용자 | Xcode 프로젝트 생성 + CI macOS 러너 가이드 |
| 웹의 파일시스템 제약 | 데스크톱 앱 이식 시 | 타깃 검사가 컴파일 시점에 알려주고, `storage`·파일 선택기 대안 제시 |
| 플랫폼 SDK 버전 변화 (Android API, iOS SDK) | 빌드 깨짐 | 호스트 셸을 언어와 분리된 템플릿으로 관리, `aiol doctor`로 점검 |
| 서명 키 관리 실수 | 보안 사고 | 키는 저장소 밖, `aiol audit`이 저장소 내 키 파일 탐지 |

다음 문서: [05-roadmap.md](05-roadmap.md)
