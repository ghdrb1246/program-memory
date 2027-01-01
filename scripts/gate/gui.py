#!/usr/bin/python3
"""데스크톱 앱을 사람처럼 조작한다. 화면 읽기 프로그램이 쓰는 길(AT-SPI)로 글자를 읽고 단추를 누른다.

앱에 시험용 코드를 넣지 않으며, Ubuntu 데스크톱에 처음부터 있는 것만 쓴다. check.sh가 불러 쓴다.
사용법: gui.py record <저장할 폴더> <화면 폴더>
        gui.py restore <프로필 이름> <결과를 저장할 폴더> <화면 폴더>   암호는 표준 입력으로 받는다
"""
import os
import atexit
import subprocess
import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, Gio, GLib  # noqa: E402

APP = "program-memory"


class Stuck(Exception):
    pass


class Keyboard:
    """GNOME의 원격 조작 기능으로 글쇠를 누른다. 암호 창처럼 앱이 아닌 창에도 들어간다."""

    NAME = "org.gnome.Mutter.RemoteDesktop"

    def __init__(self):
        self.bus = Gio.bus_get_sync(Gio.BusType.SESSION)
        (self.path,) = self.call("/org/gnome/Mutter/RemoteDesktop", self.NAME, "CreateSession")
        self.session("Start")
        atexit.register(self.session, "Stop")
        time.sleep(1)

    def call(self, path, interface, method, args=None):
        return self.bus.call_sync(self.NAME, path, interface, method, args, None, 0, 10000, None).unpack()

    def session(self, method, args=None):
        self.call(self.path, self.NAME + ".Session", method, args)

    def key(self, keysym):
        for pressed in (True, False):
            self.session("NotifyKeyboardKeysym", GLib.Variant("(ub)", (keysym, pressed)))
            time.sleep(0.03)

    def type(self, text):
        for char in text:
            self.key(ord(char))

    def enter(self):
        self.key(0xFF0D)

    def select_all(self):
        self.hold(0xFFE3, [ord("a")])

    def hold(self, modifier, keysyms):
        self.session("NotifyKeyboardKeysym", GLib.Variant("(ub)", (modifier, True)))
        for keysym in keysyms:
            self.key(keysym)
            time.sleep(0.1)
        self.session("NotifyKeyboardKeysym", GLib.Variant("(ub)", (modifier, False)))


def focus(keyboard):
    """앱 창을 맨 앞으로. 업데이트 알림 같은 다른 창이 앞에 있으면 글쇠가 그쪽으로 들어간다."""
    for tabs in range(1, 6):
        app = application(APP)
        windows = [app.get_child_at_index(i) for i in range(app.get_child_count())] if app else []
        if any(w and w.get_state_set().contains(Atspi.StateType.ACTIVE) for w in windows):
            return
        print("앱 창이 앞에 있지 않아 Alt+Tab을 누릅니다")
        keyboard.hold(0xFFE9, [0xFF09] * tabs)
        time.sleep(1.5)


def walk(node, tables, depth=0):
    """보이는 것을 위에서부터 차례로: (깊이, 대상, 역할, 이름, 글). 표는 줄이 많으면 느려 필요할 때만 읽는다."""
    if node is None or depth > 60:
        return
    try:
        role, name = node.get_role_name(), node.get_name() or ""
        text = ""
        if node.get_text_iface():
            text = Atspi.Text.get_text(node, 0, -1).replace("\ufffc", "")
        if role == "table" and not tables:
            return
        children = [node.get_child_at_index(i) for i in range(node.get_child_count())]
    except GLib.Error:
        return  # 읽는 동안 사라진 것
    yield depth, node, role, name.strip(), text.strip()
    for child in children:
        yield from walk(child, tables, depth + 1)


def application(name):
    desktop = Atspi.get_desktop(0)
    for i in range(desktop.get_child_count()):
        app = desktop.get_child_at_index(i)
        if app and app.get_name() == name:
            return app
    return None


class App:
    def __init__(self, screens):
        self.screens = screens

    def open(self):
        # 로그인한 화면에서 앱 목록으로 연 것과 같은 환경으로 켠다.
        # 앱을 닫아도 flatpak이 켠 gpg-agent가 남아 같은 이름을 다시 쓸 수 없으므로 매번 다른 이름을 쓴다.
        self.unit = f"program-memory-check-{time.time_ns()}"
        subprocess.run(["systemd-run", "--user", "--collect", "--quiet", "--unit", self.unit, APP], check=True)
        self.wait("무엇을 할까요?")

    def close(self):
        subprocess.run(["systemctl", "--user", "stop", self.unit], check=False, stderr=subprocess.DEVNULL)

    def text(self, tables=False):
        lines = ((depth, name or text) for depth, _, _, name, text in walk(application(APP), tables))
        return "\n".join(f"{'  ' * depth}{line}" for depth, line in lines if line)

    def keep(self, name):
        with open(f"{self.screens}/{name}.txt", "w", encoding="utf-8") as file:
            file.write(self.text(tables=True) + "\n")

    def has(self, wanted):
        return wanted in self.text()

    def until(self, what, test, seconds=60):
        end = time.time() + seconds
        while time.time() < end:
            found = test()
            if found:
                return found
            time.sleep(0.5)
        raise Stuck(f"{what}이(가) {seconds}초 동안 나오지 않았습니다")

    def wait(self, *texts, seconds=60):
        """글 가운데 하나가 나올 때까지 기다리고, 나온 글을 돌려준다."""
        return self.until(" 또는 ".join(texts), lambda: next((t for t in texts if self.has(t)), None), seconds)

    def find(self, roles, name):
        for _, node, role, label, _ in walk(application(APP), False):
            if role in roles and name in label:
                states = node.get_state_set()
                if states.contains(Atspi.StateType.ENABLED) and states.contains(Atspi.StateType.VISIBLE):
                    return node
        return None

    def press(self, name, roles=("push button", "button", "radio button"), seconds=60):
        node = self.until(f'"{name}" 단추', lambda: self.find(roles, name), seconds)
        if not Atspi.Action.do_action(node, 0):
            raise Stuck(f'"{name}" 단추를 누르지 못했습니다')
        time.sleep(0.5)


