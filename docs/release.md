# 배포 방법

작업 ID: D-24, D-44 · 근거: [스프린트 10 계획](sprint10-plan.md)

## 버전

- 버전은 `src-tauri/Cargo.toml`의 `[workspace.package]` 한 곳에만 적는다. 설치 파일과 앱 화면이 모두 이 값을 쓴다.
- 기능이 늘면 가운데 숫자를, 고치기만 했으면 끝 숫자를 올린다.
- 시험용 설치 파일은 건넬 때마다 번호를 올린다. 저장소의 버전은 바꾸지 않고 빌드할 때만 지정한다.

```bash
# 저장소의 버전이 1.0.0일 때 첫 번째 시험용 파일. 데스크톱용과 서버용이 1.0.0+test.1로 만들어진다
bash scripts/deb.sh 1
```

`1.0.0-dev.1`처럼 빼기표로 붙이면 `apt`가 정식 버전보다 새것으로 보므로 쓰지 않는다.

## 순서

1. 최신 `develop`에서 `release/<버전>` 브랜치를 만든다.
2. `src-tauri/Cargo.toml`의 버전을 고치고 `cargo check`로 `Cargo.lock`도 맞춘다. `CHANGELOG.md`에 `## <버전> (날짜)` 제목으로 사용자에게 보이는 변경을 적는다.
3. [가상 머신 확인](vm-check.md)을 돌려 모두 통과하는지 본다. 실패하면 고치고 다시 돌린다.
4. `main`으로 PR을 올린다. 이때 설치 파일이 만들어지는지 자동으로 확인한다.
5. 사용자가 PR을 병합하면 [릴리스 작업](../.github/workflows/release.yml)이 테스트하고 `.deb`에 [출처 증명](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations)을 붙인 뒤, `.deb`와 `SHA256SUMS`를 담은 **초안**을 올린다. 초안은 저장소 주인만 볼 수 있다.
6. 받은 파일을 `gh attestation verify <파일> --repo ghdrb1246/program-memory`로 확인한다. 사용자가 [사람이 보는 것](vm-check.md#사람이-보는-것)을 확인하고 "Publish release"를 누른다. 이때 태그 `v<버전>`이 붙고 누구나 받을 수 있다.
7. `release/<버전>`을 `develop`으로도 PR을 올려 병합한다.

## 라이브러리 취약점

[매주 월요일](../.github/workflows/audit.yml)과 라이브러리가 바뀌는 PR에서 알려진 취약점을 확인한다. 실패하면 GitHub이 메일로 알린다. 현황판에 등록하고 고친 버전을 낸다. 저장소에 60일 동안 변화가 없으면 GitHub이 매주 확인을 끄므로 Actions 탭에서 다시 켠다.

## 문제가 생겼을 때

- 초안의 파일에 문제가 있으면 초안을 지우고, 끝 숫자를 올려 고친 내용을 다시 `main`에 병합한다. 공개하기 전이라도 버전이 같으면 앱 화면에서 두 파일을 구분할 수 없다.
- 이미 공개한 버전의 파일은 바꾸지 않는다. `hotfix/<버전>`으로 끝 숫자를 올려 새로 낸다.
- 같은 버전의 릴리스나 초안이 있으면 자동화는 아무것도 바꾸지 않는다.
