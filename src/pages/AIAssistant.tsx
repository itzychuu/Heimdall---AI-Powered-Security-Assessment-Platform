import { useRef, useState } from "react";
import {
  Bot,
  BrainCircuit,
  ChevronRight,
  Copy,
  Crosshair,
  ImagePlus,
  Play,
  Save,
  Send,
  ShieldCheck,
  Sparkles,
  Terminal,
  X,
} from "lucide-react";

import { invoke } from "@tauri-apps/api/core";

import type { BatchScanSummary, ImageAttachment } from "../data/workspace";
import "../styles/ai-assistant.css";

type AssistantMode = "assess" | "script" | "analyze_image";

interface AgentActionInput {
  name: string;
  value: string;
}

interface AgentAction {
  action_id: string;
  tool_id: string;
  reason: string;
  target: string | null;
  inputs: AgentActionInput[];
}

interface AssessmentPlan {
  objective: string;
  actions: AgentAction[];
}

interface ToolActionInput {
  name: string;
  value: string;
}

interface ToolAction {
  tool_id: string;
  target: string | null;
  inputs: ToolActionInput[];
}

interface AgentReasonResponse {
  model: string;
  response: string;
  plan: AssessmentPlan | null;
  action_arguments: string[][];
  actions: ToolAction[];
}

interface ScanResult {
  scan_id: string;
  name: string;
  target: string;
  target_type: string;
  project: string;
  tool_id: string;
  status: string;
  stdout: string;
  stderr: string;
  exit_code: number | null;
}

const suggestions = [
  {
    icon: ShieldCheck,
    title: "Analyze a security finding",
    description: "Understand severity, impact, and remediation.",
  },
  {
    icon: Terminal,
    title: "Explain a scan result",
    description: "Get help interpreting output from a security tool.",
  },
  {
    icon: BrainCircuit,
    title: "Help prioritize vulnerabilities",
    description: "Identify which findings deserve attention first.",
  },
];

