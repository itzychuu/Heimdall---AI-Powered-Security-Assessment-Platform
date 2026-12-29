use crate::process::executor;
use crate::tools::detector;
use crate::tools::registry::{
    self,
    TargetStrategy,
};

use super::models::{
    ScanConfig,
    ScanResult,
    ScanStatus,
};

pub fn run(config: &ScanConfig) -> Result<ScanResult, String> {
    let tool = registry::get_tool(&config.tool_id)
        .ok_or_else(|| {
            format!(
                "Tool '{}' is not registered with Heimdall.",
                config.tool_id
            )
        })?;

    let flag = match &tool.target_strategy {
        TargetStrategy::Flag(f) => Some(*f),
        TargetStrategy::Append => None,
    };
    run_with_command(config, tool.name, tool.command, flag)
}

pub fn run_with_command(
    config: &ScanConfig,
    tool_name: &str,
    tool_command: &str,
    target_flag: Option<&str>,
) -> Result<ScanResult, String> {
    validate_config(config)?;

    let detected = detector::detect_command(tool_command);

    if !detected.installed {
        return Err(format!(
            "Tool '{}' is not installed or could not be detected.",
            tool_name
        ));
    }

    let executable = detected
        .executable
        .ok_or_else(|| {
            format!(
                "Executable for '{}' could not be resolved.",
                tool_name
            )
        })?;

    let args = build_arguments_with_flag(config, target_flag);

    let result = executor::execute(
        &executable,
        &args,
    )?;

    Ok(ScanResult {
        scan_id: generate_scan_id(),
        name: config.name.clone(),
        target: config.target.clone(),
        target_type: config.target_type.clone(),
        project: config.project.clone(),
        tool_id: config.tool_id.clone(),
        status: if result.exit_code == Some(0) {
            ScanStatus::Completed
        } else {
            ScanStatus::Failed
        },
        stdout: result.stdout,
        stderr: result.stderr,
        exit_code: result.exit_code,
    })
}

fn validate_config(
    config: &ScanConfig,
) -> Result<(), String> {
    if config.name.trim().is_empty() {
        return Err(
            "Scan name cannot be empty.".to_string()
        );
    }

    if config.target.trim().is_empty() {
        return Err(
            "Scan target cannot be empty.".to_string()
        );
    }

    if config.project.trim().is_empty() {
        return Err(
            "Scan project cannot be empty.".to_string()
        );
    }

    if config.tool_id.trim().is_empty() {
        return Err(
            "Scan tool cannot be empty.".to_string()
        );
    }

    validate_arguments(&config.scan_options)?;

    Ok(())
}

fn validate_arguments(
    arguments: &[String],
) -> Result<(), String> {
    for argument in arguments {
        if argument.contains('\0') {
            return Err(
                "Scan arguments cannot contain null characters."
                    .to_string(),
            );
        }
    }

    Ok(())
}

fn build_arguments_with_flag(
    config: &ScanConfig,
    target_flag: Option<&str>,
) -> Vec<String> {
    let mut args = config
        .scan_options
        .iter()
        .map(|argument| argument.trim().to_string())
        .filter(|argument| !argument.is_empty())
        .collect::<Vec<_>>();

    if let Some(flag) = target_flag.map(str::trim).filter(|f| !f.is_empty()) {
        args.push(flag.to_string());
    }
    args.push(config.target.trim().to_string());

    args
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scans::models::ScanType;

    #[test]
    fn test_build_arguments_with_flag() {
        let cfg = ScanConfig {
            name: "Custom".to_string(),
            target: "https://example.com".to_string(),
            target_type: ScanType::WebApplication,
            project: "Demo".to_string(),
            tool_id: "my-tool".to_string(),
            scan_options: vec!["--silent".to_string()],
        };

        assert_eq!(
            build_arguments_with_flag(&cfg, None),
            vec!["--silent", "https://example.com"]
        );
        assert_eq!(
            build_arguments_with_flag(&cfg, Some("-u")),
            vec!["--silent", "-u", "https://example.com"]
        );
    }
}

fn generate_scan_id() -> String {
    use std::time::{
        SystemTime,
        UNIX_EPOCH,
    };

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();

    format!("scan-{}", timestamp)
}