def record(app, folder):
    app.open()
    app.press("기록 시작")
    app.press("항목 고르기", seconds=120)
    app.wait("SSH 키, 비밀번호, 토큰은 저장하지 않습니다")
    app.keep("record-select")
    app.press("다음: 저장")
    app.wait("프로필 파일로 저장하세요")
    entry = app.until("저장 위치 칸", lambda: app.find(("entry", "text"), "저장 위치"))
    keyboard = Keyboard()
    fill(keyboard, entry, folder)
    time.sleep(2)
    app.keep("record-place")
    # 포맷할 디스크 안이면 한 번 더 묻는다.
    if app.find(("push button", "button"), "그래도 여기에 저장"):
        app.press("그래도 여기에 저장")
        app.press("그래도 여기에 저장")
    else:
        app.press("저장", seconds=10)
    app.wait("포맷 후 할 일")
    app.keep("record-saved")


def fill(keyboard, entry, text):
    """칸에 적고, 그대로 들어갔는지 본다. 그 사이 다른 창이 앞으로 나오기도 한다."""
    for _ in range(5):
        focus(keyboard)
        Atspi.Component.grab_focus(entry)
        time.sleep(1)
        keyboard.select_all()
        keyboard.type(text)
        time.sleep(1)
        typed = Atspi.Text.get_text(entry, 0, -1)
        if typed == text:
            return
        print(f"칸에 {typed!r}(이)가 들어가 다시 적습니다")
    raise Stuck(f"칸에 적지 못했습니다: {text}")


def choose_file(keyboard, path):
    """파일 창의 이름 칸에 전체 경로를 적는다. 창이 뜨면 이름 칸에 커서가 있다."""
    time.sleep(3)
    keyboard.select_all()
    keyboard.type(path)
    time.sleep(1)
    keyboard.enter()


def preview(app, profile):
    app.open()
    app.press("복원 시작")
    app.press(profile)
    app.press("미리보기", roles=("push button", "button"))
    app.wait("아직 아무것도 바뀌지 않았습니다")


def restore(app, profile, folder):
    password = sys.stdin.readline().rstrip("\n")
    preview(app, profile)
    app.keep("restore-preview")
    app.press("복원 시작")
    keyboard = Keyboard()
    asked = 0
    end = time.time() + 2400
    while not app.find(("push button", "button"), "결과 보기"):
        if password_window():
            asked += 1
            if asked > 3:
                raise Stuck("암호를 계속 묻습니다")
            time.sleep(1)
            keyboard.type(password)
            keyboard.enter()
            time.sleep(5)
        if time.time() > end:
            raise Stuck("복원이 끝나지 않았습니다")
        time.sleep(1)
    print(f"암호 창 {asked}번")
    app.press("결과 보기")
    app.wait("실패한 항목")
    app.keep("restore-result")
    focus(keyboard)
    app.press("결과 저장")
    choose_file(keyboard, f"{folder}/program-memory-result.txt")
    app.wait("저장했습니다:")
    print("결과 저장함")
    # 다시 열면 할 일이 없어야 한다. 글쇠 입력을 닫은 뒤에 새 창을 열면 Ubuntu 24.04의 바탕 화면(GNOME 46)이
    # 멈추므로, 닫기 전에 이어서 본다.
    app.close()
    time.sleep(2)
    again(app, profile)
    print("다시 열어 봄")


def again(app, profile):
    preview(app, profile)
    app.keep("restore-again")
    # 복원할 수 없는 항목만 남았을 때도 할 일이 없는 것이다.
    if not app.has("복원할 항목을 하나 이상 고르세요"):
        raise Stuck("다시 열었는데 할 일이 남아 있습니다")


def password_window():
    """GNOME이 띄운 관리자 암호 창"""
    shell = application("gnome-shell")
    return shell and any(role == "password text" for _, _, role, _, _ in walk(shell, False))


def main():
    what, *args = sys.argv[1:]
    app = App(args[-1])
    try:
        {"record": record, "restore": restore}[what](app, *args[:-1])
    except (Stuck, GLib.Error, subprocess.CalledProcessError) as error:
        print(error, file=sys.stderr)
        names = [Atspi.get_desktop(0).get_child_at_index(i) for i in range(Atspi.get_desktop(0).get_child_count())]
        print("지금 열린 앱:", ", ".join(x.get_name() for x in names if x), file=sys.stderr)
        subprocess.run(["systemctl", "--user", "--no-pager", "status", app.unit], check=False, stdout=sys.stderr)
        app.keep("stuck")
        return 1
    finally:
        app.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
