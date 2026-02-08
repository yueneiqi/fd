use std::process;

#[cfg(unix)]
use nix::sys::signal::{raise, signal, SigHandler, Signal};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitCode {
    Success,
    HasResults(bool),
    GeneralError,
    KilledBySigint,
}

impl From<ExitCode> for i32 {
    fn from(code: ExitCode) -> Self {
        match code {
            ExitCode::Success => 0,
            ExitCode::HasResults(has_results) => !has_results as i32,
            ExitCode::GeneralError => 1,
            ExitCode::KilledBySigint => 130,
        }
    }
}

impl ExitCode {
    fn is_error(self) -> bool {
        i32::from(self) != 0
    }

    /// Exit the process with the appropriate code.
    pub fn exit(self) -> ! {
        #[cfg(unix)]
        if self == ExitCode::KilledBySigint {
            // Get rid of the SIGINT handler, if present, and raise SIGINT
            unsafe {
                if signal(Signal::SIGINT, SigHandler::SigDfl).is_ok() {
                    let _ = raise(Signal::SIGINT);
                }
            }
        }

        process::exit(self.into())
    }
}

pub fn merge_exitcodes(results: impl IntoIterator<Item = ExitCode>) -> ExitCode {
    if results.into_iter().any(ExitCode::is_error) {
        return ExitCode::GeneralError;
    }
    ExitCode::Success
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn success_when_no_results() {
        assert_eq!(merge_exitcodes([]), ExitCode::Success);
    }

    #[test]
    fn general_error_if_at_least_one_error() {
        assert_eq!(
            merge_exitcodes([ExitCode::GeneralError]),
            ExitCode::GeneralError
        );
        assert_eq!(
            merge_exitcodes([ExitCode::KilledBySigint]),
            ExitCode::GeneralError
        );
        assert_eq!(
            merge_exitcodes([ExitCode::KilledBySigint, ExitCode::Success]),
            ExitCode::GeneralError
        );
        assert_eq!(
            merge_exitcodes([ExitCode::Success, ExitCode::GeneralError]),
            ExitCode::GeneralError
        );
        assert_eq!(
            merge_exitcodes([ExitCode::GeneralError, ExitCode::KilledBySigint]),
            ExitCode::GeneralError
        );
    }

    #[test]
    fn success_if_no_error() {
        assert_eq!(merge_exitcodes([ExitCode::Success]), ExitCode::Success);
        assert_eq!(
            merge_exitcodes([ExitCode::Success, ExitCode::Success]),
            ExitCode::Success
        );
    }
}

#[cfg(test)]
mod utgen_tests {
    use super::*;

    // Tests for From<ExitCode> for i32 trait
    #[test]
    fn test_exitcode_to_i32_success() {
        let code = ExitCode::Success;
        assert_eq!(i32::from(code), 0);
    }

    #[test]
    fn test_exitcode_to_i32_has_results_true() {
        let code = ExitCode::HasResults(true);
        assert_eq!(i32::from(code), 0);
    }

    #[test]
    fn test_exitcode_to_i32_has_results_false() {
        let code = ExitCode::HasResults(false);
        assert_eq!(i32::from(code), 1);
    }

    #[test]
    fn test_exitcode_to_i32_general_error() {
        let code = ExitCode::GeneralError;
        assert_eq!(i32::from(code), 1);
    }

    #[test]
    fn test_exitcode_to_i32_killed_by_sigint() {
        let code = ExitCode::KilledBySigint;
        assert_eq!(i32::from(code), 130);
    }

    // Tests for is_error() method
    #[test]
    fn test_is_error_success() {
        assert!(!ExitCode::Success.is_error());
    }

    #[test]
    fn test_is_error_has_results_true() {
        assert!(!ExitCode::HasResults(true).is_error());
    }

    #[test]
    fn test_is_error_has_results_false() {
        assert!(ExitCode::HasResults(false).is_error());
    }

    #[test]
    fn test_is_error_general_error() {
        assert!(ExitCode::GeneralError.is_error());
    }

    #[test]
    fn test_is_error_killed_by_sigint() {
        assert!(ExitCode::KilledBySigint.is_error());
    }

    // Tests for merge_exitcodes with HasResults variants
    #[test]
    fn test_merge_exitcodes_has_results_true() {
        assert_eq!(
            merge_exitcodes([ExitCode::HasResults(true)]),
            ExitCode::Success
        );
    }

    #[test]
    fn test_merge_exitcodes_has_results_false() {
        assert_eq!(
            merge_exitcodes([ExitCode::HasResults(false)]),
            ExitCode::GeneralError
        );
    }

