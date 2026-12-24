//! 연결된 드라이브와, 어떤 폴더가 포맷하면 지워지는지.

use std::{collections::HashSet, path::Path};

use serde::{Deserialize, Serialize};

use crate::{
    profile::Place as Searched,
    runner::{Program, RunError, Runner},
};

/// 포맷하거나 껐을 때 그 폴더의 파일이 남는지
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Place {
    /// 다른 물리 디스크나 네트워크
    Safe,
    /// OS와 같은 물리 디스크
    SystemDisk,
    /// 끄면 지워지는 메모리
    Memory,
    /// 알아내지 못함. 안전하다고 하지 않는다.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Drive {
    pub path: String,
    pub label: String,
    /// 예: "57.3G"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    pub place: Place,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SaveDir {
    pub place: Place,
    pub writable: bool,
}

/// 다른 컴퓨터에 있는 폴더. 가상 머신의 공유 폴더도 포맷과 관계없다.
const REMOTE: &[&str] = &[
    "nfs", "nfs4", "cifs", "smb3", "9p", "virtiofs", "vboxsf", "fuse.sshfs", "fuse.gvfsd-fuse", "fuse.vmhgfs-fuse",
];
const MEMORY: &[&str] = &["tmpfs", "ramfs", "devtmpfs"];

/// 저장할 드라이브로 보여 주지 않는 곳
const HIDDEN: &[&str] = &["/boot", "/snap", "/var"];

#[derive(Debug, Deserialize)]
struct Lsblk {
    blockdevices: Vec<Device>,
}

#[derive(Debug, Deserialize)]
struct Device {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    label: Option<String>,
    model: Option<String>,
    size: Option<String>,
    #[serde(default)]
    ro: bool,
    /// 연결되지 않은 장치는 `[null]`
    #[serde(default)]
    mountpoints: Vec<Option<String>>,
    #[serde(default)]
    children: Vec<Device>,
}

#[derive(Debug, Deserialize)]
struct Findmnt {
    filesystems: Vec<Mount>,
}

#[derive(Debug, Deserialize)]
struct Mount {
    source: Option<String>,
    fstype: String,
}

/// 포맷할 디스크가 아닌 곳에 연결된 드라이브
pub fn list(runner: &dyn Runner) -> Result<Vec<Drive>, RunError> {
    let disks = disks(runner)?;
    let system = system_disks(runner, &disks)?;
    let mut drives = Vec::new();
    for disk in disks.iter().filter(|d| d.kind == "disk" && !system.contains(d.path.as_str())) {
        for device in disk.flatten().filter(|d| !d.ro) {
            let mounts = device.mountpoints.iter().flatten();
            for path in mounts.filter(|p| p.starts_with('/') && !is_hidden(p)) {
                drives.push(Drive {
                    path: path.clone(),
                    label: label(disk, device, path),
                    size: device.size.clone(),
                    // `/`의 디스크를 모르면 어느 것도 안전하다고 할 수 없다.
                    place: if system.is_empty() { Place::Unknown } else { Place::Safe },
                });
            }
        }
    }
    drives.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(drives)
}

/// 프로필이 있을 만한 드라이브. 저장할 때와 달리 OS와 같은 디스크의 다른 파티션과
/// 읽기 전용 USB도 본다.
pub fn searchable(runner: &dyn Runner) -> Result<Vec<Searched>, RunError> {
    let mut places = Vec::new();
    for disk in disks(runner)?.iter().filter(|d| d.kind != "loop") {
        for device in disk.flatten() {
            let mounts = device.mountpoints.iter().flatten();
            for path in mounts.filter(|p| *p != "/" && p.starts_with('/') && !is_hidden(p)) {
                places.push(Searched { path: path.into(), label: label(disk, device, path) });
            }
        }
    }
    places.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(places)
}

fn label(disk: &Device, device: &Device, path: &str) -> String {
    let name = device.label.as_deref().or(disk.model.as_deref()).map(str::trim);
    name.filter(|n| !n.is_empty()).unwrap_or(path).to_string()
}

pub fn check_dir(runner: &dyn Runner, dir: &Path) -> Result<SaveDir, RunError> {
    if !dir.is_absolute() || !dir.is_dir() {
        return Ok(SaveDir { place: Place::Unknown, writable: false });
    }
    let writable = rustix::fs::access(dir, rustix::fs::Access::WRITE_OK | rustix::fs::Access::EXEC_OK).is_ok();
    Ok(SaveDir { place: place_of(runner, dir)?, writable })
}

