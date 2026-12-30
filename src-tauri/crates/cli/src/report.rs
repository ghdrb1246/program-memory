//! 복원 결과와 로그를 저장할 글. GUI의 src/features/log/logText.ts와 같은 모양이다.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};
use program_memory_core::{ApiError, journal::Level, log_file, plan::Verdict, restore::Status};

use crate::{
    flow::{self, APP_VERSION, Here, Item, Opened, Progress},
    messages::Lang,
    term::clean,
};

pub struct Report<'a> {
    pub lang: Lang,
    pub here: &'a Here,
    pub opened: &'a Opened,
    pub items: &'a [Item],
    pub progress: &'a Progress,
    pub started_at: &'a str,
}

/// "2026-12-30 21:40"
pub fn now() -> String {
    Local::now().format("%Y-%m-%d %H:%M").to_string()
}

/// 이 컴퓨터의 시간대로 바꾼다. 읽을 수 없으면 그대로 둔다.
pub fn local_time(time: &str, format: &str) -> String {
    DateTime::parse_from_rfc3339(time).map_or_else(|_| time.into(), |t| t.with_timezone(&Local).format(format).to_string())
}

/// `apt`는 마지막 줄에 까닭을 적는다. 전체는 로그에 있다.
pub fn last_line(cause: &str) -> &str {
    cause.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or(cause).trim()
}

impl Report<'_> {
    pub fn save(&self, dir: &Path) -> Result<PathBuf, ApiError> {
        let name = format!(
            "program-memory-{}-{}",
            self.lang.pick("복원", "restore"),
            self.started_at.replace(' ', "-").replace(':', "")
        );
        let names = std::iter::once(name.clone()).chain((2..100).map(|n| format!("{name}-{n}")));
        let path = names.map(|name| dir.join(format!("{name}.{}", log_file::EXTENSION))).find(|path| !path.exists());
        let path = path.unwrap_or_else(|| dir.join(name));
        log_file::save(&path, &self.text(), std::env::home_dir().as_deref())
    }

    pub fn text(&self) -> String {
        let lang = self.lang;
        let mut lines = vec![
            format!("{} {APP_VERSION} · {}", lang.pick("프로그램 기억", "Program Memory"), lang.pick("복원하기", "Restore")),
            format!(
                "{} {} · {} · {} {}",
                lang.pick("시작", "Started"),
                self.started_at,
                self.here.info.os_name,
                lang.pick("프로필", "Profile"),
                clean(&self.opened.summary.file_name)
            ),
            String::new(),
            lang.pick("[결과]", "[Result]").into(),
        ];
        lines.extend(self.result());
        lines.extend([String::new(), lang.pick("[로그]", "[Log]").into()]);
        for entry in &self.progress.entries {
            let message = lang.log(entry, &|id| self.name(id));
            let level = match entry.level {
                Level::Error => lang.pick("오류", "Error"),
                Level::Warning => lang.pick("경고", "Warning"),
                Level::Info => lang.pick("정보", "Info"),
                Level::Done => lang.pick("완료", "Done"),
            };
            lines.push(format!("{}  {level}  {}", local_time(&entry.time, "%H:%M"), clean(&message.message)));
            let mut indent = |label: &str, text: Option<String>| {
                let Some(text) = text else { return };
                let text: Vec<_> = text.trim().lines().map(clean).collect();
                lines.push(format!("       {label}: {}", text.join("\n         ")));
            };
            indent(lang.pick("원인", "Cause"), message.cause);
            indent(lang.pick("할 수 있는 일", "What to do"), message.action);
        }
        lines.push(String::new());
        lines.join("\n")
    }

    /// 되지 않은 것은 하나도 빠뜨리지 않고 이유와 함께 적는다.
    fn result(&self) -> Vec<String> {
        let lang = self.lang;
        let plan = &self.opened.plan;
        let of = |status| self.progress.tasks.iter().filter(move |t| t.status == status);
        let present = plan.programs.iter().filter(|p| p.verdict == Verdict::Present).count();
        let unavailable: Vec<_> = flow::unavailable(plan).collect();
        let is_pending = |item: &&Item| self.opened.is_pending(&item.id);
        let removed: Vec<_> = self.items.iter().filter(|i| !i.selected).filter(is_pending).collect();
        let (done, failed, skipped) = (of(Status::Done).count(), of(Status::Failed).count(), of(Status::Skipped).count());
        let (gone, left) = (unavailable.len(), removed.len());
        let mut lines = vec![lang.pick(
            format!("완료 {done} · 실패 {failed} · 하지 않음 {skipped} · 이미 있음 {present} · 복원 불가 {gone} · 고르지 않음 {left}"),
            format!(
                "done {done} · failed {failed} · not done {skipped} · already here {present} · cannot restore {gone} · left out {left}"
            ),
        )];
        lines.extend(of(Status::Failed).map(|task| {
            let why = task.error.as_ref().map(|e| format!(": {}", lang.error(e).message)).unwrap_or_default();
            format!("{}{}{why}", lang.pick("실패         ", "failed          "), self.name(&task.id))
        }));
        let label = lang.pick("복원 불가    ", "cannot restore  ");
        lines.extend(unavailable.iter().map(|(name, reason)| format!("{label}{name}: {}", lang.reason(*reason))));
        lines.extend(
            of(Status::Skipped).map(|t| format!("{}{}", lang.pick("하지 않음    ", "not done        "), self.name(&t.id))),
        );
        let label = lang.pick("고르지 않음  ", "left out        ");
        lines.extend(removed.iter().map(|i| format!("{label}{}", self.name(&i.id))));
        let label = lang.pick("직접 설치    ", "install yourself  ");
        lines.extend(plan.manual.iter().map(|m| format!("{label}{}", m.name)));
        if !plan.settings.is_empty() {
            lines.push(lang.settings_not_here(plan.settings.len()));
        }
        lines.iter().map(|line| clean(line)).collect()
    }

    /// 항목의 이름과 설치 출처
    fn name(&self, id: &str) -> String {
        self.items.iter().find(|i| i.id == id).map_or_else(|| id.into(), |i| format!("{} ({})", i.name, self.lang.origin(i)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_the_line_that_tells_why() {
        assert_eq!(last_line("Reading...\nE: Unable to fetch\n\n"), "E: Unable to fetch");
    }
}
