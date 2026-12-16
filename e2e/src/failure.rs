use std::cell::Cell;
use std::{fmt, thread};

pub type Outcome = Result<(), Failure>;

thread_local! {
    static RAISED: Cell<bool> = const { Cell::new(false) };
}

pub struct Failure {
    message: String,
    context: Vec<String>,
}

impl Failure {
    pub fn new(message: impl Into<String>) -> Self {
        RAISED.set(true);
        Self {
            message: message.into(),
            context: Vec::new(),
        }
    }

    #[must_use]
    pub fn with(mut self, context: impl Into<String>) -> Self {
        let context = context.into();
        if !context.is_empty() {
            self.context.push(context);
        }
        self
    }
}

pub(crate) fn raised_in_this_test() -> bool {
    RAISED.get() || thread::panicking()
}

impl fmt::Debug for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)?;
        for context in &self.context {
            write!(f, "\n\n{context}")?;
        }
        Ok(())
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