    #[test]
    fn test_merge_exitcodes_mixed_has_results() {
        assert_eq!(
            merge_exitcodes([ExitCode::HasResults(true), ExitCode::HasResults(true)]),
            ExitCode::Success
        );
        assert_eq!(
            merge_exitcodes([ExitCode::HasResults(true), ExitCode::HasResults(false)]),
            ExitCode::GeneralError
        );
        assert_eq!(
            merge_exitcodes([ExitCode::HasResults(false), ExitCode::HasResults(true)]),
            ExitCode::GeneralError
        );
    }

    #[test]
    fn test_merge_exitcodes_has_results_with_success() {
        assert_eq!(
            merge_exitcodes([ExitCode::Success, ExitCode::HasResults(true)]),
            ExitCode::Success
        );
        assert_eq!(
            merge_exitcodes([ExitCode::HasResults(true), ExitCode::Success]),
            ExitCode::Success
        );
        assert_eq!(
            merge_exitcodes([ExitCode::Success, ExitCode::HasResults(false)]),
            ExitCode::GeneralError
        );
    }

    #[test]
    fn test_merge_exitcodes_has_results_with_errors() {
        assert_eq!(
            merge_exitcodes([ExitCode::HasResults(true), ExitCode::GeneralError]),
            ExitCode::GeneralError
        );
        assert_eq!(
            merge_exitcodes([ExitCode::GeneralError, ExitCode::HasResults(true)]),
            ExitCode::GeneralError
        );
        assert_eq!(
            merge_exitcodes([ExitCode::HasResults(false), ExitCode::KilledBySigint]),
            ExitCode::GeneralError
        );
    }

    // Tests for ExitCode enum properties
    #[test]
    fn test_exitcode_clone() {
        let code = ExitCode::Success;
        let cloned = code.clone();
        assert_eq!(code, cloned);
    }

    #[test]
    fn test_exitcode_copy() {
        let code = ExitCode::GeneralError;
        let copied = code;
        assert_eq!(code, copied);
    }

    #[test]
    fn test_exitcode_partialeq() {
        assert_eq!(ExitCode::Success, ExitCode::Success);
        assert_ne!(ExitCode::Success, ExitCode::GeneralError);
        assert_eq!(ExitCode::HasResults(true), ExitCode::HasResults(true));
        assert_ne!(ExitCode::HasResults(true), ExitCode::HasResults(false));
        assert_eq!(ExitCode::KilledBySigint, ExitCode::KilledBySigint);
    }

    #[test]
    fn test_exitcode_debug() {
        let code = ExitCode::Success;
        let debug_str = format!("{:?}", code);
        assert_eq!(debug_str, "Success");

        let code = ExitCode::HasResults(true);
        let debug_str = format!("{:?}", code);
        assert_eq!(debug_str, "HasResults(true)");
    }

    // Additional merge_exitcodes edge cases
    #[test]
    fn test_merge_exitcodes_large_collection() {
        let codes = vec![ExitCode::Success; 100];
        assert_eq!(merge_exitcodes(codes), ExitCode::Success);
    }

    #[test]
    fn test_merge_exitcodes_large_collection_with_one_error() {
        let mut codes = vec![ExitCode::Success; 100];
        codes.push(ExitCode::GeneralError);
        assert_eq!(merge_exitcodes(codes), ExitCode::GeneralError);
    }

    #[test]
    fn test_merge_exitcodes_all_error_types() {
        assert_eq!(
            merge_exitcodes([
                ExitCode::Success,
                ExitCode::HasResults(true),
                ExitCode::HasResults(false),
                ExitCode::GeneralError,
                ExitCode::KilledBySigint
            ]),
            ExitCode::GeneralError
        );
    }

    #[test]
    fn test_merge_exitcodes_early_termination() {
        // Test that merge_exitcodes stops as soon as it finds an error
        // This behavior is implied by any() which short-circuits
        assert_eq!(
            merge_exitcodes([ExitCode::GeneralError, ExitCode::Success]),
            ExitCode::GeneralError
        );
    }

    #[test]
    fn test_merge_exitcodes_iterator_types() {
        // Test with Vec
        let vec_codes = vec![ExitCode::Success, ExitCode::Success];
        assert_eq!(merge_exitcodes(vec_codes), ExitCode::Success);

        // Test with slice
        let slice_codes = &[ExitCode::Success, ExitCode::Success];
        assert_eq!(merge_exitcodes(slice_codes.iter().copied()), ExitCode::Success);

        // Test with array
        let array_codes = [ExitCode::Success, ExitCode::Success];
        assert_eq!(merge_exitcodes(array_codes), ExitCode::Success);
    }
}
