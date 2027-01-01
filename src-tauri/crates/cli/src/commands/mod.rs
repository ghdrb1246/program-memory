//! 명령마다 하나. 단계는 `flow`를 부르고 여기서는 묻고 보여 주기만 한다.

use program_memory_core::ApiError;

use crate::{
    exit,
    messages::Lang,
    term::{self, clean},
};

mod record;
mod restore;

pub use record::{save, scan};
pub use restore::{preview, restore};

/// 오류를 알리고 종료 코드를 돌려준다.
fn fail(lang: Lang, error: &ApiError) -> i32 {
    let message = lang.error(error);
    term::error(&clean(&message.message));
    if let Some(cause) = message.cause {
        term::error(&format!("  {}: {}", lang.pick("원인", "Cause"), clean(&cause)));
    }
    if let Some(action) = message.action {
        term::error(&format!("  {}: {}", lang.pick("할 수 있는 일", "What to do"), clean(&action)));
    }
    exit::NOT_STARTED
}
