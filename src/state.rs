#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
            failures_to_red: if failures_to_red == 0 {
                1
            } else {
                failures_to_red
            },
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transition_table_matches_spec() {
        let mut m = Machine::new(2);
        assert_eq!(m.on_result(false), Status::Fail);
        assert_eq!(m.on_result(true), Status::Ok);

        assert_eq!(m.on_result(false), Status::Ok);
        assert_eq!(m.on_result(false), Status::Fail);
        assert_eq!(m.on_result(false), Status::Fail);
        assert_eq!(m.on_result(true), Status::Ok);

        // 成功后失败计数清零，下一次单次失败仍保持绿。
        assert_eq!(m.on_result(false), Status::Ok);
        assert_eq!(m.on_result(true), Status::Ok);
        assert_eq!(m.on_result(false), Status::Ok);
    }

    #[test]
    fn zero_threshold_is_clamped_to_one_failure() {
        let mut m = Machine::new(0);
        assert_eq!(m.on_result(true), Status::Ok);
        assert_eq!(m.on_result(false), Status::Fail);
    }

    #[test]
    fn failure_counter_saturates_and_resets() {
        let mut m = Machine::new(2);
        assert_eq!(m.on_result(true), Status::Ok);
        assert_eq!(m.on_result(false), Status::Ok);
        for _ in 0..299 {
            assert_eq!(m.on_result(false), Status::Fail);
        }
        assert_eq!(m.on_result(true), Status::Ok);
        assert_eq!(m.on_result(false), Status::Ok);
    }
}
