use serde::{Deserialize, Serialize};

use crate::agent::context::AgentContext;
use crate::agent::loop_runner::{AssessmentLoop, AssessmentLoopOptions};
use crate::agent::models::{
    AgentAction,
    AgentActionInput,
    AssessmentPlan,
    AssessmentRequest,
    AssessmentState,
    AssessmentTarget,
    AssessmentTargetType,
};
use crate::agent::planner;
use crate::agent::runtime::{AgentRuntime, ImageAttachment};

use crate::scans::models::{
    ScanConfig,
    ScanResult,
    ScanType,
};
use crate::scans::runner;
use crate::scans::store;

use crate::tools::action_builder;
use crate::tools::action::ToolAction;

#[derive(Debug, Clone, Deserialize)]
pub struct AgentReasonRequest {
    pub prompt: String,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub images: Vec<ImageAttachment>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentReasonResponse {
    pub model: String,
    pub response: String,
    pub plan: Option<AssessmentPlan>,
    pub action_arguments: Vec<Vec<String>>,
    pub actions: Vec<ToolAction>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AgentExecuteRequest {
    pub action: ToolAction,
    pub name: String,
    pub project: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RunAssessmentLoopRequest {
    pub target: String,
    pub objective: String,
    pub max_iterations: Option<usize>,
}

#[tauri::command]
pub async fn run_assessment_loop(
    app: tauri::AppHandle,
    request: RunAssessmentLoopRequest,
) -> Result<AssessmentState, String> {
    if request.target.trim().is_empty() {
        return Err("Assessment target cannot be empty.".to_string());
    }

    if request.objective.trim().is_empty() {
        return Err("Assessment objective cannot be empty.".to_string());
    }

    let settings = crate::commands::data::load_settings(&app)?;
    let runtime = AgentRuntime::from_config(
        &settings.llm_provider,
        &settings.ollama_url,
        &settings.ollama_model,
        &settings.cloud_api_url,
        &settings.cloud_api_key,
        &settings.cloud_model,
    )?;

    let loop_options = AssessmentLoopOptions {
        ollama_url: settings.ollama_url,
        model: runtime.model().to_string(),
        max_iterations: request.max_iterations.unwrap_or(5),
    };

    let assessment_loop = AssessmentLoop::with_runtime(loop_options, runtime);

    let assessment_req = AssessmentRequest {
        target: AssessmentTarget {
            target_type: AssessmentTargetType::Custom,
            value: request.target.trim().to_string(),
        },
        objective: request.objective.trim().to_string(),
    };

    assessment_loop.run_loop(assessment_req).await
}

#[tauri::command]
pub async fn agent_reason(
    app: tauri::AppHandle,
    request: AgentReasonRequest,
) -> Result<AgentReasonResponse, String> {
    let prompt = request.prompt.trim();

    if prompt.is_empty() {
        return Err(
            "Agent prompt cannot be empty.".to_string()
        );
    }

    let mode = match request.mode.trim().to_ascii_lowercase().as_str() {
        "script" => "script",
        "analyze_image" | "image" => "analyze_image",
        _ => "assess",
    };

    let settings = crate::commands::data::load_settings(&app)?;
    let runtime = AgentRuntime::from_config(
        &settings.llm_provider,
        &settings.ollama_url,
        &settings.ollama_model,
        &settings.cloud_api_url,
        &settings.cloud_api_key,
        &settings.cloud_model,
    )?;

    if mode == "script" {
        let script_prompt = format!(
            "You are Heimdall's security engineering assistant. Generate a clean, safe, \
             well-commented script for authorized security testing based on the request below. \
             Output the script inside a single fenced code block with its language tag.\n\n\
             Request:\n{}\n{}",
            prompt,
            if request.target.trim().is_empty() {
                String::new()
            } else {
                format!("Optional target context: {}", request.target.trim())
            }
        );
        let response = runtime
            .reason_with_images(&script_prompt, &[], false)
            .await?;
        return Ok(AgentReasonResponse {
            model: runtime.model().to_string(),
            response,
            plan: None,
            action_arguments: Vec::new(),
            actions: Vec::new(),
        });
    }

    if mode == "analyze_image" {
        if request.images.is_empty() {
            return Err("Attach at least one image to analyze.".to_string());
        }
        let image_prompt = format!(
            "You are Heimdall's security analyst. Inspect the attached image(s) carefully \
             (screenshots, terminal output, error messages, architecture diagrams) and answer:\n\n{}",
            prompt
        );
        let response = runtime
            .reason_with_images(&image_prompt, &request.images, false)
            .await?;
        return Ok(AgentReasonResponse {
            model: runtime.model().to_string(),
            response,
            plan: None,
            action_arguments: Vec::new(),
            actions: Vec::new(),
        });
    }

    let target = request.target.trim();

    if target.is_empty() {
        return Err(
            "Assessment target cannot be empty.".to_string()
        );
    }

    let context =
        AgentContext::discover_installed_tools();

    let agent_prompt =
        build_agent_prompt(prompt, &context);

    let response = runtime
        .reason(&agent_prompt)
        .await?;

    let assessment_request = AssessmentRequest {
        target: AssessmentTarget {
            target_type: AssessmentTargetType::Custom,
            value: target.to_string(),
        },
        objective: prompt.to_string(),
    };

    let plan = planner::create_plan(
        &assessment_request,
        &response,
        &context,
    )?;

    let actions = plan
        .actions
        .iter()
        .map(|action| action_builder::build_action_with_context(action, Some(&context)))
        .collect::<Result<Vec<_>, _>>()?;

    let action_arguments = actions
        .iter()
        .map(|action| action_builder::build_arguments_with_context(action, Some(&context)))
        .collect::<Result<Vec<_>, _>>()?;

    Ok(AgentReasonResponse {
        model: runtime.model().to_string(),
        response,
        plan: Some(plan),
        action_arguments,
        actions,
    })
}

#[tauri::command]
pub async fn save_generated_script(
    app: tauri::AppHandle,
    filename: String,
    content: String,
) -> Result<String, String> {
    if content.trim().is_empty() {
        return Err("Script content cannot be empty.".to_string());
    }
    let clean_name: String = std::path::Path::new(filename.trim())
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("heimdall_script.py")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .collect();
    if clean_name.is_empty() || clean_name == "." || clean_name == ".." {
        return Err("Invalid script filename.".to_string());
    }
    let scripts_dir = crate::commands::data::effective_workspace_dir(&app)?.join("scripts");
    std::fs::create_dir_all(&scripts_dir)
        .map_err(|e| format!("Failed to create scripts directory: {}", e))?;
    let path = scripts_dir.join(&clean_name);
    std::fs::write(&path, content)
        .map_err(|e| format!("Failed to save script '{}': {}", path.display(), e))?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn agent_execute(
    app: tauri::AppHandle,
    request: AgentExecuteRequest,
) -> Result<ScanResult, String> {
    if request.name.trim().is_empty() {
        return Err(
            "Assessment name cannot be empty.".to_string()
        );
    }

    if request.project.trim().is_empty() {
        return Err(
            "Assessment project cannot be empty.".to_string()
        );
    }

    let action = request.action;
    let context = AgentContext::discover_installed_tools();

    let rebuilt_action = action_builder::build_action_with_context(
        &AgentAction {
            action_id: "approved-action".to_string(),
            tool_id: action.tool_id.clone(),
            reason: "Approved by user.".to_string(),
            target: action.target.clone(),
            inputs: action
                .inputs
                .iter()
                .map(|input| AgentActionInput {
                    name: input.name.clone(),
                    value: input.value.clone(),
                })
                .collect(),
        },
        Some(&context),
    )?;

    let arguments =
        action_builder::build_arguments_with_context(
            &rebuilt_action,
            Some(&context),
        )?;

    let target = rebuilt_action
        .target
        .clone()
        .ok_or_else(|| {
            "Approved action requires a target.".to_string()
        })?;

    let target_type =
        infer_scan_type(&rebuilt_action.tool_id);

    let scan_options = strip_trailing_target(
        &rebuilt_action.tool_id,
        arguments,
        &target,
    );

    let config = ScanConfig {
        name: request.name,
        target,
        target_type,
        project: request.project,
        tool_id: rebuilt_action.tool_id,
        scan_options,
    };

    let result =
        tauri::async_runtime::spawn_blocking(
            move || runner::run(&config),
        )
        .await
        .map_err(|error| {
            format!(
                "Agent execution task failed: {}",
                error
            )
        })??;

    store::save_scan(&app, &result)?;

    Ok(result)
}

fn strip_trailing_target(
    tool_id: &str,
    mut arguments: Vec<String>,
    target: &str,
) -> Vec<String> {
    use crate::tools::registry::{self, TargetStrategy};

    match registry::get_tool(tool_id).map(|tool| &tool.target_strategy) {
        Some(TargetStrategy::Flag(flag)) => {
            if arguments.len() >= 2
                && arguments[arguments.len() - 2] == *flag
                && arguments[arguments.len() - 1] == target
            {
                arguments.truncate(arguments.len() - 2);
            }
        }
        Some(TargetStrategy::Append) => {
            if arguments.last().map(String::as_str) == Some(target) {
                arguments.pop();
            }
        }
        None => {}
    }

    arguments
}

fn infer_scan_type(
    tool_id: &str,
) -> ScanType {
    match tool_id {
        "nmap" => ScanType::Network,

        "ffuf" => ScanType::WebApplication,

        "nikto" => ScanType::WebApplication,

        "nuclei" => ScanType::WebApplication,

        _ => ScanType::Network,
    }
}

fn build_agent_prompt(
    user_prompt: &str,
    context: &AgentContext,
) -> String {
    let tool_context =
        serde_json::to_string_pretty(context)
            .unwrap_or_else(|_| {
                "{\"tools\":[]}".to_string()
            });

    format!(
        r#"
You are the planning component of Heimdall,
an authorized security assessment platform.

Your job is to create a structured assessment plan.

STRICT RULES:
1. Reason ONLY from the supplied Heimdall tool context. Do NOT invent tools, input names, or capabilities.
2. OBJECTIVE ADHERENCE: Adhere strictly to the requested objective scope. Do NOT add unrequested scan types (such as OS detection, scripts, or intrusive probes) unless explicitly requested in the objective.
3. You MUST return ONLY valid JSON matching the exact schema below.
4. Do NOT return Markdown code fences or explanations outside the JSON object.
5. Never return executable command strings (e.g. "nmap -p 80 target"). Return ONLY structured actions.
6. tool_id MUST refer to a tool present in the Heimdall tool context.
7. inputs MUST use input names (or flag names) present in the selected tool's input list.

Schema:

{{
  "objective": "string",
  "actions": [
    {{
      "action_id": "string",
      "tool_id": "string",
      "reason": "string",
      "target": "string or null",
      "inputs": [
        {{
          "name": "string",
          "value": "string"
        }}
      ]
    }}
  ]
}}

Rules:

1. action_id must uniquely identify the action.
2. tool_id MUST refer to a tool present in the Heimdall tool context.
3. reason must explain why the selected tool is appropriate.
4. target may contain the target supplied by the user.
5. inputs MUST use input names supported by the selected tool.
6. Do not invent tool capabilities.
7. Do not invent tool inputs.
8. Never invent shell commands.
9. Never return executable command strings.
10. Never assume authorization that was not supplied by Heimdall.
11. You are proposing actions only. Heimdall will validate them before execution.
12. If the request does not contain enough information for a safe assessment plan,
    return an empty actions array.
13. If no installed tool is appropriate, return an empty actions array.

Heimdall tool context:

{}

User assessment request:

{}
"#,
        tool_context,
        user_prompt
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strip_trailing_target_flag_strategy() {
        let context = AgentContext { tools: Vec::new() };
        let action = AgentAction {
            action_id: "a1".to_string(),
            tool_id: "ffuf".to_string(),
            reason: "Fuzz endpoints".to_string(),
            target: Some("https://example.com/FUZZ".to_string()),
            inputs: vec![AgentActionInput {
                name: "wordlist".to_string(),
                value: "/tmp/words.txt".to_string(),
            }],
        };

        let rebuilt = action_builder::build_action_with_context(&action, Some(&context))
            .expect("Should build ffuf action");
        let raw_args = action_builder::build_arguments_with_context(&rebuilt, Some(&context))
            .expect("Should build ffuf arguments");
        assert_eq!(
            raw_args,
            vec!["-w", "/tmp/words.txt", "-u", "https://example.com/FUZZ"]
        );

        let target = rebuilt.target.clone().unwrap();
        let scan_options = strip_trailing_target(&rebuilt.tool_id, raw_args, &target);
        assert_eq!(scan_options, vec!["-w", "/tmp/words.txt"]);
        assert!(!scan_options.contains(&"-u".to_string()));
        assert!(!scan_options.contains(&target));
    }

    #[test]
    fn test_strip_trailing_target_append_strategy() {
        let context = AgentContext { tools: Vec::new() };
        let action = AgentAction {
            action_id: "a2".to_string(),
            tool_id: "nmap".to_string(),
            reason: "Port scan".to_string(),
            target: Some("127.0.0.1".to_string()),
            inputs: vec![AgentActionInput {
                name: "ports".to_string(),
                value: "80,443".to_string(),
            }],
        };

        let rebuilt = action_builder::build_action_with_context(&action, Some(&context))
            .expect("Should build nmap action");
        let raw_args = action_builder::build_arguments_with_context(&rebuilt, Some(&context))
            .expect("Should build nmap arguments");
        assert_eq!(raw_args, vec!["-p", "80,443", "127.0.0.1"]);

        let target = rebuilt.target.clone().unwrap();
        let scan_options = strip_trailing_target(&rebuilt.tool_id, raw_args, &target);
        assert_eq!(scan_options, vec!["-p", "80,443"]);
        assert!(!scan_options.contains(&target));
    }

    #[test]
    fn test_strip_trailing_target_leaves_mismatched_tail_intact() {
        let flag_args = vec![
            "-w".to_string(),
            "/tmp/words.txt".to_string(),
            "-x".to_string(),
            "https://example.com/FUZZ".to_string(),
        ];
        assert_eq!(
            strip_trailing_target("ffuf", flag_args.clone(), "https://example.com/FUZZ"),
            flag_args
        );

        let append_args = vec![
            "-p".to_string(),
            "80".to_string(),
            "10.0.0.1".to_string(),
        ];
        assert_eq!(
            strip_trailing_target("nmap", append_args.clone(), "127.0.0.1"),
            append_args
        );
    }
}

// --- Phase 6: Safe Approval-Gated Verification Agent ---

#[tauri::command]
pub async fn justify_static_candidate(
    app: tauri::AppHandle,
    candidate: crate::analysis::static_scan::StaticFindingCandidate,
    surrounding_context: Option<String>,
) -> Result<crate::agent::verifier::CandidateJustification, String> {
    let settings = crate::commands::data::load_settings(&app)?;
    let runtime = AgentRuntime::from_config(
        &settings.llm_provider,
        &settings.ollama_url,
        &settings.ollama_model,
        &settings.cloud_api_url,
        &settings.cloud_api_key,
        &settings.cloud_model,
    )?;
    let context = surrounding_context.unwrap_or_default();
    crate::agent::verifier::justify_candidate(&runtime, &candidate, &context).await
}

#[tauri::command]
pub async fn propose_verification_checks(
    app: tauri::AppHandle,
    finding_id: String,
) -> Result<Vec<crate::agent::verifier::VerificationProposal>, String> {
    let conn = crate::data::get_workspace_connection(&app)?;
    let finding = crate::data::workspace::get_finding(&conn, &finding_id)?
        .ok_or_else(|| format!("Finding '{}' not found.", finding_id))?;

    let cve_text = format!(
        "{}\n{}\n{}",
        finding.cve_ids, finding.title, finding.description
    );
    let cwe_text = format!(
        "{}\n{}\n{}",
        finding.cwe_ids, finding.title, finding.description
    );
    let cve_ids = crate::data::cve_mapper::extract_cve_ids(&cve_text);
    let cwe_ids = crate::data::cve_mapper::extract_cwe_ids(&cwe_text);

    Ok(crate::agent::verifier::build_verification_proposals(
        &finding.target,
        &cve_ids,
        &cwe_ids,
        |tool_id| {
            crate::tools::registry::get_tool(tool_id)
                .map(|tool| crate::tools::detector::detect(tool).installed)
                .unwrap_or(false)
        },
    ))
}

#[tauri::command]
pub async fn run_verification_check(
    app: tauri::AppHandle,
    finding_id: String,
    proposal: crate::agent::verifier::VerificationProposal,
    append_evidence: bool,
) -> Result<crate::agent::verifier::VerificationOutcome, String> {
    let conn = crate::data::get_workspace_connection(&app)?;
    let mut finding = crate::data::workspace::get_finding(&conn, &finding_id)?
        .ok_or_else(|| format!("Finding '{}' not found.", finding_id))?;

    crate::agent::verifier::validate_proposal_scope(
        &finding.target,
        &proposal.tool_id,
        &proposal.target,
    )?;

    let tool = crate::tools::registry::get_tool(&proposal.tool_id)
        .ok_or_else(|| format!("Tool '{}' is not registered.", proposal.tool_id))?;
    let detected = crate::tools::detector::detect(tool);
    if !detected.installed {
        return Err(format!("Tool '{}' is not installed.", tool.name));
    }
    let executable = detected
        .executable
        .ok_or_else(|| format!("Executable for '{}' could not be resolved.", tool.name))?;

    let args = proposal.args.clone();
    let exec_result = tauri::async_runtime::spawn_blocking(move || {
        crate::process::executor::execute(&executable, &args)
    })
    .await
    .map_err(|error| format!("Verification task failed: {}", error))??;

    let summary = if proposal.tool_id == "searchsploit" {
        let refs = crate::agent::verifier::parse_searchsploit_json(&exec_result.stdout);
        if refs.is_empty() {
            "No matching Exploit-DB references found locally.".to_string()
        } else {
            format!(
                "Found {} Exploit-DB reference(s): {}",
                refs.len(),
                refs.iter()
                    .take(5)
                    .map(|r| format!("EDB-{} ({})", r.edb_id, r.title))
                    .collect::<Vec<_>>()
                    .join("; ")
            )
        }
    } else if exec_result.exit_code == Some(0) {
        format!("Verification completed (exit 0) via {}.", proposal.tool_id)
    } else {
        format!(
            "Verification exited with code {:?} via {}.",
            exec_result.exit_code, proposal.tool_id
        )
    };

    let outcome = crate::agent::verifier::VerificationOutcome {
        proposal_id: proposal.proposal_id,
        tool_id: proposal.tool_id,
        args: proposal.args,
        stdout: exec_result.stdout,
        stderr: exec_result.stderr,
        exit_code: exec_result.exit_code,
        summary,
    };

    if append_evidence {
        let ts = crate::data::reports::now_utc();
        let entry = crate::agent::verifier::format_verification_evidence(&outcome, &ts);
        finding.evidence = if finding.evidence.trim().is_empty() {
            entry
        } else {
            format!("{}\n\n{}", finding.evidence.trim(), entry)
        };
        crate::data::workspace::save_finding(&conn, &finding)?;
    }

    Ok(outcome)
}