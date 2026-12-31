//! `scan`과 `save`

use std::{
    collections::HashSet,
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};

use program_memory_core::platform::ubuntu::drives::Place;

use super::fail;
use crate::{
    args::Options,
    exit,
    flow::{self, Here, Item, Kind, Scanned},
    messages::Lang,
    term::{self, clean},
};

pub fn scan(lang: Lang, options: &Options) -> i32 {
    match read(lang, options) {
        Ok((here, scanned, items)) => {
            show(lang, &here, &scanned, &items);
            exit::OK
        }
        Err(code) => code,
    }
}

pub fn save(lang: Lang, options: &Options, dir: &Path) -> i32 {
    // 스캔하고 나서 저장하지 못한다고 하지 않게 먼저 본다.
    let (dir, state) = match flow::check_dir(dir) {
        Ok(found) => found,
        Err(error) => return fail(lang, &error),
    };
    let (here, scanned, items) = match read(lang, options) {
        Ok(found) => found,
        Err(code) => return code,
    };
    show(lang, &here, &scanned, &items);
    let ids: HashSet<_> = flow::selected(&items);
    if ids.is_empty() {
        term::line("");
        term::line(lang.pick("저장할 것이 없습니다.", "There is nothing to save."));
        return exit::OK;
    }
    if state.place != Place::Safe {
        term::line("");
        term::line(lang.unsafe_place(state.place));
        if !options.yes {
            if !term::can_ask() {
                term::error(lang.pick(
                    "물어볼 수 없어 저장하지 않았습니다. 그래도 저장하려면 --yes를 붙이세요.",
                    "Not saved, because there is no terminal to ask on. Add --yes to save anyway.",
                ));
                return exit::NOT_STARTED;
            }
            if !term::confirm(lang.pick("그래도 여기에 저장할까요?", "Save here anyway?")) {
                term::line(lang.pick("저장하지 않았습니다.", "Not saved."));
                return exit::STOPPED;
            }
        }
    }
    match flow::save(&here, &scanned, &ids, &dir, state.place) {
        Ok(path) => {
            term::line("");
            term::line(&format!("{}: {}", lang.pick("저장했습니다", "Saved"), clean(&path.to_string_lossy())));
            term::line("");
            term::line(&lang.after_save(&path, state.place));
            exit::OK
        }
        Err(error) => fail(lang, &error),
    }
}

fn read(lang: Lang, options: &Options) -> Result<(Here, Scanned, Vec<Item>), i32> {
    let read = || {
        let here = flow::here()?;
        let scanned = flow::scan(&here, Arc::new(AtomicBool::new(false)), &|_| {})?;
        Ok((here, scanned))
    };
    let (here, scanned) = read().map_err(|error| fail(lang, &error))?;
    let mut items = scanned.items();
    flow::exclude(&mut items, &options.exclude).map_err(|name| {
        term::error(&lang.nothing_to_exclude(&clean(&name)));
        exit::NOT_STARTED
    })?;
    Ok((here, scanned, items))
}

fn show(lang: Lang, here: &Here, scanned: &Scanned, items: &[Item]) {
    let list = |title: &dyn Fn(usize) -> String, is_kind: &dyn Fn(Kind) -> bool| {
        let found: Vec<_> = items.iter().filter(|i| i.selected && is_kind(i.kind)).collect();
        if !found.is_empty() {
            term::line("");
            term::line(&title(found.len()));
            for item in found {
                let name = clean(lang.item_name(&item.id, &item.name, item.kind));
                term::line(format!("  {name:<32}{}", clean(&lang.origin(item))).trim_end());
            }
        }
    };
    let programs = items.iter().filter(|i| i.selected && matches!(i.kind, Kind::Program(_))).count();
    if programs == 0 {
        term::line(&lang.no_programs(&here.info.os_name));
    } else {
        term::line(&here.info.os_name);
    }
    list(&|n| lang.programs_found(n), &|k| matches!(k, Kind::Program(_)));
    list(&|n| lang.settings_found(n), &|k| k == Kind::Setting);
    list(&|n| lang.manual_found(n), &|k| k == Kind::Manual);
    if !scanned.result.warnings.is_empty() {
        term::line("");
        term::line(lang.pick("알아 둘 것", "Notes"));
        for warning in &scanned.result.warnings {
            term::line(&format!("  {}", clean(&lang.error(warning).sentence())));
        }
    }
}
