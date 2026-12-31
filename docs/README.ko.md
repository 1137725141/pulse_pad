<div align="center">

[English](../README.md) · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md) · **한국어** · [Español](README.es.md) · [Français](README.fr.md) · [Português (Brasil)](README.pt-BR.md)

<h1><img src="../assets/pulse_pad.svg" alt="" width="40" height="40" align="absmiddle"> PulsePad</h1>

[![Latest release](https://img.shields.io/github/v/release/1137725141/pulse_pad)](https://github.com/1137725141/pulse_pad/releases/latest) [![GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-blue)](../LICENSE) [![GitHub Stars](https://img.shields.io/github/stars/1137725141/pulse_pad?style=flat)](https://github.com/1137725141/pulse_pad) [![Desktop CI](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml)

**작은 데스크톱 패널 하나로 CPU와 GPU 사용량을 확인하고 할 일과 VPS 3대를 관리하세요.**

**PulsePad 다운로드**

[**Windows 10/11 x64 (.exe)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-windows-x64-setup.exe) · [**Ubuntu x86_64 (.deb)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-linux-amd64.deb) · [**macOS Apple Silicon (.dmg)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-macos-arm64.dmg)

![PulsePad의 CPU, 메모리, GPU, 저장 공간, 네트워크, 할 일 목록, VPS 3대와 Mini 모드](images/overview-ko.png)

<sub>내 컴퓨터의 실제 측정값과 할 일 및 VPS 3대의 예시 데이터입니다. 아래는 다크 테마의 Mini 모드입니다.</sub>

⭐ PulsePad가 유용하다면 [GitHub에서 별표](https://github.com/1137725141/pulse_pad)를 눌러 더 많은 분에게 알려 주세요.

처음 실행하면 영어로 표시됩니다. **Settings → Language**(설정 → 언어)에서 8개 언어 중 하나를 선택하면 바로 적용되며 다음 실행 시에도 유지됩니다.

</div>

## 먼저 사용해 보기

- **[컴퓨터가 느릴 때](guide.en.md#compare-the-last-minute)** **모니터** 탭의 그래프 위에 마우스를 올리면 최근 **60초** 중 같은 시점의 CPU, 메모리, 네트워크 속도를 비교할 수 있습니다. CPU나 메모리를 열면 상위 10개가 표시됩니다. 이름을 클릭하고 **+ 고정**을 선택하면 최대 3개까지 고정할 수 있습니다.

- **GPU를 사용하는 프로세스 확인**　Ubuntu 또는 Windows에서 외장 GPU가 감지되면 **설정 → 모니터링 → 외장 GPU** 항목을 켜세요. 카드에 GPU 사용률, VRAM 사용량, 온도와 소비 전력이 표시됩니다. 카드를 클릭하면 VRAM 사용량이 많은 순서로 프로세스를 볼 수 있습니다.

- **[디스크와 트래픽 확인](guide.en.md#follow-disk-usage)** **저장소**에서 각 단계의 가장 큰 하위 폴더 5개를 따라갈 수 있습니다. [네트워크](guide.en.md#network-and-traffic)에는 현재 전송 속도가 높은 앱 5개와 오늘 또는 이번 달의 업로드 및 다운로드 순위가 표시됩니다.

- **[복사한 내용을 할 일로 저장](guide.en.md#clipboard-and-privacy)** **메모 → 클립보드**에서 복사한 글 옆의 **할 일로** 또는 **노트로**를 선택하세요. 할 일 옆의 시계로 반복 알림을 설정하거나 집중 타이머를 시작할 수 있습니다.

- **[한 줄로 보기](guide.en.md#mini-pill)** 톱니바퀴 오른쪽의 **−**를 클릭하거나 제목 표시줄의 빈 곳을 두 번 클릭하면 **Mini**로 전환됩니다. CPU, 메모리, 네트워크 속도를 클릭하면 해당 카드가 열립니다. 빈 곳을 다시 두 번 클릭하면 원래 화면으로 돌아갑니다.

- **[VPS 상태 확인](vps.en.md)** **VPS** 탭에서 최대 3대를 동시에 확인할 수 있습니다. 지연 시간을 클릭하면 최근 5분의 추이가 보입니다. 읽기 전용 에이전트를 연결하면 24시간 자원 사용 추이, 상위 프로세스, 트래픽 한도도 확인할 수 있습니다.

창의 너비는 기본 320 논리 픽셀, 축소 모드에서는 272 논리 픽셀입니다. 해와 달 아이콘으로 테마를 바꾸거나 시스템 설정을 따를 수 있습니다. 투명도는 테마별로 저장합니다.

## 다운로드 및 실행

- **Windows** EXE를 실행해 설치한 후 시작 메뉴에서 엽니다.
- **Ubuntu** DEB를 두 번 클릭해 설치하고 앱 메뉴에서 실행합니다.
- **macOS** DMG를 열고 PulsePad를 응용 프로그램 폴더로 끌어다 놓은 후 실행합니다.

v1.12.0 이하 버전은 기존 앱을 종료하고 한 번만 직접 설치하세요. 설정과 메모는 유지되며 이후에는 설정에서 업데이트할 수 있습니다. 앱을 제거해도 데이터는 남습니다.

Windows 설치 파일은 서명되지 않았습니다. Mac 앱은 임시 서명되어 있으며 공증되지 않았습니다. 출처를 확인하고 시스템 안내를 따르세요. [SHA-256 확인 및 바로 가기 이전](install.md) · [SHA256SUMS.txt](https://github.com/1137725141/pulse_pad/releases/latest/download/SHA256SUMS.txt)

## 키보드 단축키

창에 포커스가 있을 때 `Ctrl+1`, `Ctrl+2`, `Ctrl+3`을 누르면 각각 모니터, 메모, VPS로 이동합니다. 아래 단축키에서 Mac 사용자는 `Ctrl` 대신 `⌘`도 쓸 수 있습니다.

- `Ctrl+T`로 할 일을 추가하고, `Ctrl+N`으로 새 노트를 만드세요. `Ctrl+F`로 할 일, 노트, 클립보드를 한꺼번에 검색합니다.
- `Ctrl+Shift+P`로 개인정보 가리기를 전환합니다. 화면 공유 중 메모, 호스트 정보와 프로세스 이름을 가리고 클립보드 기록을 일시 정지합니다.

## 데이터 및 개인정보

- **로컬 저장** 설정, 할 일, 노트, 즐겨찾기는 기기에 암호화되지 않은 파일로 저장됩니다. 클립보드에는 일반 텍스트를 최대 25개까지 보관하며, 임시 기록은 앱을 종료하면 사라집니다. 민감한 내용을 복사하기 전에 **10분 중지** 버튼을 누르세요.
- **네트워크** 시작할 때 GitHub에서 업데이트를 확인하는 기능은 끌 수 있습니다. VPS 모니터링과 네트워크 검사는 선택 사항입니다. 지연 시간만 측정하려면 본인 서버의 기존 서비스 포트를 사용하세요. 자원 정보는 Tailscale과 같은 암호화된 사설망을 통해 수집하고 에이전트 포트와 토큰은 공개하지 마세요.

## 자원 사용량

PulsePad는 Rust와 Slint 소프트웨어 렌더링을 사용하며 시스템에서 직접 지표를 읽습니다. 아래는 [v1.9.0 Desktop CI](development.en.md#reading-the-benchmarks)에서 측정한 **단일 코어 기준 평균 CPU 사용률 / 프로세스 최대 메모리 사용량**입니다.

| 모드 | Ubuntu · Xvfb | macOS · Retina 2× |
| --- | ---: | ---: |
| 어두운 테마 | 0.197% / 22.01 MB | 1.106% / 24.73 MB |
| Mini | 0.115% / 21.99 MB | 0.378% / 19.07 MB |
| 숨김 | 0.033% / 22.38 MB | 0.133% / 24.68 MB |

각 모드에서 10초간 예열한 뒤 61초 이상 측정했습니다. Linux는 VmHWM, macOS는 물리 메모리 사용량의 최댓값을 사용합니다. 결과는 하드웨어, 운영체제 및 부하에 따라 달라집니다.

## 더 알아보기

[데스크톱 사용법](guide.en.md) · [VPS 설정 및 문제 해결](vps.en.md) · [빌드 및 성능 측정](development.en.md) (영문 가이드) · [문제 신고](https://github.com/1137725141/pulse_pad/issues)

앱 버전, 운영체제, 재현 방법을 알려 주세요. 스크린샷에서는 개인정보를 가리고 설정 파일과 메모는 첨부하지 마세요.

## 라이선스

PulsePad에는 GNU 일반 공중 사용 허가서 제3판(GPL-3.0-only)만 적용됩니다. 타사 구성 요소와 리소스에는 각각의 라이선스가 적용됩니다.

[라이선스 전문](../LICENSE) · [타사 라이선스 고지](../THIRD_PARTY_NOTICES.md) · [라이선스 및 해당 소스 코드](licensing.md)
