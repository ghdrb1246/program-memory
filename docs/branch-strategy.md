# 브랜치 전략

브랜치 구조는 Git Flow를 따르고, GitHub에서는 GitHub Flow처럼 모든 병합을 Pull Request(PR)로 한다.
1인 개발이므로 리뷰 승인 단계는 두지 않는다.

## 브랜치

| 브랜치 | 역할 | 나오는 곳 | 병합하는 곳 | 수명 |
|---|---|---|---|---|
| `main` | 배포할 수 있는 안정 버전. 버전 태그를 붙인다 | - | - | 계속 유지 |
| `develop` | 다음 버전을 모으는 통합 브랜치 | `main` | `main` | 계속 유지 |
| `feature/*` | 기능, 버그 수정, 문서 등 모든 일반 작업 | `develop` | `develop` | 병합 후 삭제 |
| `release/*` | 배포 직전의 버전 번호 변경, 점검, 버그 수정 | `develop` | `main`과 `develop` | 병합 후 삭제 |
| `hotfix/*` | 배포한 버전의 급한 수정 | `main` | `main`과 `develop` | 병합 후 삭제 |

이름 예: `feature/D-04-apt-scan`(현황판 작업 ID가 있으면 앞에 붙인다), `release/0.1.0`, `hotfix/0.1.1`

## 작업 흐름

```
일반 작업:  feature/* ──PR──> develop ──PR──> main
버전 배포:  develop ──> release/* ──PR──> main (태그 v0.1.0)
                              └────PR──> develop
급한 수정:  main ──> hotfix/* ──PR──> main (태그 v0.1.1)
                         └────PR──> develop
```

- 별도 배포 준비가 필요 없으면 `develop`에서 `main`으로 바로 PR을 올린다. 버전을 배포할 때는 `release/*`를 거친다.
- `release/*`가 열려 있을 때 생긴 `hotfix/*`는 그 `release/*`에도 반영한다.

## 규칙

1. `main`과 `develop`에는 직접 푸시하지 않고 PR로만 병합한다.
2. PR 하나에는 작업 하나만 담고, 본문에 무엇을 왜 바꿨는지와 확인한 방법을 적는다.
3. 리뷰 대신 병합 전에 `npm run build`가 통과하는지 확인한다. Rust 코드를 바꿨으면 `src-tauri`에서 `cargo test`도 확인한다.
4. 병합 방식은 merge commit으로 한다. squash를 쓰면 `main`과 `develop`의 이력이 갈라져 다음 병합에서 충돌이 나기 쉽다.

참고: [깃 브랜치 전략 정리 - Github Flow / Git Flow](https://inpa.tistory.com/entry/GIT-⚡️-github-flow-git-flow-📈-브랜치-전략)
