use std::path::Path;
use std::process::Command;

pub fn validate_git_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("Git repository URL cannot be empty.".to_string());
    }
    if trimmed.starts_with('-') {
        return Err("Git repository URL cannot start with '-'.".to_string());
    }
    if trimmed.contains('\0') || trimmed.chars().any(char::is_whitespace) {
        return Err("Git repository URL cannot contain whitespace or null characters.".to_string());
    }

    let rest = if let Some(r) = trimmed.strip_prefix("https://") {
        r
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        r
    } else {
        return Err("Only http:// and https:// Git repository URLs are allowed.".to_string());
    };

    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty() || host.contains('@') {
        return Err("Git repository URL must contain a valid host without embedded credentials.".to_string());
    }

    Ok(trimmed.to_string())
}

pub fn clone_shallow(url: &str, dest_dir: &Path) -> Result<(), String> {
    let validated = validate_git_url(url)?;
    let dest_str = dest_dir.to_string_lossy().to_string();

    let output = Command::new("git")
        .args(["clone", "--depth", "1", "--single-branch", "--", &validated, &dest_str])
        .output()
        .map_err(|error| format!("Failed to invoke git: {}", error))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("git clone failed: {}", stderr.trim()));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_git_url() {
        assert!(validate_git_url("https://github.com/org/repo.git").is_ok());
        assert!(validate_git_url("http://127.0.0.1:3000/org/repo.git").is_ok());

        assert!(validate_git_url("").is_err());
        assert!(validate_git_url("file:///etc/passwd").is_err());
        assert!(validate_git_url("--upload-pack=evil").is_err());
        assert!(validate_git_url("https://github.com/org/repo.git --config core.sshCommand=evil").is_err());
        assert!(validate_git_url("https://user:pass@github.com/org/repo.git").is_err());
    }
}
