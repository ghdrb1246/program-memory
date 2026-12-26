//! 추가한 apt 저장소(PPA, 외부 저장소). `.list`와 `.sources`를 모두 읽는다.

use std::{fs, path::Path};

use super::{Paths, apt::Origin, keys};
use crate::model::{Repository, RepositoryKind, RepositorySource};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    /// 저장소 파일 이름(확장자 없음)
    file: String,
    types: Vec<String>,
    uris: Vec<String>,
    suites: Vec<String>,
    components: Vec<String>,
    architectures: Vec<String>,
    signed_by: Option<String>,
}

/// 켜져 있는 저장소를 모두 읽는다. 읽을 수 없는 파일은 건너뛴다.
pub fn read(paths: &Paths) -> Vec<Entry> {
    let apt = paths.root.join("etc/apt");
    let mut files: Vec<_> = fs::read_dir(apt.join("sources.list.d"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.path())
        .collect();
    files.sort();
    files.insert(0, apt.join("sources.list"));

    let mut entries = Vec::new();
    for path in files {
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        match path.extension().and_then(|e| e.to_str()) {
            Some("list") => entries.extend(parse_list(&name, &text)),
            Some("sources") => entries.extend(parse_deb822(&name, &text)),
            _ => {}
        }
    }
    entries
}

/// "deb [arch=amd64 signed-by=/path] https://example.com/deb stable main"
fn parse_list(file: &str, text: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        let Some((kind, mut rest)) = line.split_once(char::is_whitespace) else { continue };
        if kind != "deb" {
            continue;
        }
        let mut entry = Entry { file: file.into(), types: vec![kind.into()], ..Default::default() };
        rest = rest.trim_start();
        if let Some((options, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            for (key, value) in options.split_whitespace().filter_map(|o| o.split_once('=')) {
                match key {
                    "arch" => entry.architectures = value.split(',').map(String::from).collect(),
                    "signed-by" => entry.signed_by = Some(value.into()),
                    _ => {}
                }
            }
            rest = after;
        }
        let mut words = rest.split_whitespace().map(String::from);
        let (Some(uri), Some(suite)) = (words.next(), words.next()) else { continue };
        entry.uris.push(uri);
        entry.suites.push(suite);
        entry.components = words.collect();
        entries.push(entry);
    }
    entries
}

fn parse_deb822(file: &str, text: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut fields: Vec<(String, String)> = Vec::new();
    // 마지막 묶음도 처리하도록 빈 줄을 하나 더한다.
    for line in text.lines().filter(|l| !l.starts_with('#')).chain([""]) {
        if line.trim().is_empty() {
            entries.extend(entry_from_fields(file, &std::mem::take(&mut fields)));
        } else if line.starts_with([' ', '\t']) {
            if let Some((_, value)) = fields.last_mut() {
                value.push('\n');
                value.push_str(line.trim());
            }
        } else if let Some((key, value)) = line.split_once(':') {
            fields.push((key.trim().to_ascii_lowercase(), value.trim().into()));
        }
    }
    entries
}

fn entry_from_fields(file: &str, fields: &[(String, String)]) -> Option<Entry> {
    let get = |key: &str| fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
    let words = |key| -> Vec<String> {
        get(key).unwrap_or_default().split_whitespace().map(String::from).collect()
    };
    if get("enabled").is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(), "no" | "false")) {
        return None;
    }
    let entry = Entry {
        file: file.into(),
        types: words("types"),
        uris: words("uris"),
        suites: words("suites"),
        components: words("components"),
        architectures: words("architectures")
            .iter()
            .flat_map(|word| word.split(','))
            .filter(|arch| !arch.is_empty())
            .map(String::from)
            .collect(),
        signed_by: get("signed-by").map(|v| v.trim().to_string()).filter(|v| !v.is_empty()),
    };
    let usable = entry.types.iter().any(|t| t == "deb")
        && !entry.uris.is_empty()
        && !entry.suites.is_empty();
    usable.then_some(entry)
}

