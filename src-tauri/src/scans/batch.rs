use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;

use super::models::{ScanConfig, ScanResult, ScanStatus, ScanType};
use super::runner;

#[derive(Debug, Clone)]
pub struct BatchToolSpec {
    pub tool_id: String,
    pub display_name: String,
    pub custom_command: Option<String>,
    pub custom_target_flag: Option<String>,
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct BatchToolResult {
    pub tool_id: String,
    pub scan_id: Option<String>,
    pub status: String,
    pub exit_code: Option<i32>,
    pub error: Option<String>,
    pub cve_ids: Vec<String>,
    pub kev_matches: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BatchScanProgress {
    pub tool_id: String,
    pub status: String,
    pub completed: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct BatchScanSummary {
    pub target: String,
    pub project: String,
    pub results: Vec<BatchToolResult>,
    pub extracted_cve_ids: Vec<String>,
    pub kev_matches: Vec<String>,
}

pub struct BatchExecutionOutput {
    pub tool_id: String,
    pub scan: Option<ScanResult>,
    pub skipped: bool,
    pub error: Option<String>,
}

pub fn execute_batch<F>(
    target: &str,
    project: &str,
    target_type: ScanType,
    tools: Vec<BatchToolSpec>,
    max_concurrency: usize,
    on_progress: F,
) -> Vec<BatchExecutionOutput>
where
    F: Fn(BatchScanProgress) + Send + Sync + 'static,
{
    let total = tools.len();
    if total == 0 {
        return Vec::new();
    }

    let workers = max_concurrency.clamp(1, 6).min(total);
    let queue = Arc::new(Mutex::new(VecDeque::from(tools)));
    let outputs = Arc::new(Mutex::new(Vec::with_capacity(total)));
    let completed = Arc::new(AtomicUsize::new(0));
    let callback = Arc::new(on_progress);

    std::thread::scope(|scope| {
        for _ in 0..workers {
            let queue = Arc::clone(&queue);
            let outputs = Arc::clone(&outputs);
            let completed = Arc::clone(&completed);
            let cb = Arc::clone(&callback);
            let t_type = target_type.clone();

            scope.spawn(move || loop {
                let spec = {
                    let Ok(mut q) = queue.lock() else {
                        break;
                    };
                    match q.pop_front() {
                        Some(item) => item,
                        None => break,
                    }
                };

                let out = if !spec.installed {
                    let n = completed.fetch_add(1, Ordering::SeqCst) + 1;
                    cb(BatchScanProgress {
                        tool_id: spec.tool_id.clone(),
                        status: "Skipped".to_string(),
                        completed: n,
                        total,
                    });
                    BatchExecutionOutput {
                        tool_id: spec.tool_id,
                        scan: None,
                        skipped: true,
                        error: Some("Tool is not installed on this host.".to_string()),
                    }
                } else {
                    cb(BatchScanProgress {
                        tool_id: spec.tool_id.clone(),
                        status: "Running".to_string(),
                        completed: completed.load(Ordering::SeqCst),
                        total,
                    });

                    let config = ScanConfig {
                        name: format!("Parallel Scan - {}", spec.display_name),
                        target: target.to_string(),
                        target_type: t_type.clone(),
                        project: project.to_string(),
                        tool_id: spec.tool_id.clone(),
                        scan_options: Vec::new(),
                    };

                    let res = match spec.custom_command.as_deref() {
                        Some(cmd) => runner::run_with_command(
                            &config,
                            &spec.display_name,
                            cmd,
                            spec.custom_target_flag.as_deref(),
                        ),
                        None => runner::run(&config),
                    };

                    let (scan, error, status_label) = match res {
                        Ok(sr) => {
                            let lbl = if matches!(sr.status, ScanStatus::Completed) {
                                "Completed"
                            } else {
                                "Failed"
                            };
                            (Some(sr), None, lbl)
                        }
                        Err(err) => (None, Some(err), "Failed"),
                    };

                    let n = completed.fetch_add(1, Ordering::SeqCst) + 1;
                    cb(BatchScanProgress {
                        tool_id: spec.tool_id.clone(),
                        status: status_label.to_string(),
                        completed: n,
                        total,
                    });

                    BatchExecutionOutput {
                        tool_id: spec.tool_id,
                        scan,
                        skipped: false,
                        error,
                    }
                };

                if let Ok(mut list) = outputs.lock() {
                    list.push(out);
                }
            });
        }
    });

    Arc::try_unwrap(outputs)
        .ok()
        .and_then(|m| m.into_inner().ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_execute_batch_skips_uninstalled_tools_and_reports_progress() {
        let seen = Arc::new(Mutex::new(Vec::<BatchScanProgress>::new()));
        let seen_clone = Arc::clone(&seen);

        let specs = vec![
            BatchToolSpec {
                tool_id: "missing-a".to_string(),
                display_name: "Missing A".to_string(),
                custom_command: None,
                custom_target_flag: None,
                installed: false,
            },
            BatchToolSpec {
                tool_id: "missing-b".to_string(),
                display_name: "Missing B".to_string(),
                custom_command: None,
                custom_target_flag: None,
                installed: false,
            },
        ];

        let outputs = execute_batch(
            "127.0.0.1",
            "TestProject",
            ScanType::Network,
            specs,
            3,
            move |progress| {
                seen_clone.lock().unwrap().push(progress);
            },
        );

        assert_eq!(outputs.len(), 2);
        assert!(outputs.iter().all(|o| o.skipped && o.scan.is_none()));
        assert_eq!(seen.lock().unwrap().len(), 2);
    }
}
