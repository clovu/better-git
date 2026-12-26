//! Command-line argument parsing for Better Git (`better-git [path]`).

use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliArgs {
    /// Optional repository path passed on the command line (`FR-REPO-01`).
    pub repo_path: Option<PathBuf>,
    /// Print version/environment diagnostics and exit (used for smoke tests).
    pub print_info_and_exit: bool,
}

impl CliArgs {
    pub fn parse_from<I, S>(iter: I) -> Result<Self, String>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut out = Self::default();
        for arg in iter.into_iter().map(Into::into) {
            match arg.as_str() {
                "--version" | "-V" | "--smoke-check" => {
                    out.print_info_and_exit = true;
                }
                flag if flag.starts_with('-') => {
                    return Err(format!("unknown flag `{flag}`"));
                }
                positional => {
                    if out.repo_path.is_some() {
                        return Err("at most one repository path may be provided".to_string());
                    }
                    out.repo_path = Some(PathBuf::from(positional));
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_optional_repo_path_and_flags() {
        let args = CliArgs::parse_from(["/tmp/demo"]).unwrap();
        assert_eq!(args.repo_path, Some(PathBuf::from("/tmp/demo")));
        assert!(!args.print_info_and_exit);

        let smoke = CliArgs::parse_from(["--smoke-check"]).unwrap();
        assert!(smoke.print_info_and_exit);
        assert!(CliArgs::parse_from(["--bogus"]).is_err());
    }
}
