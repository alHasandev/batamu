use std::fmt;

use crate::models::VisitStatus;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisitTransition {
    Approve,
    Reject,
    ProposeReschedule,
    ConfirmReschedule,
    Cancel,
    CheckIn,
    CheckOut,
    AutoCloseEod,
    Expire,
}

impl fmt::Display for VisitTransition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Approve => "approve",
            Self::Reject => "reject",
            Self::ProposeReschedule => "propose_reschedule",
            Self::ConfirmReschedule => "confirm_reschedule",
            Self::Cancel => "cancel",
            Self::CheckIn => "check_in",
            Self::CheckOut => "check_out",
            Self::AutoCloseEod => "auto_close_eod",
            Self::Expire => "expire",
        };
        f.write_str(label)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("Transisi status kunjungan dari '{from:?}' dengan aksi '{transition}' tidak diizinkan.")]
pub struct InvalidVisitTransition {
    pub from: VisitStatus,
    pub transition: VisitTransition,
}

pub fn transition(current: VisitStatus, action: VisitTransition) -> Result<VisitStatus, InvalidVisitTransition> {
    match (current, action) {
        (VisitStatus::Submitted, VisitTransition::Approve) => Ok(VisitStatus::Approved),
        (VisitStatus::Submitted, VisitTransition::Reject) => Ok(VisitStatus::Rejected),
        (VisitStatus::Submitted, VisitTransition::ProposeReschedule) => Ok(VisitStatus::Rescheduled),
        (VisitStatus::Submitted, VisitTransition::Cancel) => Ok(VisitStatus::Cancelled),
        (VisitStatus::Submitted, VisitTransition::Expire) => Ok(VisitStatus::Expired),

        (VisitStatus::Rescheduled, VisitTransition::ConfirmReschedule) => Ok(VisitStatus::Approved),
        (VisitStatus::Rescheduled, VisitTransition::Cancel) => Ok(VisitStatus::Cancelled),

        (VisitStatus::Approved, VisitTransition::CheckIn) => Ok(VisitStatus::CheckedIn),
        (VisitStatus::Approved, VisitTransition::Cancel) => Ok(VisitStatus::Cancelled),
        (VisitStatus::Approved, VisitTransition::Expire) => Ok(VisitStatus::Expired),

        (VisitStatus::CheckedIn, VisitTransition::CheckOut) => Ok(VisitStatus::CheckedOut),
        (VisitStatus::CheckedIn, VisitTransition::AutoCloseEod) => Ok(VisitStatus::AutoClosedUnreported),

        _ => Err(InvalidVisitTransition {
            from: current,
            transition: action,
        }),
    }
}

pub fn can_delegate(status: VisitStatus) -> bool {
    matches!(status, VisitStatus::Submitted | VisitStatus::Approved)
}

pub fn is_terminal(status: VisitStatus) -> bool {
    matches!(
        status,
        VisitStatus::Rejected
            | VisitStatus::Cancelled
            | VisitStatus::Expired
            | VisitStatus::CheckedOut
            | VisitStatus::AutoClosedUnreported
    )
}

pub fn can_issue_qr_pass(status: VisitStatus) -> bool {
    matches!(status, VisitStatus::Approved | VisitStatus::CheckedIn)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_STATUSES: [VisitStatus; 9] = [
        VisitStatus::Submitted,
        VisitStatus::Approved,
        VisitStatus::Rejected,
        VisitStatus::Rescheduled,
        VisitStatus::CheckedIn,
        VisitStatus::CheckedOut,
        VisitStatus::AutoClosedUnreported,
        VisitStatus::Cancelled,
        VisitStatus::Expired,
    ];

    const ALL_TRANSITIONS: [VisitTransition; 9] = [
        VisitTransition::Approve,
        VisitTransition::Reject,
        VisitTransition::ProposeReschedule,
        VisitTransition::ConfirmReschedule,
        VisitTransition::Cancel,
        VisitTransition::CheckIn,
        VisitTransition::CheckOut,
        VisitTransition::AutoCloseEod,
        VisitTransition::Expire,
    ];

    fn expected_transition(status: VisitStatus, action: VisitTransition) -> Option<VisitStatus> {
        match (status, action) {
            (VisitStatus::Submitted, VisitTransition::Approve) => Some(VisitStatus::Approved),
            (VisitStatus::Submitted, VisitTransition::Reject) => Some(VisitStatus::Rejected),
            (VisitStatus::Submitted, VisitTransition::ProposeReschedule) => Some(VisitStatus::Rescheduled),
            (VisitStatus::Submitted, VisitTransition::Cancel) => Some(VisitStatus::Cancelled),
            (VisitStatus::Submitted, VisitTransition::Expire) => Some(VisitStatus::Expired),
            (VisitStatus::Rescheduled, VisitTransition::ConfirmReschedule) => Some(VisitStatus::Approved),
            (VisitStatus::Rescheduled, VisitTransition::Cancel) => Some(VisitStatus::Cancelled),
            (VisitStatus::Approved, VisitTransition::CheckIn) => Some(VisitStatus::CheckedIn),
            (VisitStatus::Approved, VisitTransition::Cancel) => Some(VisitStatus::Cancelled),
            (VisitStatus::Approved, VisitTransition::Expire) => Some(VisitStatus::Expired),
            (VisitStatus::CheckedIn, VisitTransition::CheckOut) => Some(VisitStatus::CheckedOut),
            (VisitStatus::CheckedIn, VisitTransition::AutoCloseEod) => Some(VisitStatus::AutoClosedUnreported),
            _ => None,
        }
    }

    #[test]
    fn exhaustive_state_machine_matrix_matches_specification() {
        let mut valid_count = 0usize;
        let mut invalid_count = 0usize;

        for status in ALL_STATUSES {
            for action in ALL_TRANSITIONS {
                let actual = transition(status, action);
                match expected_transition(status, action) {
                    Some(expected) => {
                        valid_count += 1;
                        assert_eq!(actual, Ok(expected), "expected valid transition {status:?} + {action}");
                    }
                    None => {
                        invalid_count += 1;
                        assert_eq!(
                            actual,
                            Err(InvalidVisitTransition {
                                from: status,
                                transition: action,
                            }),
                            "expected illegal transition {status:?} + {action}"
                        );
                    }
                }
            }
        }

        assert_eq!(valid_count, 12);
        assert_eq!(invalid_count, 69);
        assert_eq!(valid_count + invalid_count, 81);
    }

    #[test]
    fn predicate_helpers_match_lifecycle_rules() {
        for status in ALL_STATUSES {
            let expected_delegate = matches!(status, VisitStatus::Submitted | VisitStatus::Approved);
            assert_eq!(can_delegate(status), expected_delegate);

            let expected_terminal = matches!(
                status,
                VisitStatus::Rejected
                    | VisitStatus::Cancelled
                    | VisitStatus::Expired
                    | VisitStatus::CheckedOut
                    | VisitStatus::AutoClosedUnreported
            );
            assert_eq!(is_terminal(status), expected_terminal);

            let expected_qr = matches!(status, VisitStatus::Approved | VisitStatus::CheckedIn);
            assert_eq!(can_issue_qr_pass(status), expected_qr);
        }
    }
}
