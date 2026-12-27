//! How long chats are kept, and what opening one lands on.

pub const DAY: f64 = 86_400.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpensTo {
    #[default]
    Recent,
    New,
}

impl OpensTo {
    pub const ALL: [Self; 2] = [Self::Recent, Self::New];
    pub fn raw(self) -> i64 {
        self as i64
    }
    pub fn title(self) -> String {
        match self {
            Self::Recent => tr!("Recent Conversation"),
            Self::New => tr!("A New Conversation"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NewChatAfter {
    TwoMinutes,
    #[default]
    FiveMinutes,
    TenMinutes,
    ThirtyMinutes,
    Never,
}

impl NewChatAfter {
    pub const ALL: [Self; 5] =
        [Self::TwoMinutes, Self::FiveMinutes, Self::TenMinutes, Self::ThirtyMinutes, Self::Never];
    /// Minutes, with `Never` negative so it cannot be taken for the 0 of a key never set.
    pub fn raw(self) -> i64 {
        [2, 5, 10, 30, -1][self as usize]
    }
    pub fn title(self) -> String {
        if self == Self::Never { tr!("Never") } else { tr!("%@ Minutes", self.raw().to_string()) }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Retention {
    Week,
    Month,
    ThreeMonths,
    #[default]
    Forever,
}

impl Retention {
    pub const ALL: [Self; 4] = [Self::Week, Self::Month, Self::ThreeMonths, Self::Forever];
    pub fn raw(self) -> i64 {
        [7, 30, 90, -1][self as usize]
    }
    pub fn title(self) -> String {
        match self {
            Self::Week => tr!("7 Days"),
            Self::Month => tr!("30 Days"),
            Self::ThreeMonths => tr!("3 Months"),
            Self::Forever => tr!("Forever"),
        }
    }
    /// The moment before which a chat is too old to keep.
    pub fn cutoff(self, now: f64) -> Option<f64> {
        (self != Self::Forever).then(|| now - self.raw() as f64 * DAY)
    }
}

/// Whether opening goes back to the last chat, which `last_active` names if there is one.
pub fn resumes(opens_to: OpensTo, after: NewChatAfter, last_active: Option<f64>, now: f64) -> bool {
    match last_active {
        Some(last) if opens_to == OpensTo::Recent => {
            // A clock set back gives a negative idle time, which must not strand anyone.
            after == NewChatAfter::Never || now - last < after.raw() as f64 * 60.0
        }
        _ => false,
    }
}
