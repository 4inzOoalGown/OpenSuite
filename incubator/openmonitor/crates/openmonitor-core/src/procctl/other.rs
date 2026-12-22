use super::{hidden, Extra, Facts, Fail};

pub const SUPPORTED: bool = false;
pub const POLITE: bool = false;

pub fn parent_pid(_: u32) -> Option<u32> {
    None
}

pub fn facts(_: u32) -> Option<Facts> {
    None
}

pub fn extra(_: u32, _: &Facts) -> Extra {
    Extra {
        path: hidden(),
        command: hidden(),
        user: hidden(),
        rss: hidden(),
    }
}

pub struct Target;

impl Target {
    pub fn open(_: u32) -> Result<Target, Fail> {
        Err(Fail::Gone)
    }

    pub fn end(&self, _: &str, _: bool) -> Result<(), Fail> {
        Err(Fail::Gone)
    }

    pub fn wait(&self, _: &str, _: u32) -> bool {
        false
    }
}
