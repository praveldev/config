//! The error of reading settings.

use std::{error::Error, fmt};

/// Settings that are missing or wrong. Lists every problem and no value.
#[derive(Debug)]
pub struct ConfigError {
    problems: Vec<String>,
}

impl ConfigError {
    /// Collects problems. The caller makes sure that there is at least one.
    pub(crate) fn new(problems: Vec<String>) -> Self {
        Self { problems }
    }

    /// Makes an error of one problem.
    pub(crate) fn one(problem: impl Into<String>) -> Self {
        Self {
            problems: vec![problem.into()],
        }
    }

    /// Returns the problems, one for each variable or file.
    pub fn problems(&self) -> &[String] {
        &self.problems
    }
}

impl fmt::Display for ConfigError {
    /// Writes `invalid configuration:` and one indented line for each problem.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid configuration:")?;
        for problem in &self.problems {
            write!(f, "\n  - {problem}")?;
        }
        Ok(())
    }
}

impl Error for ConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text lists each problem on a line of its own, under the heading the start of the application shows.
    #[test]
    fn display_lists_every_problem() {
        let error = ConfigError::new(vec!["A is not set".to_owned(), "B is not valid".to_owned()]);
        assert_eq!(
            error.to_string(),
            "invalid configuration:\n  - A is not set\n  - B is not valid"
        );
        assert_eq!(error.problems().len(), 2);
    }
}
