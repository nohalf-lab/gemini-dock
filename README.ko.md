<div align="center">

<img src="docs/assets/logo.png" alt="gemini-dock 로고" width="84" />

# gemini-dock

**에디터에 종속되지 않는 순수 Rust 네이티브 AI 사이드바 (~12 MB · Electron 제로) — Windows에서는 로그인 유지와 원클릭 스킬·규칙·`@파일` 바로 넣기를 지원하는 단일 창 내장 Gemini 웹, Linux에서는 깔끔한 `--app` 연동 모드, 그리고 언제든 전환 가능한 직접 실행(API·로컬 AI·CLI)까지 제공합니다.**

**[English](README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md) · [Español](README.es.md)**

[![CI](https://github.com/nohalf-lab/gemini-dock/actions/workflows/ci.yml/badge.svg)](https://github.com/nohalf-lab/gemini-dock/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/nohalf-lab/gemini-dock?display_name=tag)](https://github.com/nohalf-lab/gemini-dock/releases/latest)
[![Pure Rust](https://img.shields.io/badge/Built%20with-Pure%20Rust-orange.svg)](#소스에서-직접-빌드)
[![License: GPL-3.0-only](https://img.shields.io/badge/License-GPL--3.0--only-blue.svg)](LICENSE)
[![Zero Telemetry](https://img.shields.io/badge/Telemetry-Zero-brightgreen.svg)](#개인정보-google-약관-및-상표-고지)

</div>

---

> **릴리스 상태(정직 안내):** GitHub 릴리스 `v0.1.0`은 현재 **초안(draft)** 으로 잠겨 있어(미공개) `/releases/latest`와 릴리스 직접 다운로드 주소가 **404**를 반환합니다. 그동안은 [소스에서 직접 빌드](#소스에서-직접-빌드)나 Windows CI 아티팩트(**Actions → CI → `gemini-dock-windows-x86_64`**)를 사용하세요. 1줄 설치 스크립트는 릴리스가 공개되면 바로 동작합니다. [한계 및 알려진 제약](#한계-및-알려진-제약)도 읽어 주세요.

## 미리 보기

<div align="center">
  <img src="docs/screenshots/demo.gif" alt="gemini-dock 데모" width="880" />
</div>

<details open>
<summary><strong>5개 기본 내장 언어 화면 미리 보기</strong></summary>

| 한국어 | English | 日本語 | 简体中文 | Español |
| :---: | :---: | :---: | :---: | :---: |
| [한국어 보기](docs/screenshots/preview-ko.png) | [English 보기](docs/screenshots/preview-en.png) | [日本語 보기](docs/screenshots/preview-ja.png) | [简体中文 보기](docs/screenshots/preview-zh-CN.png) | [Español 보기](docs/screenshots/preview-es.png) |

![gemini-dock 한국어 작업 화면](docs/screenshots/preview-ko.png)

</details>

<details>
<summary><strong>라이트 테마, 컴팩트 사이드바, 2단 설정 및 연결·로그인 화면 보기</strong></summary>

| 라이트 테마 | 컴팩트 우측 사이드바 |
| :---: | :---: |
| <img src="docs/screenshots/preview-light.png" alt="라이트 테마 화면" width="440" /> | <img src="docs/screenshots/preview-sidebar.png" alt="컴팩트 우측 사이드바" width="260" /> |

| 2단 설정 대화상자 | 연결 및 로그인 설정 |
| :---: | :---: |
| <img src="docs/screenshots/preview-settings.png" alt="2단 설정 대화상자" width="440" /> | <img src="docs/screenshots/preview-login.png" alt="연결 및 로그인 설정" width="440" /> |

</details>

---

## 왜 단순 Gemini 데스크톱 래퍼보다 `gemini-dock`인가요?

시중의 단순 Gemini 데스크톱 래퍼는 로컬 프로젝트 연동 하나 없는 웹 탭 하나를 띄우려고 약 300 MB짜리 무거운 Electron 번들을 통째로 싣거나, 특정 IDE 한 곳에만 묶여 있습니다. **`gemini-dock`** 은 약 12 MB 단일 포터블 순수 Rust 실행 파일로, **단일 창 Gemini 웹**에 로컬 스킬, 규칙, 여러 드라이브의 `@파일` 코드, `git diff`, 시크릿 가드, 직접 실행 모드를 하나로 결합해 **어떤 에디터나 터미널 옆에도** 가볍게 도킹됩니다.

| 항목 | `gemini-dock` | 단순 Gemini 래퍼 (Electron) | 브라우저 Gemini | 일반 터미널 CLI |
| :--- | :--- | :--- | :--- | :--- |
| **단일 창 Gemini 웹** | **Windows 기본 내장 Edge WebView2**(Google 로그인 유지 + 원클릭 외부 창 폴백) & **Linux 깔끔한 `--app` 연동 모드** | 단순 웹 탭 래퍼 전용(직접 실행 폴백 없음) | 별도 브라우저 탭 | Gemini 웹 UI 없음 |
| **용량 및 시작 속도** | **약 12 MB 순수 Rust** 단일 포터블 바이너리 (Electron 없음 · Linux GTK/WebKitGTK 부담 없음) | 약 300 MB Electron 번들 & 높은 메모리 점유 | 브라우저 탭 리소스 소모 | 가볍지만 터미널 전용 |
| **로컬 스킬·규칙·`@파일`** | `AGENTS.md`, `SKILL.md` 폴더, 7종 워크플로(`/goal`..`/fix`), 다중 드라이브 `@파일` 및 `git diff`를 **원클릭으로 Gemini 입력창에 바로 넣기** (Windows · Linux는 1회 붙여넣기 연동) | 없음 — 매번 파일과 지침을 수동 복사·붙여넣기 | 없음 — 수동 복사·붙여넣기 및 파일 업로드 | 시각적 Gemini 웹·스킬 워크벤치 없음 |
| **직접 실행 & 할당량 대응** | 언제든 **직접 실행 모드**(`GEMINI_API_KEY`, Ollama/LM Studio, Antigravity `agy`, Gemini CLI) 전환 및 자동 폴백 | 웹 티어에만 고정 | 수동 모델 전환 | API 키·기업 로그인 및 Node.js 필요 |
| **에디터 호환성** | JetBrains, Neovim, VS Code, Unity, 터미널 어디든 도킹 — 특정 IDE 종속 없음 | 단독 창(에디터 도킹 흐름 없음) | 별도 브라우저 창 전환 필요 | 터미널 창에 한정 |
| **스크린샷 & 에러 스냅** | `Ctrl+V` 이미지 붙여넣기 & `Ctrl+Shift+E` 1초 에러+`git diff` 스냅 | 수동 업로드만 가능 | 수동 파일 첨부 및 복사/붙여넣기 | 텍스트 중심 |
| **코드 카드·핸드오프·Gem** | 구문 강조 코드 카드, 원클릭 복사, **핸드오프 복사** & **Gem 지침 복사** | 기본 웹 UI 그대로 | 워크스페이스 맥락 없는 수동 복사 | 일반 터미널 텍스트 |
| **보안 및 되돌리기** | 전송 전 **시크릿 가드** 마스킹 + 시각적 Diff + **원클릭 Undo** | API 키 유출 위험, 로컬 되돌리기 없음 | API 키 유출 위험, 로컬 되돌리기 없음 | 수동 확인 |
| **개인정보 & Google 약관** | 표준 OS WebView2 / 정품 브라우저 `--app`, 100% 로컬 SQLite 검색(`Ctrl+K`), 사용자가 직접 전송, 텔레메트리 없음 | 클라우드 기록만 존재 | 클라우드 기록만 존재 | 설정에 따라 다름 |

---

## 주요 기능

- **단일 창 내장 Gemini 웹 모드 (기본 · API 키 불필요 · CLI 불필요 · Node.js 불필요)**:
  - **Windows**: OS 기본 **Edge WebView2**를 통해 `gemini.google.com`을 `gemini-dock` 단일 창 안에 그대로 내장하며 **Google 로그인 프로필을 유지**합니다(약 12 MB 순수 Rust — 300 MB Electron 번들이 아닙니다!). 별도 브라우저 창을 원할 때를 위해 **원클릭 외부 창** 폴백(정품 Chrome/Edge/Brave `--app` 모드)도 언제든 바로 열 수 있습니다.
  - **원클릭 프롬프트 바로 넣기 (Windows 수동 복사·붙여넣기 불필요)**: `AGENTS.md` / `GEMINI.md` / `CLAUDE.md` 규칙, `SKILL.md` 폴더, 조합 가능한 7종 워크플로(`/goal`..`/fix`), 여러 드라이브의 `@파일` 로컬 코드, `git diff`, **시크릿 가드** 마스킹을 하나로 묶어 클릭 한 번으로 Gemini 입력창에 바로 채워 넣습니다. 사용자는 내용을 검토하고 **Enter**만 누르면 됩니다!
  - **Linux**: 정품 **Chrome, Edge, Brave, Chromium** 브라우저를 깔끔한 프레임 없는 `--app=https://gemini.google.com/app` 연동 모드로 열어 나란히 정렬합니다. **GTK / WebKitGTK 의존성 부담 없이**(`glibc >= 2.35`) 작고 휴대성 높은 바이너리를 유지합니다.
  - **원클릭 Gem 지침 복사**와 클립보드 원클릭 답변 보관이 포함된 **검색 가능한 로컬 대화 기록(`Ctrl+K`)** 등 모든 기능이 Gemini 웹과 매끄럽게 연동됩니다.
- **직접 실행 모드 (파워 유저) & 즉시 2모드 전환**: Windows와 Linux 모두에서 언제든 **Gemini 웹**과 **직접 실행**을 오가며 스트리밍 대화를 사용할 수 있습니다. **공식 `GEMINI_API_KEY`**([Google AI Studio](https://aistudio.google.com/apikey) 무료 티어 · 터미널/Node.js 불필요), 100% 오프라인 **로컬 AI**(Ollama, LM Studio, llama.cpp), **[Antigravity CLI(`agy`)](https://antigravity.google)**, 그리고 **공식 Gemini CLI**(Vertex AI·기업 계정 지원; Google이 개인용 Gemini Code Assist OAuth 로그인을 종료함)와 자동 폴백을 모두 지원합니다.
- **2단 설정, 폴더별 세션 그룹 & 차분한 다크/라이트 테마**: 깔끔한 **2단 설정 화면**에서 언어, 라이트/다크 테마, 전역 단축키(변경 및 켜기/끄기), 다중 드라이브 허용 폴더, Gemini 웹 로그인 프로필 폴더 열기, 모드 전환 및 백엔드 테스트를 한눈에 관리하고, **폴더별로 묶인 사이드바 세션**, 구문 강조 코드 카드, 원클릭 **복사** 버튼을 사용하세요.
- **탭형 스킬·규칙·워크플로 패널, Gem 지침 복사 & 네이티브 폴더 선택기**: 전용 **스킬 / 규칙 / 워크플로** 패널에서 인라인으로 새 스킬·규칙을 생성(**취소** 가능)하고, 전용 사용자 항목 안전 **삭제**, **모두 해제**, 원클릭 **Gem 지침으로 복사**, 원클릭 **폴더 열기**, 프로젝트 `AGENTS.md` / `GEMINI.md` / `CLAUDE.md` 자동 탐지 및 OS 네이티브 폴더 선택기를 사용하세요.
- **조합 가능한 7종 슬래시 워크플로 & 편의 명령어**: Gemini 웹과 직접 실행 모드 모두에서 `/` 로 칩을 자유롭게 조합해 실행하세요 — `/goal` (목표 끝까지 완수), `/swarm` (병렬 하위 작업 또는 다각도 전문가 분석), `/boost` (심층 사고 모드), `/plan` (단계별 계획 수립), `/grill-me` (대화형 설계 인터뷰), `/review` (자동 Diff 리뷰), `/fix` (에러+Diff 원인 진단) 및 `/compact`, `/find`, `/undo`, `/model`, `/lang`, `/clear`.
- **선택형 에이전트 자동 편집(Auto-Edit) & 시크릿 가드**: 기본은 안전한 **읽기/제안** 모드이며, 직접 실행 모드에서 **Auto-Edit** 를 켜면 자동 Git 체크포인트 + 시각적 Diff + **원클릭 되돌리기(Undo)** 보호 아래 공식 Gemini CLI가 로컬 파일을 직접 수정합니다. 전송 전 시크릿 가드가 두 모드 모두에서 본문과 첨부 텍스트 파일의 API 키·토큰을 감지해 Gemini에 전달되기 전 원클릭으로 마스킹합니다.
- **스마트 `@` 컨텍스트, `Ctrl+V` 스크린샷 & 탭형 `Ctrl+K` 로컬 검색**: `@` 로 여러 드라이브의 파일·스킬·`@clipboard`·`@git_diff`·`@recent_errors` 를 첨부하고, `Ctrl+V` 로 스크린샷 붙여넣기, `Ctrl+Shift+E` 로 1초 에러 스냅을 첨부하세요. 탭형 `Ctrl+K` (**`대화`** / **`파일명`** / **`파일 내용`**)로 로컬 기록과 코드를 밀리초 단위로 검색합니다.
- **작업 및 게임 방해 없음 + 5개 언어**: 백그라운드 명령이 창 포커스를 뺏지 않으며, 전체 화면 게임이나 영상 실행 시 '항상 위'가 자동으로 양보합니다. **한국어, English, 日本語, 简体中文, Español** 5개 언어를 기본 지원합니다.

---

## Antigravity & Claude Code와 함께 쓰기

이미 **Antigravity**나 **Claude Code**를 사용 중이라면 별도 중복 설정 없이 자연스럽게 연동됩니다:

1. **프로젝트 규칙(`AGENTS.md` / `GEMINI.md` / `CLAUDE.md`), 스킬 & 전용 폴더**: 프로젝트 지침 파일(`AGENTS.md`, `GEMINI.md`, `CLAUDE.md`), 기존 Gemini·Antigravity·Claude Code 스킬(`SKILL.md`), 그리고 원클릭 **폴더 열기**를 지원하는 `gemini-dock` 전용 스킬/규칙 폴더를 자동으로 탐지해 `@` 및 `/` 자동완성에 출처 배지와 함께 표시합니다.
2. **원클릭 구조화 핸드오프 (`Copy Handoff`)**: 모든 답변과 Diff에서 **핸드오프 복사** 버튼을 누르면 **Antigravity, Claude Code, Cursor, GitHub PR**에 바로 붙여넣을 수 있는 깔끔한 마크다운 컨텍스트가 복사됩니다.
3. **헤드리스 컴패니언 CLI & 드롭인 에이전트 스킬**: Antigravity나 Claude Code 에이전트가 터미널에서 `gemini-dock` 을 보조 도구로 바로 호출할 수 있습니다(시크릿 가드 + 자동 폴백 포함):
   ```bash
   gemini-dock ask "이 Rust 에러 처리 경로에서 누락된 예외 상황을 점검해줘"
   gemini-dock search "rate limit fallback"
   ```
   약관 준수 드롭인 스킬을 에이전트 스킬 폴더에 그대로 복사해 사용하세요:
   - **Antigravity용**: [`integrations/antigravity-skill/SKILL.md`](integrations/antigravity-skill/SKILL.md)
   - **Claude Code용**: [`integrations/claude-skill/SKILL.md`](integrations/claude-skill/SKILL.md)

---

## 3단계 빠른 시작

1. **설치 (SHA256 자동 검증 1줄 명령 또는 포터블 다운로드)**:
   - **Windows x86_64 (PowerShell, 관리자 권한 불필요 — 시작 메뉴 및 바탕화면 바로가기 자동 생성)**:
     ```powershell
     irm https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.ps1 | iex
     ```
     *(Windows 11 및 최신 Windows 10에 기본 탑재된 Microsoft Edge WebView2 런타임을 사용하며, WebView2가 없는 환경에서는 정품 Chrome/Edge/Brave `--app` 모드로 자동 폴백합니다. 선택 사항: 바탕화면 바로가기를 건너뛰려면 미리 `$env:GEMINI_DOCK_NO_DESKTOP_SHORTCUT = "1"` 을 설정하세요. 구형 Windows 10 PowerShell 5.1에서 TLS 1.2 오류가 나면 앞에 `[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12;` 를 붙여 실행하세요. 설치 스크립트는 `SHA256SUMS.txt` 를 검증하며 체크섬이 없거나 불일치하면 안전하게 중단합니다.)*
     > **Windows SmartScreen 안내**: 릴리스 실행 파일은 GitHub Actions에서 직접 빌드한 서명 없는 오픈소스 바이너리이므로 첫 실행 시 Windows SmartScreen 경고가 표시될 수 있습니다. `SHA256SUMS.txt` 로 해시를 검증한 뒤 **추가 정보 → 실행**을 클릭하세요.
   - **Linux x86_64 (`glibc >= 2.35`, Ubuntu 22.04+ / Debian 12+ — GTK/WebKitGTK 의존성 없음, `.desktop` 실행기 자동 등록)**:
     ```bash
     curl -fsSL https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.sh | sh
     # 또는 기본 설치된 wget 사용 (Ubuntu/Debian 기본 탑재):
     wget -qO- https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.sh | sh
     ```
     *(설치 후 `~/.local/bin` 이 `$PATH` 에 포함되어 있는지 확인하거나 `~/.local/bin/gemini-dock` 으로 바로 실행하세요. 프리빌드 바이너리는 Windows x86_64 및 Linux x86_64(`glibc >= 2.35`)를 지원하며, macOS 및 기타 아키텍처는 [소스에서 직접 빌드](#소스에서-직접-빌드)를 참고하세요.)*
   - **또는 포터블 직접 다운로드**: [최신 릴리스](https://github.com/nohalf-lab/gemini-dock/releases/latest)에서 **`gemini-dock-windows-x86_64.exe`** 또는 **`gemini-dock-linux-x86_64`** (`SHA256SUMS.txt` 포함)를 내려받으세요. *(`v0.1.0`이 아직 초안이라 현재는 404입니다 — 위 릴리스 상태 안내를 참고하세요.)*
2. **실행 및 모드 선택**: 시작 메뉴/바탕화면 바로가기(또는 터미널에서 `gemini-dock`)로 실행하세요:
   - **모드 1 — Gemini 웹 (기본 · API 키 불필요 · CLI 불필요 · Node.js 불필요)**:
     - **Windows (단일 창 내장)**: **Gemini 웹 바로 시작**을 누르면 `gemini-dock` 단일 창 안에서 바로 `gemini.google.com`에 로그인하며 로그인 상태가 그대로 유지됩니다. **스킬(`SKILL.md`)**, **규칙(`AGENTS.md`)**, **조합 가능한 7종 워크플로(`/goal`..`/fix`)**, **다중 드라이브 `@파일` 로컬 코드**, **`git diff`** 를 붙이고 전송하면 **시크릿 가드** 검사 후 **클릭 한 번으로 Gemini 입력창에 바로 들어가므로** 복사·붙여넣기 없이 내용만 확인하고 **Enter**로 전송하면 됩니다. 원할 때는 상단의 **외부 창** 버튼으로 정품 Chrome/Edge/Brave `--app` 창도 원클릭으로 열 수 있습니다. **내장 WebView2에서 구글이 로그인을 막으면 그 버튼으로 정식 브라우저 로그인(계정 정지 위험 0%)을 쓰거나 Direct 모드로 전환하세요.**
     - **Linux (정품 브라우저 `--app` 연동 모드)**: **Gemini 웹 열고 시작**을 누르면 정품 **Chrome / Edge / Brave** 브라우저가 프레임 없는 `--app=https://gemini.google.com/app` 창으로 열려 나란히 정렬되며(GTK/WebKitGTK 부담 없음), 안전하게 조합된 프롬프트가 클립보드에 준비되고 포커스가 이동해 `Ctrl+V` 후 확인하고 전송할 수 있습니다.
     - 두 OS 모두에서 **원클릭 Gem 지침 복사**와 클립보드 답변을 **검색 가능한 로컬 기록(`Ctrl+K`)** 에 저장하는 기능을 바로 사용할 수 있습니다.
   - **모드 2 — 직접 실행 모드 (파워 유저)**:
     Windows와 Linux 어디서나 입력창에서 **직접 실행**으로 전환하거나 **설정 → 연결 및 로그인**에서 `gemini-dock` 내부 직접 스트리밍을 설정할 수 있습니다:
     - **공식 `GEMINI_API_KEY` (Google AI Studio — 무료 티어 · 터미널/Node.js 불필요)**: [Google AI Studio](https://aistudio.google.com/apikey)에서 무료 API 키를 발급받아 붙여넣고 **연결 및 저장**을 누르세요.
     - **로컬 AI (Ollama / LM Studio / llama.cpp — 100% 오프라인 · Node.js 불필요)**: 로컬 서버 주소(예: Ollama `http://127.0.0.1:11434/v1`, LM Studio `http://127.0.0.1:1234/v1`)를 입력하고 **연결 테스트**를 누르세요.
     - **Antigravity CLI (`agy`)**: [Antigravity](https://antigravity.google)(`agy`)를 설치하면 `gemini-dock` 이 자동으로 감지해 대화 및 속도 제한 폴백에 사용합니다.
     - **공식 Gemini CLI (`@google/gemini-cli` — Vertex AI / 기업 계정)**: Vertex AI·기업 계정 또는 `GEMINI_API_KEY` 환경에서 지원됩니다(Node.js / `npm` 필요). *참고: Google이 개인용 Gemini Code Assist의 Google OAuth 로그인을 종료했습니다. 개인 사용자는 위 **Gemini 웹 모드**, **공식 `GEMINI_API_KEY`**, **Antigravity(`agy`)**, 또는 **로컬 AI**를 이용해 주세요.*
3. **언제든 호출**: 작업 중 언제든 **`Alt + Shift + Space`** 를 눌러 `gemini-dock` 을 열거나 숨기세요 *(설정에서 단축키 변경 및 켜기/끄기 가능)*.
   > *Linux Wayland 안내*: 전역 단축키 지원 여부는 컴포지터에 따라 다릅니다. Wayland 환경에서 전역 단축키가 제한될 경우 데스크톱 환경 단축키에 `gemini-dock` 실행을 연결해 사용하세요.

### 소스에서 직접 빌드

안정판 [Rust 툴체인](https://rustup.rs/)이 필요합니다:

```bash
git clone https://github.com/nohalf-lab/gemini-dock.git
cd gemini-dock
cargo build --release --bin gemini-dock
```

Linux 환경에서는 먼저 Wayland/X11 개발 패키지를 설치해 주세요(정확한 `apt` 목록은 [`.github/workflows/ci.yml`](.github/workflows/ci.yml) 참고 — GTK나 WebKitGTK 패키지는 필요하지 않습니다).

### 제거 (Uninstall)

> **데이터 보호 안내 (Windows)**: `%LOCALAPPDATA%\gemini-dock` 에는 `gemini-dock.exe` 와 함께 저장된 대화 기록(`sessions.db`), 설정(`settings.conf`), 그리고 내장 Gemini 웹 로그인 유지 프로필이 보관됩니다. 기록과 프로필을 남기려면 실행 파일과 바로가기만 삭제하고, 모든 데이터를 지우려면 전체 삭제를 선택하세요.

- **Windows (PowerShell)** *(먼저 실행 중인 `gemini-dock` 을 종료하세요)*:
  ```powershell
  # 1. 실행 파일과 바로가기만 제거 (저장된 대화 기록, 설정 및 로그인 프로필 유지):
  $dir = Join-Path $env:LOCALAPPDATA "gemini-dock"
  Remove-Item (Join-Path $dir "gemini-dock.exe") -Force -ErrorAction SilentlyContinue
  Remove-Item (Join-Path ([Environment]::GetFolderPath("Programs")) "gemini-dock.lnk") -Force -ErrorAction SilentlyContinue
  Remove-Item (Join-Path ([Environment]::GetFolderPath("Desktop")) "gemini-dock.lnk") -Force -ErrorAction SilentlyContinue

  # 선택 사항 — 전체 삭제 (%LOCALAPPDATA%\gemini-dock 안의 대화 기록, 설정 및 로그인 프로필까지 모두 삭제):
  # Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue

  # 다른 %VAR% 항목을 손상시키지 않고 사용자 PATH에서 안전하게 제거:
  $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment", $true)
  $raw = $k.GetValue("Path", "", [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
  $kept = $raw -split ';' | Where-Object { $_ -and [Environment]::ExpandEnvironmentVariables($_.Trim()).TrimEnd('\').ToLowerInvariant() -ne $dir.TrimEnd('\').ToLowerInvariant() }
  $k.SetValue("Path", ($kept -join ';'), [Microsoft.Win32.RegistryValueKind]::ExpandString)
  $k.Dispose()
  ```
- **Linux**:
  ```bash
  # 실행 파일 및 데스크톱 항목만 제거 (저장된 대화 기록 및 설정 유지):
  rm -f ~/.local/bin/gemini-dock ~/.local/share/applications/gemini-dock.desktop ~/.local/share/icons/hicolor/256x256/apps/gemini-dock.png

  # 전체 삭제 (저장된 대화 기록 및 설정까지 모두 삭제):
  rm -rf ~/.local/bin/gemini-dock ~/.local/share/applications/gemini-dock.desktop ~/.local/share/icons/hicolor/256x256/apps/gemini-dock.png ~/.config/gemini-dock ~/.local/share/gemini-dock
  ```

---

## 유용한 단축키

| 단축키 | 기능 |
| :--- | :--- |
| **`Alt + Shift + Space`** | 어디서나 `gemini-dock` 열기/숨기기 *(설정에서 변경 및 켜기/끄기 가능; Linux Wayland는 컴포지터 지원에 따름)* |
| **`@`** | 다중 드라이브 작업 폴더 파일, 스킬, `@clipboard`, `@git_diff`, `@recent_errors` 첨부 |
| **`/`** | 조합 가능한 워크플로(`/goal`, `/swarm`, `/boost`, `/plan`, `/grill-me`, `/review`, `/fix`), 명령어(`/compact`, `/find`, `/undo`, `/model`, `/lang`, `/clear`) 및 스킬 실행 |
| **`Ctrl + K`** | **`대화`** / **`파일명`** / **`파일 내용`** 탭으로 과거 기록 및 로컬 파일 즉시 검색 |
| **`Ctrl + V`** | 클립보드 스크린샷 바로 첨부 |
| **`Ctrl + Shift + E`** | 1초 에러 스냅 (클립보드 에러 로그 + 현재 `git diff` 자동 첨부) |
| **`Esc`** | 실행 중인 작업 즉시 중단 또는 열린 패널 닫기 |

---

## 한계 및 알려진 제약

- **Windows 내장 WebView2의 Google 로그인**은 표준 Microsoft Edge WebView2 런타임을 사용합니다. 구글은 내장 웹뷰에서의 로그인을 거부할 수 있으며, `gemini-dock`은 계정 보호를 위해 User-Agent 위장·자동화 플래그 해제·비공식 엔드포인트 후킹을 의도적으로 **하지 않습니다**. 로그인이 막히면 **정식 브라우저 스플릿 창 열기**(정품 Chrome/Edge/Brave `--app` 모드 — 평소 브라우저와 같은 로그인)를 누르거나 **Direct 모드**로 전환하세요.
- **내장 Gemini 웹은 Windows 전용**입니다. Linux·macOS는 설치된 Chromium 브라우저를 `--app` 모드로 나란히 붙여 씁니다. Gemini 입력창으로의 1클릭 프롬프트 주입도 Windows 전용이며, 그 외 OS에서는 프롬프트를 클립보드에 복사해 `Ctrl+V`로 붙여 넣습니다.
- **Direct 모드는 아직 자율 도구 실행 루프를 돌지 않습니다.** 스트리밍 답변과 함께 `@파일`, 규칙, 스킬, 워크플로, `git diff`, 에러 스냅을 컨텍스트로 붙입니다. 모델이 스스로 파일을 고치거나 셸을 실행하는 루프는 아직 스트리밍 루프에 연결되어 있지 않으며, Gemini CLI 자동 편집은 공식 CLI가 처리하는 선택 기능입니다.
- **OpenAI 호환 백엔드와 폴백.** 키 없는 로컬 서버는 바로 동작합니다(Ollama `http://127.0.0.1:11434/v1`, LM Studio `http://127.0.0.1:1234/v1`, llama.cpp, `http://127.0.0.1:8090/v1` 등). API 키가 필요한 외부 OpenAI 호환 엔드포인트는 `settings.conf`, `GEMINI_DOCK_LOCAL_API_KEY`, `OPENAI_API_KEY` 순서로 키를 읽고, 공식 Gemini API는 `GEMINI_API_KEY` / `GOOGLE_API_KEY`를 읽습니다. 환경 변수로 넣은 키는 `settings.conf`에 다시 쓰지 않습니다. 401/403은 키 확인 안내가 포함된 인증 오류(키 값은 마스킹)로 표시하고 **다른 제공자로 조용히 넘어가지 않습니다**. 429·타임아웃은 폴백 체인(Gemini Pro → Flash → Antigravity → 로컬)을 돌리고 `[fallback]` 배너를 보여 줍니다. 이 경로들은 프로세스 안에서 띄우는 모의 OpenAI 호환 HTTP 서버(루프백 전용)로 자동 테스트합니다.
- **검증 범위.** CI는 `ubuntu-latest`에서 `cargo fmt --check`, `cargo clippy -D warnings`, 전체 테스트를 돌리고 `windows-latest`에서 Windows 릴리스 바이너리를 빌드합니다. Windows 전용 동작(DWM 크롬, WebView2 로그인, 전역 단축키, `--app` 창 정렬)은 컴파일만 확인될 뿐 CI가 직접 화면으로 검증하지는 않습니다. 릴리스 바이너리는 서명되지 않으므로 `SHA256SUMS.txt`로 검증하세요.
- **성능 벤치마크 표와 텔레메트리는 없습니다.** `gemini-dock`은 아무것도 수집하지 않으며 대화·설정·WebView2 프로필은 모두 내 PC에만 남습니다.

---

## 개인정보, Google 약관 및 상표 고지

- **비공식 프로젝트 및 상표 고지**: **본 프로젝트는 비공식 오픈소스 프로젝트이며 Google LLC와 제휴, 보증 또는 후원 관계가 없습니다. Gemini는 Google LLC의 상표입니다.** (Unofficial open-source project; not affiliated with, endorsed by, or sponsored by Google LLC. Gemini is a trademark of Google LLC.) 그 외 언급된 모든 제품명과 상표는 각 소유권자의 자산이며 상호 운용성 설명을 위해서만 표기되었습니다.
- **100% 로컬 동작 & 텔레메트리 없음**: `gemini-dock` 은 사용 데이터를 수집하거나 외부로 전송하지 않으며, 모든 대화 기록, 검색 인덱스, 로그인 유지 프로필을 사용자 기기에만 로컬 저장합니다.
- **100% Google 약관 준수 표준 OS WebView2 / 정품 브라우저 `--app` 및 공식 API·CLI만 사용**: **Gemini 웹 모드**에서 `gemini-dock` 은 표준 OS **Edge WebView2**(Windows, 격리된 로컬 사용자 프로필) 또는 사용자가 설치한 정품 브라우저의 `--app` 모드(Linux 및 Windows 외부 창 폴백)로 `https://gemini.google.com/app` 을 표시합니다. Windows의 원클릭 프롬프트 바로 넣기는 사용자가 선택하고 시크릿 가드로 검증한 텍스트를 보이는 Gemini 입력창에 채워 넣어 줄 뿐이며(클립보드 백업 포함), **항상 사용자가 직접 검토하고 전송(Enter)합니다** — 쿠키·OAuth·세션 토큰 추출 **없음**, 비공개 API 역공학 **없음**, 자동 봇 전송 **없음**, 원격 디버깅 플래그 **없음**, 텔레메트리 **없음**. **직접 실행 모드** 역시 Google 공식 Gemini API, 사용자 지정 로컬 AI 엔드포인트, 또는 사용자가 설치한 공식 [`@google/gemini-cli`](https://github.com/google-gemini/gemini-cli)(Vertex AI·기업 계정) / [Antigravity](https://antigravity.google)(`agy`) CLI만 사용하며 IDE 후킹이 없습니다. 입력한 `GEMINI_API_KEY`(또는 로컬 AI 키)는 로컬 사용자 전용 `settings.conf`(Unix `0600`)에만 보관됩니다.
  > *참고: 2026년 12월 8일 기준 Google 서비스 약관을 준수하도록 설계되었습니다. 제3자 정책은 예고 없이 변경될 수 있으므로 영구적인 준수를 보장할 수 없으며, 최신 약관 확인 책임은 사용자에게 있습니다.*

---

## 라이선스

**GNU General Public License v3.0 (GPL-3.0-only)** 으로 배포됩니다. 자세한 내용은 [LICENSE](LICENSE) 및 오픈소스 고지([NOTICE](NOTICE))를 확인하세요.

<div align="center">

### ⭐ 빠르고 깔끔한 네이티브 AI 사이드바가 마음에 드셨다면 Star를 눌러주세요!

</div>