export default function AIAssistant() {
  const [mode, setMode] = useState<AssistantMode>("assess");
  const [target, setTarget] = useState("");
  const [message, setMessage] = useState("");
  const [response, setResponse] = useState("");
  const [plan, setPlan] = useState<AssessmentPlan | null>(null);
  const [model, setModel] = useState("");
  const [actionArguments, setActionArguments] =
    useState<string[][]>([]);
  const [actions, setActions] =
    useState<ToolAction[]>([]);
  const [images, setImages] = useState<
    Array<ImageAttachment & { name: string; preview: string }>
  >([]);
  const [savedScriptPath, setSavedScriptPath] = useState("");
  const [batchResult, setBatchResult] = useState<BatchScanSummary | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  const [loading, setLoading] = useState(false);
  const [executing, setExecuting] = useState(false);

  const [error, setError] = useState("");
  const [executionResult, setExecutionResult] =
    useState<ScanResult | null>(null);

  function extractScriptBlock(text: string): { code: string; ext: string } {
    const match = text.match(/```([a-zA-Z0-9_+-]*)\n([\s\S]*?)```/);
    if (!match) return { code: text, ext: "txt" };
    const lang = (match[1] || "").toLowerCase();
    const extMap: Record<string, string> = {
      python: "py",
      py: "py",
      bash: "sh",
      sh: "sh",
      powershell: "ps1",
      ps1: "ps1",
      javascript: "js",
      js: "js",
      yaml: "yaml",
      yml: "yaml",
    };
    return { code: match[2].trim(), ext: extMap[lang] ?? "txt" };
  }

  function handlePickImages(event: React.ChangeEvent<HTMLInputElement>) {
    const files = Array.from(event.target.files ?? []);
    event.target.value = "";
    for (const file of files) {
      if (file.size > 5 * 1024 * 1024) {
        setError(`Image "${file.name}" exceeds the 5 MB limit.`);
        continue;
      }
      const reader = new FileReader();
      reader.onload = () => {
        const dataUrl = String(reader.result ?? "");
        const comma = dataUrl.indexOf(",");
        if (comma === -1) return;
        setImages((prev) => [
          ...prev,
          {
            name: file.name,
            mime_type: file.type || "image/png",
            base64_data: dataUrl.slice(comma + 1),
            preview: dataUrl,
          },
        ]);
      };
      reader.readAsDataURL(file);
    }
  }

  async function handleSaveScript() {
    const { code, ext } = extractScriptBlock(response);
    const filename = `heimdall_script_${Date.now()}.${ext}`;
    setError("");
    try {
      const path = await invoke<string>("save_generated_script", {
        filename,
        content: code,
      });
      setSavedScriptPath(path);
    } catch (err) {
      setError(String(err));
    }
  }

  async function handleRunAllParallel() {
    const trimmedTarget = target.trim() || actions[0]?.target?.trim() || "";
    const toolIds = actions.map((a) => a.tool_id);
    if (!trimmedTarget || toolIds.length === 0) return;
    setExecuting(true);
    setError("");
    setBatchResult(null);
    try {
      const summary = await invoke<BatchScanSummary>("run_parallel_scan", {
        request: {
          target: trimmedTarget,
          project: "AI Assistant",
          tool_ids: toolIds,
          max_concurrency: 3,
        },
      });
      setBatchResult(summary);
    } catch (err) {
      setError(String(err));
    } finally {
      setExecuting(false);
    }
  }

  async function handleSubmit(
    event: React.FormEvent<HTMLFormElement>,
  ) {
    event.preventDefault();

    const prompt = message.trim();
    const trimmedTarget = target.trim();

    if (!prompt || loading || executing) {
      return;
    }
    if (mode === "assess" && !trimmedTarget) {
      return;
    }
    if (mode === "analyze_image" && images.length === 0) {
      setError("Attach at least one image to analyze.");
      return;
    }

    setLoading(true);
    setError("");
    setResponse("");
    setPlan(null);
    setModel("");
    setActionArguments([]);
    setActions([]);
    setExecutionResult(null);
    setSavedScriptPath("");
    setBatchResult(null);

    try {
      const result = await invoke<AgentReasonResponse>(
        "agent_reason",
        {
          request: {
            prompt,
            target: trimmedTarget,
            mode,
            images:
              mode === "analyze_image"
                ? images.map(({ mime_type, base64_data }) => ({
                    mime_type,
                    base64_data,
                  }))
                : [],
          },
        },
      );

      setModel(result.model);
      setResponse(result.response);
      setPlan(result.plan);
      setActionArguments(result.action_arguments);
      setActions(result.actions);
      setMessage("");
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }

  async function handleExecute(
    actionIndex: number,
  ) {
    const action = actions[actionIndex];

    if (!action) {
      setError(
        "The selected assessment action could not be found.",
      );
      return;
    }

    if (!action.target?.trim()) {
      setError(
        "The approved assessment action does not contain a target.",
      );
      return;
    }

    setExecuting(true);
    setError("");
    setExecutionResult(null);

    try {
      const result = await invoke<ScanResult>(
        "agent_execute",
        {
          request: {
            action,
            name: `AI Assessment - ${action.tool_id}`,
            project: "AI Assistant",
          },
        },
      );

      setExecutionResult(result);
    } catch (err) {
      setError(String(err));
    } finally {
      setExecuting(false);
    }
  }

  function handleSuggestion(
    title: string,
  ) {
    setMessage(title);
  }

  return (
    <div className="page ai-page">
      <div className="ai-header">
        <div>
          <h1>AI Assistant</h1>

          <p>
            Run tool-based tests, generate manual scripts, or analyze screenshots.
          </p>
        </div>

        <div style={{ display: "flex", gap: "8px" }}>
          {(
            [
              ["assess", "Tool Test"],
              ["script", "Generate Script"],
              ["analyze_image", "Analyze Image"],
            ] as Array<[AssistantMode, string]>
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              className={
                mode === id ? "primary-button" : "secondary-button"
              }
              onClick={() => {
                setMode(id);
                setError("");
              }}
            >
              {label}
            </button>
          ))}
        </div>
      </div>

      <section className="card ai-workspace">

        {/* Empty state */}
        {!response &&
          !error &&
          !loading &&
          !executionResult && (
            <div className="ai-empty-state">
              <div className="ai-avatar">
                <Sparkles size={25} />
              </div>

              <h2>
                How can Heimdall help?
              </h2>

              <p>
                Ask questions about your security
                assessments, findings, scans, or
                security tools.
              </p>
            </div>
          )}

        {/* Loading state */}
        {loading && (
          <div className="ai-empty-state">
            <div className="ai-avatar">
              <Sparkles size={25} />
            </div>

            <h2>
              Heimdall is thinking...
            </h2>

            <p>
              Analyzing the request and preparing
              an assessment plan.
            </p>
          </div>
        )}

        {/* Agent response */}
        {response && (
          <div className="ai-response">

            <div className="ai-avatar">
              <Bot size={22} />
            </div>

            <h2>
              Assessment Response
            </h2>

            {model && (
              <p>
                Model:{" "}
                <strong>{model}</strong>
              </p>
            )}

            <pre>
              {response}
            </pre>

            {mode === "script" && (
              <div style={{ display: "flex", gap: "8px", alignItems: "center", marginTop: "10px", flexWrap: "wrap" }}>
                <button
                  type="button"
                  className="secondary-button"
                  onClick={() => navigator.clipboard?.writeText(extractScriptBlock(response).code)}
                >
                  <Copy size={14} /> Copy Script
                </button>
                <button
                  type="button"
                  className="primary-button"
                  onClick={handleSaveScript}
                >
                  <Save size={14} /> Save to Workspace
                </button>
                {savedScriptPath && (
                  <span style={{ color: "#34d399", fontSize: "12px" }}>
                    Saved: {savedScriptPath}
                  </span>
                )}
              </div>
            )}

            {/* Assessment plan */}
            {plan && (
              <div className="ai-plan">

                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "10px" }}>
                  <h3>
                    Proposed Assessment Plan
                  </h3>
                  {actions.length > 1 && (
                    <button
                      type="button"
                      className="secondary-button"
                      onClick={handleRunAllParallel}
                      disabled={executing || loading}
                    >
                      <Play size={14} /> Run All in Parallel
                    </button>
                  )}
                </div>

                {batchResult && (
                  <div className="cve-chip-row" style={{ margin: "8px 0" }}>
                    <span className="cve-chip">
                      Completed: {batchResult.results.length} tools
                    </span>
                    <span className="cve-chip">
                      CVEs: {batchResult.extracted_cve_ids.length}
                    </span>
                    {batchResult.kev_matches.length > 0 && (
                      <span className="cve-chip cve-chip-kev">
                        KEV: {batchResult.kev_matches.join(", ")}
                      </span>
                    )}
                  </div>
                )}

                <p>
                  <strong>
                    Objective:
                  </strong>{" "}
                  {plan.objective}
                </p>

                {plan.actions.length === 0 ? (
                  <p>
                    No actions were proposed
                    for this request.
                  </p>
                ) : (
                  plan.actions.map(
                    (action, index) => (
                      <div
                        key={action.action_id}
                        className="ai-action"
                      >

                        <strong>
                          {action.action_id}
                        </strong>

                        <span>
                          Tool:{" "}
                          {action.tool_id}
                        </span>

                        <span>
                          Reason:{" "}
                          {action.reason}
                        </span>

                        {action.target && (
                          <span>
                            Target:{" "}
                            {action.target}
                          </span>
                        )}

                        {/* Inputs */}
                        {action.inputs.length >
                          0 && (
                          <div>
                            <strong>
                              Inputs:
                            </strong>

                            {action.inputs.map(
                              (input) => (
                                <div
                                  key={
                                    input.name
                                  }
                                >
                                  {input.name}:{" "}
                                  {input.value}
                                </div>
                              ),
                            )}
                          </div>
                        )}

                        {/* Generated arguments */}
                        {actionArguments[
                          index
                        ] && (
                          <div>
                            <strong>
                              Generated Arguments:
                            </strong>

                            <pre>
                              {JSON.stringify(
                                actionArguments[
                                  index
                                ],
                                null,
                                2,
                              )}
                            </pre>
                          </div>
                        )}

                        {/* Approval / execution */}
                        {actions[index] && (
                          <div className="ai-execution">

                            <button
                              type="button"
                              className="ai-execute-button"
                              onClick={() =>
                                handleExecute(
                                  index,
                                )
                              }
                              disabled={
                                executing ||
                                loading
                              }
                            >
                              <Play
                                size={16}
                              />

                              {executing
                                ? "Executing..."
                                : "Approve & Execute"}
                            </button>

                            <span>
                              Heimdall will
                              revalidate this
                              action before
                              execution.
                            </span>

                          </div>
                        )}

                      </div>
                    ),
                  )
                )}

              </div>
            )}

          </div>
        )}

        {/* Execution result */}
        {executionResult && (
          <div className="ai-execution-result">

            <div className="ai-avatar">
              <ShieldCheck size={22} />
            </div>

            <h2>
              Assessment Completed
            </h2>

            <div>
              <strong>
                Scan ID:
              </strong>{" "}
              {executionResult.scan_id}
            </div>

            <div>
              <strong>
                Tool:
              </strong>{" "}
              {executionResult.tool_id}
            </div>

            <div>
              <strong>
                Target:
              </strong>{" "}
              {executionResult.target}
            </div>

            <div>
              <strong>
                Status:
              </strong>{" "}
              {executionResult.status}
            </div>

            <div>
              <strong>
                Exit Code:
              </strong>{" "}
              {executionResult.exit_code ??
                "Unknown"}
            </div>

            {executionResult.stdout && (
              <div>
                <h3>
                  Standard Output
                </h3>

                <pre>
                  {executionResult.stdout}
                </pre>
              </div>
            )}

            {executionResult.stderr && (
              <div>
                <h3>
                  Standard Error
                </h3>

                <pre>
                  {executionResult.stderr}
                </pre>
              </div>
            )}

          </div>
        )}

        {/* Error state */}
        {error && (
          <div className="ai-error">
            <h2>
              Agent Error
            </h2>

            <p>
              {error}
            </p>
          </div>
        )}

        {/* Suggestions */}
        <div className="ai-suggestions">
          {suggestions.map(
            (suggestion) => {
              const Icon =
                suggestion.icon;

              return (
                <button
                  key={suggestion.title}
                  type="button"
                  className="ai-suggestion"
                  onClick={() =>
                    handleSuggestion(
                      suggestion.title,
                    )
                  }
                  disabled={
                    loading ||
                    executing
                  }
                >
                  <div className="ai-suggestion-icon">
                    <Icon size={18} />
                  </div>

                  <div className="ai-suggestion-content">
                    <strong>
                      {suggestion.title}
                    </strong>

                    <span>
                      {
                        suggestion.description
                      }
                    </span>
                  </div>

                  <ChevronRight
                    className="ai-suggestion-arrow"
                    size={17}
                  />
                </button>
              );
            },
          )}
        </div>

        {/* Status */}
        <div className="ai-status">

          <div className="ai-status-indicator">
            <span className="ai-status-dot" />

            <span>
              AI Assistant
            </span>
          </div>

          <span className="ai-status-text">
            {loading
              ? "Thinking..."
              : executing
                ? "Executing..."
                : "Ready"}
          </span>

        </div>

        {/* Input */}
        <form
          className="ai-form"
          onSubmit={handleSubmit}
        >
          {mode === "assess" && (
            <div className="ai-input-container ai-target-container">
              <div className="ai-input-icon">
                <Crosshair size={18} />
              </div>

              <input
                type="text"
                value={target}
                onChange={(event) =>
                  setTarget(
                    event.target.value,
                  )
                }
                placeholder="Target (e.g. 127.0.0.1 or https://example.com)"
                aria-label="Assessment target"
                disabled={
                  loading ||
                  executing
                }
              />
            </div>
          )}

          {mode === "analyze_image" && (
            <div style={{ display: "flex", gap: "8px", alignItems: "center", flexWrap: "wrap", marginBottom: "8px" }}>
              <input
                ref={fileInputRef}
                type="file"
                accept="image/png,image/jpeg,image/webp"
                multiple
                style={{ display: "none" }}
                onChange={handlePickImages}
              />
              <button
                type="button"
                className="secondary-button"
                onClick={() => fileInputRef.current?.click()}
                disabled={loading}
              >
                <ImagePlus size={15} /> Attach Image
              </button>
              {images.map((img, idx) => (
                <div
                  key={`${img.name}-${idx}`}
                  className="cve-chip"
                  style={{ display: "inline-flex", alignItems: "center", gap: "6px" }}
                >
                  <img
                    src={img.preview}
                    alt={img.name}
                    style={{ width: 22, height: 22, objectFit: "cover", borderRadius: 3 }}
                  />
                  <span>{img.name}</span>
                  <button
                    type="button"
                    style={{ background: "none", border: 0, color: "inherit", cursor: "pointer", padding: 0 }}
                    aria-label={`Remove ${img.name}`}
                    onClick={() => setImages((prev) => prev.filter((_, i) => i !== idx))}
                  >
                    <X size={12} />
                  </button>
                </div>
              ))}
            </div>
          )}

          <div className="ai-input-container">
            <div className="ai-input-icon">
              <Bot size={19} />
            </div>

            <input
              type="text"
              value={message}
              onChange={(event) =>
                setMessage(
                  event.target.value,
                )
              }
              placeholder={
                mode === "script"
                  ? "Describe the security script to generate (e.g. Python HTTP header checker)..."
                  : mode === "analyze_image"
                    ? "Ask about the attached screenshot(s)..."
                    : "Ask Heimdall to run a tool assessment..."
              }
              aria-label="Ask Heimdall anything"
              disabled={
                loading ||
                executing
              }
            />

            <button
              type="submit"
              className="ai-send-button"
              aria-label="Send message"
              disabled={
                !message.trim() ||
                (mode === "assess" && !target.trim()) ||
                (mode === "analyze_image" && images.length === 0) ||
                loading ||
                executing
              }
            >
              <Send size={17} />
            </button>
          </div>
        </form>

        {/* Disclaimer */}
        <div className="ai-disclaimer">
          <span>
            Heimdall AI will assist with
            security analysis.
          </span>

          <span>
            Always verify important
            security decisions.
          </span>
        </div>

      </section>
    </div>
  );
}