#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Unknown,
    Ok,
    Fail,
}

pub struct Machine {
    logical: Status,
    failures: u8,
    failures_to_red: u8,
}

impl Machine {
    pub const fn new(failures_to_red: u8) -> Self {
        Self {
            logical: Status::Unknown,
            failures: 0,
            failures_to_red,
        }
    }

    pub fn on_result(&mut self, ok: bool) -> Status {
        if ok {
            self.failures = 0;
            self.logical = Status::Ok;
        } else {
            self.failures = self.failures.saturating_add(1);
            if self.logical == Status::Unknown || self.failures >= self.failures_to_red {
                self.logical = Status::Fail;
            }
        }
        self.logical
    }
}