fn place_of(runner: &dyn Runner, dir: &Path) -> Result<Place, RunError> {
    let Some(mount) = mount_of(runner, &dir.to_string_lossy())? else { return Ok(Place::Unknown) };
    if MEMORY.contains(&mount.fstype.as_str()) {
        return Ok(Place::Memory);
    }
    if REMOTE.contains(&mount.fstype.as_str()) {
        return Ok(Place::Safe);
    }
    let disks = disks(runner)?;
    let system = system_disks(runner, &disks)?;
    let here = disks_of(&disks, &mount);
    Ok(if system.is_empty() || here.is_empty() {
        Place::Unknown
    } else if here.is_disjoint(&system) {
        Place::Safe
    } else {
        Place::SystemDisk
    })
}

fn system_disks<'a>(runner: &dyn Runner, disks: &'a [Device]) -> Result<HashSet<&'a str>, RunError> {
    Ok(mount_of(runner, "/")?.map(|mount| disks_of(disks, &mount)).unwrap_or_default())
}

/// 파일 시스템이 놓인 물리 디스크. LVM이나 RAID면 여러 개일 수 있다.
fn disks_of<'a>(disks: &'a [Device], mount: &Mount) -> HashSet<&'a str> {
    let Some(source) = &mount.source else { return HashSet::new() };
    // btrfs는 "/dev/sda2[/@home]"으로 나온다.
    let source = source.split('[').next().unwrap_or_default();
    disks
        .iter()
        .filter(|disk| disk.kind == "disk" && disk.flatten().any(|device| device.path == source))
        .map(|disk| disk.path.as_str())
        .collect()
}