/// 이 OS 버전의 Ubuntu 저장소 목록을 빠짐없이 받았는지. 갓 설치한 PC에는 `main` 목록만 있어
/// `universe`의 패키지가 없는 것처럼 보인다.
pub fn has_all_ubuntu_lists(entries: &[Entry], paths: &Paths, codename: &str, arch: &str) -> bool {
    let files: Vec<String> = fs::read_dir(paths.root.join("var/lib/apt/lists"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.file_name().to_string_lossy().into_owned())
        .collect();
    let mut wanted = entries
        .iter()
        // "noble-updates" 같은 묶음은 비어 있으면 목록 파일이 없다.
        .filter(|entry| entry.is_ubuntu() && entry.suites.iter().any(|suite| suite == codename))
        .flat_map(|entry| entry.uris.iter().flat_map(|uri| entry.components.iter().map(move |c| (uri, c))))
        .peekable();
    wanted.peek().is_some()
        && wanted.all(|(uri, component)| {
            let site = uri.split_once("://").map_or(uri.as_str(), |(_, rest)| rest);
            let site = site.trim_end_matches('/').replace('/', "_");
            let list = format!("{site}_dists_{codename}_{component}_binary-{arch}_Packages");
            // 압축한 목록은 뒤에 ".lz4" 같은 확장자가 붙는다.
            files.iter().any(|f| f.strip_prefix(&list).is_some_and(|rest| rest.is_empty() || rest.starts_with('.')))
        })
}

/// 화면에 보일 저장소 이름. 주소에서 만든다: "ppa:owner/name" 또는 "example.com". 서로 다르면 모두 적는다.
pub fn label(uris: &[String]) -> String {
    let mut names: Vec<_> =
        uris.iter().map(|uri| ppa(uri).map_or_else(|| host(uri).to_string(), |name| format!("ppa:{name}"))).collect();
    names.dedup();
    names.join(", ")
}

/// 같은 저장소를 이미 추가해 두었는지
pub fn is_registered(entries: &[Entry], repository: &Repository) -> bool {
    let RepositorySource::Apt { uris, suites, .. } = &repository.source else { return false };
    uris.iter().all(|uri| {
        suites.iter().all(|suite| {
            let origin = Origin { uri: uri.clone(), suite: suite.clone() };
            entries.iter().any(|entry| entry.serves(&origin))
        })
    })
}

/// 저장소를 `.sources` 파일의 내용으로 바꾼다. 서명 키가 없거나 읽을 수 없으면 `None`.
pub fn render(repository: &Repository) -> Option<String> {
    let RepositorySource::Apt { types, uris, suites, components, architectures, signing_key } = &repository.source
    else {
        return None;
    };
    // 프로필의 글을 그대로 옮기지 않고, 공개 키로 읽은 것만 다시 적는다.
    let key = keys::armor(&keys::decode(signing_key.as_deref()?.as_bytes())?);
    let mut text = format!("Types: {}\nURIs: {}\nSuites: {}\n", types.join(" "), uris.join(" "), suites.join(" "));
    if !components.is_empty() {
        text += &format!("Components: {}\n", components.join(" "));
    }
    if !architectures.is_empty() {
        text += &format!("Architectures: {}\n", architectures.join(" "));
    }
    text += "Signed-By:\n";
    for line in key.lines() {
        text += &format!(" {}\n", if line.is_empty() { "." } else { line });
    }
    Some(text)
}

/// 새로 만들 저장소 파일의 이름(확장자 없음). 원래 이름을 써야 프로그램이 스스로 저장소를
/// 등록할 때 겹치지 않는다. `taken`은 이미 있는 이름.
pub fn file_stem(repository: &Repository, taken: impl Fn(&str) -> bool) -> String {
    let name = repository.id.split_once(':').map_or("", |(_, name)| name);
    let stem = safe_id(name);
    if stem == "ubuntu" || taken(&stem) { format!("{stem}-program-memory") } else { stem }
}

impl Entry {
    pub fn serves(&self, origin: &Origin) -> bool {
        let same = |a: &str, b: &str| a.trim_end_matches('/') == b.trim_end_matches('/');
        self.uris.iter().any(|uri| same(&without_credentials(uri), &without_credentials(&origin.uri)))
            && self.suites.iter().any(|suite| same(suite, &origin.suite))
    }

    /// Ubuntu 기본 저장소. 국내 미러로 바꿔도 `ubuntu.sources`나 `sources.list`에 있다.
    pub fn is_ubuntu(&self) -> bool {
        let first = self.uris.first().map_or("", String::as_str);
        let host = host(first);
        host == "ubuntu.com"
            || host.ends_with(".ubuntu.com")
            || self.file == "ubuntu"
            || (self.file == "sources" && first.trim_end_matches('/').ends_with("/ubuntu") && ppa(first).is_none())
    }

    pub fn has_credentials(&self) -> bool {
        self.uris.iter().any(|uri| authority(uri).contains('@'))
    }

    pub fn host(&self) -> String {
        self.uris.first().map(|uri| host(uri).to_string()).unwrap_or_default()
    }

    /// 프로필에 담을 모양으로 바꾼다. 서명 키를 찾지 못하면 `signing_key`가 `None`이다.
    pub fn to_repository(&self, paths: &Paths) -> Repository {
        let (id, kind) = match self.uris.first().and_then(|uri| ppa(uri)) {
            Some(name) => (format!("ppa:{name}"), RepositoryKind::Ppa),
            None => (format!("apt:{}", safe_id(&self.file)), RepositoryKind::Apt),
        };
        Repository {
            id,
            kind,
            label: label(&self.uris),
            source: RepositorySource::Apt {
                types: self.types.clone(),
                uris: self.uris.clone(),
                suites: self.suites.clone(),
                components: self.components.clone(),
                architectures: self.architectures.clone(),
                signing_key: self.signing_key(paths).map(|key| keys::armor(&key)),
            },
        }
    }

    fn signing_key(&self, paths: &Paths) -> Option<Vec<u8>> {
        let Some(signed_by) = &self.signed_by else { return shared_keys(paths) };
        if signed_by.contains("-----BEGIN") {
            return keys::decode(signed_by.as_bytes());
        }
        // 파일 여러 개를 적을 수 있다. 하나라도 못 읽으면 반쪽 키를 담지 않는다.
        let mut key = Vec::new();
        for path in signed_by.split([',', ' ', '\n']).filter(|p| !p.is_empty()) {
            let file = fs::read(paths.root.join(path.strip_prefix('/')?)).ok()?;
            key.extend(keys::decode(&file)?);
        }
        (!key.is_empty()).then_some(key)
    }
}

/// `Signed-By`가 없는 저장소는 apt가 공용 키를 모두 믿는다. Ubuntu 자체 키만 빼고 함께 담는다.
fn shared_keys(paths: &Paths) -> Option<Vec<u8>> {
    let apt = paths.root.join("etc/apt");
    let mut files: Vec<_> = fs::read_dir(apt.join("trusted.gpg.d"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.path())
        .filter(|path| !is_ubuntu_keyring(path))
        .collect();
    files.sort();
    files.push(apt.join("trusted.gpg"));
    let key: Vec<u8> = files
        .iter()
        .filter_map(|path| keys::decode(&fs::read(path).ok()?))
        .flatten()
        .collect();
    (!key.is_empty()).then_some(key)
}

fn is_ubuntu_keyring(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("ubuntu-keyring-"))
}

/// "https://user:pass@example.com/deb" → "user:pass@example.com"
fn authority(uri: &str) -> &str {
    uri.split_once("://").map_or("", |(_, rest)| rest.split('/').next().unwrap_or_default())
}

fn host(uri: &str) -> &str {
    let authority = authority(uri);
    authority.rsplit('@').next().unwrap_or(authority)
}

fn without_credentials(uri: &str) -> String {
    match authority(uri).rsplit_once('@') {
        Some((credentials, _)) => uri.replacen(&format!("{credentials}@"), "", 1),
        None => uri.to_string(),
    }
}

/// "https://ppa.launchpadcontent.net/owner/name/ubuntu" → "owner/name"
fn ppa(uri: &str) -> Option<String> {
    if !matches!(host(uri), "ppa.launchpadcontent.net" | "ppa.launchpad.net") {
        return None;
    }
    let mut path = uri.split_once("://")?.1.split('/').skip(1);
    let (owner, name) = (path.next()?, path.next()?);
    (!owner.is_empty() && !name.is_empty()).then(|| format!("{owner}/{name}"))
}

/// 프로필 ID에 쓸 수 있는 글자만 남긴다.
fn safe_id(name: &str) -> String {
    let id: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '-' })
        .collect();
    let id = id.trim_start_matches(['.', '_', '-']);
    if id.is_empty() { "repository".into() } else { id.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PPA: &str = "\
Types: deb
URIs: https://ppa.launchpadcontent.net/obsproject/obs-studio/ubuntu/
Suites: noble
Components: main
Signed-By:
 -----BEGIN PGP PUBLIC KEY BLOCK-----
 .
 mQECAwQF
 -----END PGP PUBLIC KEY BLOCK-----
";

    fn origin(uri: &str, suite: &str) -> Origin {
        Origin { uri: uri.into(), suite: suite.into() }
    }

    fn no_files() -> Paths {
        Paths { root: "/nonexistent".into(), home: None }
    }

    #[test]
    fn names_every_place_a_repository_points_to() {
        let label = |uris: &[&str]| label(&uris.iter().map(ToString::to_string).collect::<Vec<_>>());
        assert_eq!(label(&["https://a.example.com/x", "https://a.example.com/y"]), "a.example.com");
        assert_eq!(label(&["http://archive.ubuntu.com/ubuntu", "https://b.example.com/"]), "archive.ubuntu.com, b.example.com");
        assert_eq!(label(&["https://ppa.launchpadcontent.net/a/b/ubuntu"]), "ppa:a/b");
    }

    #[test]
    fn reads_a_ppa_with_its_key() {
        let entries = parse_deb822("obsproject-ubuntu-obs-studio-noble", PPA);
        assert_eq!(entries.len(), 1);
        assert!(entries[0].serves(&origin("https://ppa.launchpadcontent.net/obsproject/obs-studio/ubuntu", "noble")));
        let repository = entries[0].to_repository(&no_files());
        assert_eq!(repository.id, "ppa:obsproject/obs-studio");
        let RepositorySource::Apt { signing_key, .. } = repository.source else { panic!() };
        assert!(signing_key.unwrap().contains("mQECAwQF"));
    }

    #[test]
    fn reads_one_line_sources() {
        let entries = parse_list(
            "docker",
            "# 설명\ndeb-src https://a.com/x noble main\n\
             deb [arch=amd64 signed-by=/etc/apt/keyrings/docker.asc] https://download.docker.com/linux/ubuntu noble stable # 메모\n",
        );
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].architectures, ["amd64"]);
        assert_eq!(entries[0].components, ["stable"]);
        assert!(!entries[0].is_ubuntu());
        let repository = entries[0].to_repository(&no_files());
        assert_eq!((repository.id.as_str(), repository.label.as_str()), ("apt:docker", "download.docker.com"));
        // 키 파일이 없으면 서명 없이 추가하지 않도록 빈 값으로 둔다.
        assert!(matches!(repository.source, RepositorySource::Apt { signing_key: None, .. }));
    }

    /// VS Code 설치 안내가 쓰는 모양. apt는 아키텍처를 쉼표로 나눠도 받아들인다.
    #[test]
    fn reads_architectures_split_by_commas() {
        let text = "Types: deb\nURIs: https://packages.microsoft.com/repos/code\nSuites: stable\n\
                    Components: main\nArchitectures: amd64,arm64, armhf\n";
        let entry = &parse_deb822("vscode", text)[0];
        assert_eq!(entry.architectures, ["amd64", "arm64", "armhf"]);
        crate::profile::check::repository(&entry.to_repository(&no_files())).unwrap();
    }

    #[test]
    fn skips_disabled_sources() {
        assert!(parse_deb822("x", &format!("Enabled: no\n{PPA}")).is_empty());
        assert!(parse_list("x", "# deb https://a.com/x noble main\n").is_empty());
    }

    #[test]
    fn knows_ubuntu_repositories_and_mirrors() {
        let list = |file, uri: &str| parse_list(file, &format!("deb {uri} noble main"))[0].is_ubuntu();
        assert!(list("ubuntu", "http://mirror.kakao.com/ubuntu/"));
        assert!(list("sources", "http://mirror.kakao.com/ubuntu/"));
        assert!(list("anything", "http://kr.archive.ubuntu.com/ubuntu/"));
        assert!(!list("sources", "https://dl.google.com/linux/chrome/deb/"));
        assert!(!list("sources", "https://ppa.launchpadcontent.net/a/b/ubuntu/"));
        assert!(!list("evil", "https://notubuntu.com/ubuntu"));
    }

    #[test]
    fn knows_when_some_ubuntu_lists_are_missing() {
        let root = std::env::temp_dir().join(format!("program-memory-lists-{}", std::process::id()));
        let lists = root.join("var/lib/apt/lists");
        fs::create_dir_all(&lists).unwrap();
        let paths = Paths { root: root.clone(), home: None };
        let entries = parse_deb822(
            "ubuntu",
            "Types: deb\nURIs: http://kr.archive.ubuntu.com/ubuntu/\nSuites: noble noble-updates\nComponents: main universe\n",
        );
        let complete = || has_all_ubuntu_lists(&entries, &paths, "noble", "amd64");
        let add = |name: &str| fs::write(lists.join(format!("kr.archive.ubuntu.com_ubuntu_dists_{name}")), "").unwrap();

        let empty = complete();
        add("noble_main_binary-amd64_Packages");
        add("noble-updates_universe_binary-amd64_Packages");
        let fresh_install = complete();
        add("noble_universe_binary-amd64_Packages.lz4");
        let updated = complete();
        let no_entries = has_all_ubuntu_lists(&[], &paths, "noble", "amd64");
        fs::remove_dir_all(root).unwrap();
        assert_eq!((empty, fresh_install, updated, no_entries), (false, false, true, false));
    }

    #[test]
    fn finds_credentials_in_addresses() {
        let entry = &parse_list("private", "deb https://me:s3cret@repo.example.com/deb stable main")[0];
        assert!(entry.has_credentials());
        assert_eq!(entry.host(), "repo.example.com");
        assert!(entry.serves(&origin("https://repo.example.com/deb", "stable")));
    }
}
