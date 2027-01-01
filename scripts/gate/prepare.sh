#!/usr/bin/env bash
# 가상 머신 A에 검증용 프로그램을 설치하고 설정을 바꾼다. 가상 머신이 아니면 실행하지 않는다.
# 사용법: bash prepare.sh
set -u

if ! systemd-detect-virt --quiet --vm; then
  echo "가상 머신이 아니라서 멈춥니다. 이 스크립트는 프로그램과 설정을 실제로 바꿉니다." >&2
  exit 1
fi
if [ "$(id -u)" = 0 ]; then
  echo "sudo 없이 실행하세요. 설정은 로그인한 사용자의 것을 바꿔야 합니다." >&2
  exit 1
fi

failed=()
step() {
  local name=$1
  shift
  echo "== $name"
  "$@" || failed+=("$name")
}
apt_install() { sudo DEBIAN_FRONTEND=noninteractive apt-get install -y "$@"; }
installed() { [ "$(dpkg-query -W -f='${db:Status-Status}' "$1" 2>/dev/null)" = installed ]; }

# 서명 키를 받아 저장소를 추가하고 설치한다: 이름, 키 주소, 저장소 주소, 배포판
add_and_install() {
  local package=$1 key=$2 uri=$3 suite=$4
  installed "$package" && return
  local keyring=/usr/share/keyrings/gate-$package.gpg
  wget -qO- "$key" | gpg --dearmor | sudo tee "$keyring" >/dev/null
  [ "${PIPESTATUS[0]}" = 0 ] || return 1
  printf 'Types: deb\nURIs: %s\nSuites: %s\nComponents: main\nArchitectures: amd64\nSigned-By: %s\n' \
    "$uri" "$suite" "$keyring" | sudo tee "/etc/apt/sources.list.d/$package.sources" >/dev/null
  sudo apt-get update && apt_install "$package"
}
ppa_git() { sudo add-apt-repository -y ppa:git-core/ppa && apt_install git; }
flathub_app() {
  sudo flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo &&
    sudo flatpak install -y --noninteractive flathub com.github.tchx84.Flatseal
}

# 화면이 없으면 서버로 보고, 서버에서 쓸 만한 것을 설치한다.
has_desktop() { installed gnome-shell; }

step "저장소 목록 갱신" sudo apt-get update
if has_desktop; then
  step "기본 저장소의 프로그램" apt_install \
    htop tmux jq ripgrep fzf tree ncdu zsh cmake sqlite3 p7zip-full gnome-tweaks gparted shellcheck \
    ibus-hangul flatpak
  step "VS Code (외부 저장소)" add_and_install code \
    https://packages.microsoft.com/keys/microsoft.asc https://packages.microsoft.com/repos/code stable
else
  step "기본 저장소의 프로그램" apt_install \
    jq ripgrep fzf tree ncdu zsh cmake sqlite3 p7zip-full shellcheck nginx redis-server postgresql \
    fail2ban certbot borgbackup iperf3 nmap
fi
step "Node.js (외부 저장소)" add_and_install nodejs \
  https://deb.nodesource.com/gpgkey/nodesource-repo.gpg.key https://deb.nodesource.com/node_24.x nodistro
step "git (PPA)" ppa_git
step "hello-world (snap)" sudo snap install hello-world
step "kubectl (classic snap)" sudo snap install kubectl --classic
has_desktop && step "Flatseal (Flathub)" flathub_app

set_all() {
  local ok=0 schema key value
  while read -r schema key value; do
    gsettings set "$schema" "$key" "$value" || ok=1
  done <<'SETTINGS'
org.gnome.desktop.interface color-scheme prefer-dark
org.gnome.desktop.interface gtk-theme Yaru-blue-dark
org.gnome.desktop.interface icon-theme Yaru-blue
org.gnome.desktop.background picture-options centered
org.gnome.desktop.interface text-scaling-factor 1.1
org.gnome.shell.extensions.dash-to-dock dock-position BOTTOM
org.gnome.shell.extensions.dash-to-dock dash-max-icon-size 36
org.gnome.shell favorite-apps ['org.gnome.Nautilus.desktop', 'firefox_firefox.desktop', 'com.microsoft.VSCode.desktop']
org.gnome.desktop.peripherals.mouse speed 0.3
org.gnome.desktop.peripherals.touchpad speed 0.2
org.gnome.desktop.peripherals.keyboard delay 300
org.gnome.desktop.peripherals.keyboard repeat-interval 20
org.gnome.desktop.input-sources sources [('xkb', 'us'), ('ibus', 'hangul')]
org.gnome.settings-daemon.plugins.color night-light-enabled true
org.gnome.settings-daemon.plugins.color night-light-temperature 3500
org.gtk.gtk4.Settings.FileChooser show-hidden true
org.gnome.desktop.interface clock-show-weekday true
org.gnome.desktop.interface show-battery-percentage true
org.gnome.desktop.interface enable-hot-corners true
SETTINGS
  return $ok
}
has_desktop && step "설정 15개" set_all

echo
if [ ${#failed[@]} -gt 0 ]; then
  echo "하지 못한 것 ${#failed[@]}개:"
  printf '  %s\n' "${failed[@]}"
  echo "인터넷을 확인하고 다시 실행하세요. 이미 된 것은 건너뜁니다."
  exit 1
fi
if has_desktop; then
  echo "모두 준비했습니다. 로그아웃했다가 다시 로그인한 뒤 snapshot.sh를 실행하세요."
else
  echo "모두 준비했습니다. 이제 snapshot.sh를 실행하세요."
fi