fn mount_of(runner: &dyn Runner, dir: &str) -> Result<Option<Mount>, RunError> {
    match runner.run(Program::Findmnt, &["--json", "--output=SOURCE,FSTYPE", "--target", dir]) {
        // 같은 곳에 여러 번 연결했으면 마지막 것이 보인다.
        Ok(text) => Ok(parse::<Findmnt>(&text)?.filesystems.pop()),
        Err(RunError::Failed(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

fn disks(runner: &dyn Runner) -> Result<Vec<Device>, RunError> {
    let columns = "--output=PATH,TYPE,LABEL,MODEL,SIZE,RO,MOUNTPOINTS";
    let text = runner.run(Program::Lsblk, &["--json", "--tree", columns])?;
    Ok(parse::<Lsblk>(&text)?.blockdevices)
}

fn parse<T: for<'de> Deserialize<'de>>(text: &str) -> Result<T, RunError> {
    serde_json::from_str(text).map_err(|e| RunError::Failed(e.to_string()))
}

fn is_hidden(path: &str) -> bool {
    HIDDEN.iter().any(|hidden| Path::new(path).starts_with(hidden))
}

impl Device {
    /// 자신과 그 안의 파티션, 암호화, LVM 장치
    fn flatten(&self) -> Box<dyn Iterator<Item = &Device> + '_> {
        Box::new(std::iter::once(self).chain(self.children.iter().flat_map(Device::flatten)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::fake::FakeRunner;

    /// 암호화한 LVM에 Ubuntu를 설치하고 USB와 두 번째 디스크를 연결한 PC
    const LSBLK: &str = r#"{"blockdevices": [
      {"path":"/dev/loop0","type":"loop","label":null,"model":null,"size":"74M","ro":true,"mountpoints":["/snap/core22/1"]},
      {"path":"/dev/nvme0n1","type":"disk","label":null,"model":"Samsung SSD","size":"477G","ro":false,"mountpoints":[null],"children":[
        {"path":"/dev/nvme0n1p1","type":"part","label":null,"model":null,"size":"1G","ro":false,"mountpoints":["/boot/efi"]},
        {"path":"/dev/nvme0n1p2","type":"part","label":"DATA","model":null,"size":"100G","ro":false,"mountpoints":["/mnt/same"]},
        {"path":"/dev/nvme0n1p3","type":"part","label":null,"model":null,"size":"376G","ro":false,"mountpoints":[null],"children":[
          {"path":"/dev/mapper/crypt","type":"crypt","label":null,"model":null,"size":"376G","ro":false,"mountpoints":[null],"children":[
            {"path":"/dev/mapper/vg-root","type":"lvm","label":null,"model":null,"size":"376G","ro":false,"mountpoints":["/"]}]}]}]},
      {"path":"/dev/sda","type":"disk","label":null,"model":"DataTraveler 3.0","size":"57.3G","ro":false,"mountpoints":[null],"children":[
        {"path":"/dev/sda1","type":"part","label":null,"model":null,"size":"57.3G","ro":false,"mountpoints":["/media/kim/1234-ABCD"]}]},
      {"path":"/dev/sdb","type":"disk","label":null,"model":"WDC","size":"1.8T","ro":false,"mountpoints":[null],"children":[
        {"path":"/dev/sdb1","type":"part","label":"BACKUP","model":null,"size":"1.8T","ro":false,"mountpoints":["/mnt/data"]},
        {"path":"/dev/sdb2","type":"part","label":null,"model":null,"size":"8G","ro":false,"mountpoints":["[SWAP]"]}]},
      {"path":"/dev/sr0","type":"rom","label":"CD","model":"DVD","size":"1G","ro":false,"mountpoints":["/media/kim/CD"]}
    ]}"#;

    fn mount(source: &str, fstype: &str) -> String {
        format!(r#"{{"filesystems":[{{"source":"{source}","fstype":"{fstype}"}}]}}"#)
    }

    /// `/tmp`가 주어진 장치에 있는 PC
    fn place(source: &str, fstype: &str) -> Place {
        let args = "--json --output=SOURCE,FSTYPE --target /";
        let runner = FakeRunner::default()
            .with(Program::Findmnt, &format!("{args}tmp"), &mount(source, fstype))
            .with(Program::Findmnt, args, &mount("/dev/mapper/vg-root", "ext4"))
            .with(Program::Lsblk, "", LSBLK);
        check_dir(&runner, Path::new("/tmp")).unwrap().place
    }

    #[test]
    fn compares_physical_disks() {
        assert_eq!(place("/dev/mapper/vg-root", "ext4"), Place::SystemDisk);
        // 같은 디스크의 다른 파티션도 포맷할 때 지워질 수 있다.
        assert_eq!(place("/dev/nvme0n1p2", "ext4"), Place::SystemDisk);
        assert_eq!(place("/dev/sda1", "vfat"), Place::Safe);
        assert_eq!(place("/dev/sdb1[/@home]", "btrfs"), Place::Safe);
    }

    #[test]
    fn knows_memory_network_and_admits_the_rest() {
        assert_eq!(place("tmpfs", "tmpfs"), Place::Memory);
        assert_eq!(place("nas:/home", "nfs4"), Place::Safe);
        assert_eq!(place("shared", "vboxsf"), Place::Safe);
        assert_eq!(place("overlay", "overlay"), Place::Unknown);
        // 디스크 이미지 파일은 어느 디스크에 있는지 알 수 없다.
        assert_eq!(place("/dev/loop0", "ext4"), Place::Unknown);
    }

    #[test]
    fn lists_drives_that_survive_formatting() {
        let runner = FakeRunner::default()
            .with(Program::Findmnt, "", &mount("/dev/mapper/vg-root", "ext4"))
            .with(Program::Lsblk, "", LSBLK);
        let drives = list(&runner).unwrap();
        let found: Vec<_> = drives.iter().map(|d| (d.path.as_str(), d.label.as_str())).collect();
        assert_eq!(found, [("/media/kim/1234-ABCD", "DataTraveler 3.0"), ("/mnt/data", "BACKUP")]);
        assert!(drives.iter().all(|d| d.place == Place::Safe));
    }

    #[test]
    fn searches_every_drive_but_the_system() {
        let runner = FakeRunner::default().with(Program::Lsblk, "", LSBLK);
        let places = searchable(&runner).unwrap();
        let paths: Vec<_> = places.iter().map(|p| p.path.to_str().unwrap()).collect();
        assert_eq!(paths, ["/media/kim/1234-ABCD", "/media/kim/CD", "/mnt/data", "/mnt/same"]);
    }

    #[test]
    fn a_missing_folder_is_not_writable() {
        let missing = SaveDir { place: Place::Unknown, writable: false };
        for dir in ["/nonexistent", "relative", ""] {
            assert_eq!(check_dir(&FakeRunner::default(), Path::new(dir)).unwrap(), missing);
        }
    }
}
