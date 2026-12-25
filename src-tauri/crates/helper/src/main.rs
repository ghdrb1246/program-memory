//! 관리자 권한으로 도는 도우미. 앱이 `pkexec`로 띄우고 표준 입출력으로 한 줄에 하나씩 일을 보낸다.
//! 할 수 있는 일은 `Op`에 적은 것뿐이고, 명령줄 인자는 받지 않는다.

use std::{
    io::{self, BufRead, Read, Write},
    process::ExitCode,
    sync::{
        Arc,
        atomic::AtomicBool,
        mpsc::{self, Receiver},
    },
    thread,
    time::Duration,
};

use program_memory_core::{
    ApiError, ErrorCode,
    platform::ubuntu::Paths,
    restore::{
        helper::Helper,
        protocol::{Op, Reply},
    },
    runner::SystemRunner,
};

/// 이만큼 할 일이 없으면 끝낸다. 권한이 있는 프로그램을 오래 남겨 두지 않는다.
const IDLE: Duration = Duration::from_secs(600);
/// 서명 키(최대 256KB)를 담은 저장소보다 넉넉한 크기
const MAX_LINE: u64 = 1024 * 1024;

fn main() -> ExitCode {
    if std::env::args_os().len() > 1 {
        eprintln!("이 프로그램은 '프로그램 기억' 앱이 부릅니다. 인자를 받지 않습니다.");
        return ExitCode::from(2);
    }
    if !rustix::process::geteuid().is_root() {
        eprintln!("관리자 권한이 필요합니다.");
        return ExitCode::from(2);
    }
    // pkexec는 자기를 띄운 스레드가 끝나면 도우미를 죽이게 해 둔다. 앱의 스레드는 잠깐 쉬면 끝나고,
    // 설치 도중에 죽으면 패키지 상태가 깨진다. 끝낼 때는 입력이 닫히는 것으로 안다.
    if let Err(e) = rustix::process::set_parent_process_death_signal(None) {
        eprintln!("{e}");
        return ExitCode::FAILURE;
    }
    let runner = SystemRunner::new(Arc::new(AtomicBool::new(false)));
    // root의 홈 폴더는 쓰지 않는다.
    let mut helper = Helper::new(&runner, Paths { root: "/".into(), home: None });
    let lines = read_lines();
    if reply(&Reply::Ready).is_err() {
        return ExitCode::SUCCESS;
    }
    // 앱이 꺼지면 입력이 닫힌다. 돌고 있던 설치는 마친 뒤에 여기로 온다.
    while let Ok(line) = lines.recv_timeout(IDLE) {
        let answer = match serde_json::from_slice::<Op>(&line) {
            Ok(op) => helper.handle(&op),
            Err(e) => Reply::Failed { error: ApiError::new(ErrorCode::Internal).detail(e.to_string()) },
        };
        if reply(&answer).is_err() {
            break;
        }
    }
    ExitCode::SUCCESS
}

fn read_lines() -> Receiver<Vec<u8>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut input = io::stdin().lock();
        loop {
            let mut line = Vec::new();
            match input.by_ref().take(MAX_LINE).read_until(b'\n', &mut line) {
                // 줄이 끝나지 않았으면 너무 길거나 도중에 끊긴 것이다.
                Ok(_) if line.last() == Some(&b'\n') => {
                    if sender.send(line).is_err() {
                        break;
                    }
                }
                _ => break,
            }
        }
    });
    receiver
}

fn reply(reply: &Reply) -> io::Result<()> {
    let mut output = io::stdout().lock();
    serde_json::to_writer(&mut output, reply)?;
    output.write_all(b"\n")?;
    output.flush()
}
