import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useNavigate } from "react-router-dom";
import {
  Bot,
  Check,
  ChevronRight,
  Database,
  FolderOpen,
  Info,
  KeyRound,
  Monitor,
  Palette,
  RefreshCw,
  Settings as SettingsIcon,
  Shield,
  SlidersHorizontal,
  Wrench,
} from "lucide-react";

import {
  formatBytes,
  formatShortDate,
  type AppSettings,
  type LocalModelInfo,
  type SourceSyncStatus,
} from "../data/workspace";
import "../styles/settings.css";

interface ToolDetectionSummary {
  tool_id: string;
  installed: boolean;
}

const CLOUD_PRESETS = [
  { label: "OpenAI", url: "https://api.openai.com/v1" },
  { label: "Anthropic (Claude)", url: "https://api.anthropic.com/v1" },
  {
    label: "Google Gemini",
    url: "https://generativelanguage.googleapis.com/v1beta/openai",
  },
  { label: "OpenRouter", url: "https://openrouter.ai/api/v1" },
  { label: "Groq", url: "https://api.groq.com/openai/v1" },
  { label: "DeepSeek", url: "https://api.deepseek.com/v1" },
  { label: "Custom", url: "" },
];

type SettingsSection =
  | "General"
  | "Security Tools"
  | "AI Assistant"
  | "Workspace"
  | "About";

const sections: Array<{
  id: SettingsSection;
  label: string;
  description: string;
  icon: typeof SettingsIcon;
}> = [
  {
    id: "General",
    label: "General",
    description: "Application preferences",
    icon: SlidersHorizontal,
  },
  {
    id: "Security Tools",
    label: "Security Tools",
    description: "Tool detection and paths",
    icon: Wrench,
  },
  {
    id: "AI Assistant",
    label: "AI Assistant",
    description: "AI provider and model",
    icon: Bot,
  },
  {
    id: "Workspace",
    label: "Workspace",
    description: "Data and storage",
    icon: FolderOpen,
  },
  {
    id: "About",
    label: "About",
    description: "Heimdall information",
    icon: Info,
  },
];

function SectionIcon({
  section,
}: {
  section: SettingsSection;
}) {
  const item = sections.find(
    (entry) => entry.id === section,
  );

  if (!item) {
    return <SettingsIcon size={18} />;
  }

  const Icon = item.icon;

  return <Icon size={18} />;
}

export default function Settings() {
  const navigate = useNavigate();

  const [activeSection, setActiveSection] =
    useState<SettingsSection>("General");

  const [theme, setTheme] = useState("Dark");

  const [launchOnStartup, setLaunchOnStartup] =
    useState(false);

  const [autoDetectTools, setAutoDetectTools] =
    useState(true);

  const [detectingTools, setDetectingTools] = useState(false);
  const [toolDetectStatus, setToolDetectStatus] = useState<{
    kind: "success" | "error";
    message: string;
  } | null>(null);

  const [nvdApiKey, setNvdApiKey] = useState("");
  const [llmProvider, setLlmProvider] = useState<"local" | "cloud">("local");
  const [ollamaUrl, setOllamaUrl] = useState("http://127.0.0.1:11434");
  const [ollamaModel, setOllamaModel] = useState("");
  const [cloudApiUrl, setCloudApiUrl] = useState("https://api.openai.com/v1");
  const [cloudApiKey, setCloudApiKey] = useState("");
  const [cloudModel, setCloudModel] = useState("");

  const [workspaceDir, setWorkspaceDir] = useState("");
  const [defaultWorkspaceDir, setDefaultWorkspaceDir] = useState("");
  const [savingWorkspace, setSavingWorkspace] = useState(false);
  const [workspaceStatus, setWorkspaceStatus] = useState<{
    kind: "success" | "error";
    message: string;
  } | null>(null);

  const [localModels, setLocalModels] = useState<LocalModelInfo[]>([]);
  const [detectingModels, setDetectingModels] = useState(false);
  const [modelDetectNote, setModelDetectNote] = useState("");

  const [savingLlm, setSavingLlm] = useState(false);
  const [testingLlm, setTestingLlm] = useState(false);
  const [llmStatus, setLlmStatus] = useState<{
    kind: "success" | "error";
    message: string;
  } | null>(null);

  const [savingKey, setSavingKey] = useState(false);
  const [keyStatus, setKeyStatus] = useState<{
    kind: "success" | "error";
    message: string;
  } | null>(null);

  const [syncingCves, setSyncingCves] = useState(false);
  const [syncStatus, setSyncStatus] = useState<{
    kind: "success" | "error";
    message: string;
  } | null>(null);
  const [syncSources, setSyncSources] = useState<SourceSyncStatus[]>([]);

  function currentSettings(overrides?: Partial<AppSettings>): AppSettings {
    return {
      nvd_api_key: nvdApiKey.trim(),
      llm_provider: llmProvider,
      ollama_url: ollamaUrl.trim() || "http://127.0.0.1:11434",
      ollama_model: ollamaModel.trim(),
      cloud_api_url: cloudApiUrl.trim() || "https://api.openai.com/v1",
      cloud_api_key: cloudApiKey.trim(),
      cloud_model: cloudModel.trim(),
      workspace_dir: workspaceDir.trim(),
      ...overrides,
    };
  }

  async function detectLocalModels(urlOverride?: string) {
    setDetectingModels(true);
    setModelDetectNote("");
    try {
      const models = await invoke<LocalModelInfo[]>("list_local_models", {
        ollamaUrl: (urlOverride ?? ollamaUrl).trim() || null,
      });
      setLocalModels(models);
      if (models.length === 0) {
        setOllamaModel("");
        setModelDetectNote("No local models detected on this system.");
      } else {
        setOllamaModel((current) =>
          models.some((m) => m.name === current) ? current : models[0].name,
        );
        setModelDetectNote(
          `Detected ${models.length} local model${models.length === 1 ? "" : "s"}.`,
        );
      }
    } catch (err) {
      setLocalModels([]);
      setModelDetectNote(String(err));
    } finally {
      setDetectingModels(false);
    }
  }

  async function handleDetectTools() {
    setDetectingTools(true);
    setToolDetectStatus(null);
    try {
      const results = await invoke<ToolDetectionSummary[]>("detect_tools");
      const installed = results.filter((r) => r.installed);
      const names = installed.map((r) => r.tool_id).join(", ");
      setToolDetectStatus({
        kind: "success",
        message:
          installed.length > 0
            ? `Detected ${installed.length} of ${results.length} tools installed: ${names}.`
            : `Scanned ${results.length} tools; none are currently installed on PATH.`,
      });
    } catch (err) {
      setToolDetectStatus({ kind: "error", message: String(err) });
    } finally {
      setDetectingTools(false);
    }
  }

  async function handlePickWorkspaceFolder() {
    setWorkspaceStatus(null);
    try {
      const picked = await invoke<string | null>("pick_workspace_folder");
      if (picked) {
        setWorkspaceDir(picked);
        const saved = await invoke<AppSettings>("save_settings", {
          settings: currentSettings({ workspace_dir: picked }),
        });
        setWorkspaceDir(saved.workspace_dir);
        setWorkspaceStatus({
          kind: "success",
          message: `Workspace location updated to ${saved.workspace_dir}.`,
        });
      }
    } catch (err) {
      setWorkspaceStatus({ kind: "error", message: String(err) });
    }
  }

  async function handleSaveWorkspace(dirOverride?: string) {
    setSavingWorkspace(true);
    setWorkspaceStatus(null);
    const nextDir = (dirOverride ?? workspaceDir).trim();
    try {
      const saved = await invoke<AppSettings>("save_settings", {
        settings: currentSettings({ workspace_dir: nextDir }),
      });
      setWorkspaceDir(saved.workspace_dir);
      setWorkspaceStatus({
        kind: "success",
        message: saved.workspace_dir
          ? `Workspace saved: ${saved.workspace_dir}`
          : "Workspace reset to default app data directory.",
      });
    } catch (err) {
      setWorkspaceStatus({ kind: "error", message: String(err) });
    } finally {
      setSavingWorkspace(false);
    }
  }

  async function handleOpenWorkspaceFolder() {
    setWorkspaceStatus(null);
    try {
      await invoke("open_workspace_dir");
    } catch (err) {
      setWorkspaceStatus({ kind: "error", message: String(err) });
    }
  }

  useEffect(() => {
    let active = true;

    invoke<AppSettings>("get_settings")
      .then((settings) => {
        if (active) {
          setNvdApiKey(settings.nvd_api_key ?? "");
          setLlmProvider(settings.llm_provider === "cloud" ? "cloud" : "local");
          setOllamaUrl(settings.ollama_url || "http://127.0.0.1:11434");
          setOllamaModel(settings.ollama_model ?? "");
          setCloudApiUrl(settings.cloud_api_url || "https://api.openai.com/v1");
          setCloudApiKey(settings.cloud_api_key ?? "");
          setCloudModel(settings.cloud_model ?? "");
          setWorkspaceDir(settings.workspace_dir ?? "");
        }
      })
      .catch(() => {
        // Ignore when running outside Tauri runtime.
      });

    invoke<string>("get_default_workspace_dir")
      .then((dir) => {
        if (active) setDefaultWorkspaceDir(dir);
      })
      .catch(() => {
        // Ignore when running outside Tauri runtime.
      });

    invoke<SourceSyncStatus[]>("get_sync_status")
      .then((list) => {
        if (active) setSyncSources(list);
      })
      .catch(() => {
        // Ignore when running outside Tauri runtime.
      });

    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    if (activeSection === "AI Assistant" && llmProvider === "local") {
      detectLocalModels();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeSection, llmProvider]);

  async function handleSaveNvdApiKey() {
    const trimmed = nvdApiKey.trim();
    if (!trimmed) {
      setKeyStatus({
        kind: "error",
        message: "NVD API key cannot be empty.",
      });
      return;
    }

    setSavingKey(true);
    setKeyStatus(null);

    try {
      const saved = await invoke<AppSettings>("save_settings", {
        settings: currentSettings(),
      });
      setNvdApiKey(saved.nvd_api_key);
      setKeyStatus({
        kind: "success",
        message: "NVD API key saved.",
      });
    } catch (err) {
      setKeyStatus({
        kind: "error",
        message: String(err),
      });
    } finally {
      setSavingKey(false);
    }
  }

  async function handleSaveLlmSettings() {
    setSavingLlm(true);
    setLlmStatus(null);
    try {
      const saved = await invoke<AppSettings>("save_settings", {
        settings: currentSettings(),
      });
      setLlmProvider(saved.llm_provider);
      setOllamaUrl(saved.ollama_url);
      setOllamaModel(saved.ollama_model);
      setCloudApiUrl(saved.cloud_api_url);
      setCloudApiKey(saved.cloud_api_key);
      setCloudModel(saved.cloud_model);
      setLlmStatus({
        kind: "success",
        message: `AI provider settings saved (${saved.llm_provider === "cloud" ? saved.cloud_model || "cloud" : saved.ollama_model || "none selected"}).`,
      });
    } catch (err) {
      setLlmStatus({
        kind: "error",
        message: String(err),
      });
    } finally {
      setSavingLlm(false);
    }
  }

  async function handleTestLlmConnection() {
    setTestingLlm(true);
    setLlmStatus(null);
    try {
      const msg = await invoke<string>("test_llm_connection", {
        settings: currentSettings(),
      });
      setLlmStatus({ kind: "success", message: msg });
    } catch (err) {
      setLlmStatus({ kind: "error", message: String(err) });
    } finally {
      setTestingLlm(false);
    }
  }

  async function handleSyncCveDatabase() {
    const trimmed = nvdApiKey.trim();
    if (!trimmed) {
      setSyncStatus({
        kind: "error",
        message: "Enter and save your NVD API key before syncing.",
      });
      return;
    }

    setSyncingCves(true);
    setSyncStatus(null);

    try {
      const count = await invoke<number>("sync_nvd_data", {
        apiKey: trimmed,
      });
      setSyncStatus({
        kind: "success",
        message: `Synced ${count.toLocaleString()} CVE record${count === 1 ? "" : "s"}.`,
      });
    } catch (err) {
      setSyncStatus({
        kind: "error",
        message: String(err),
      });
    } finally {
      setSyncingCves(false);
    }
  }

  function renderGeneralSettings() {
    return (
      <>
        <div className="settings-section-header">
          <div>
            <h2>General</h2>

            <p>
              Configure general Heimdall application
              preferences.
            </p>
          </div>
        </div>

        <div className="settings-group">
          <div className="settings-group-title">
            Appearance
          </div>

          <div className="settings-row">
            <div className="settings-row-icon">
              <Palette size={18} />
            </div>

            <div className="settings-row-content">
              <strong>Theme</strong>

              <span>
                Choose how Heimdall appears on your system.
              </span>
            </div>

            <select
              value={theme}
              onChange={(event) =>
                setTheme(event.target.value)
              }
              className="settings-select"
            >
              <option value="Dark">Dark</option>
              <option value="Light">Light</option>
              <option value="System">System</option>
            </select>
          </div>
        </div>

        <div className="settings-group">
          <div className="settings-group-title">
            Application
          </div>

          <div className="settings-row">
            <div className="settings-row-icon">
              <Monitor size={18} />
            </div>

            <div className="settings-row-content">
              <strong>Launch on startup</strong>

              <span>
                Start Heimdall automatically when you sign
                in to your system.
              </span>
            </div>

            <button
              type="button"
              className={`settings-toggle ${
                launchOnStartup
                  ? "settings-toggle-active"
                  : ""
              }`}
              onClick={() =>
                setLaunchOnStartup(
                  !launchOnStartup,
                )
              }
              aria-label="Toggle launch on startup"
              aria-pressed={launchOnStartup}
            >
              <span />
            </button>
          </div>

          <div className="settings-row">
            <div className="settings-row-icon">
              <RefreshCw size={18} />
            </div>

            <div className="settings-row-content">
              <strong>Automatic tool detection</strong>

              <span>
                Check for installed security tools when
                Heimdall starts.
              </span>
            </div>

            <button
              type="button"
              className={`settings-toggle ${
                autoDetectTools
                  ? "settings-toggle-active"
                  : ""
              }`}
              onClick={() =>
                setAutoDetectTools(
                  !autoDetectTools,
                )
              }
              aria-label="Toggle automatic tool detection"
              aria-pressed={autoDetectTools}
            >
              <span />
            </button>
          </div>
        </div>
      </>
    );
  }

  function renderSecurityToolsSettings() {
    return (
      <>
        <div className="settings-section-header">
          <div>
            <h2>Security Tools</h2>

            <p>
              Manage how Heimdall discovers and uses
              security tools.
            </p>
          </div>
        </div>

        <div className="settings-group">
          <div className="settings-group-title">
            Tool Management
          </div>

          <button
            type="button"
            className="settings-action-row"
            onClick={handleDetectTools}
            disabled={detectingTools}
          >
            <div className="settings-row-icon">
              <Shield size={18} />
            </div>

            <div className="settings-row-content">
              <strong>
                {detectingTools
                  ? "Scanning system for tools..."
                  : "Detect installed tools"}
              </strong>

              <span>
                Scan your system for supported security
                tools.
              </span>
            </div>

            <ChevronRight size={18} />
          </button>

          {toolDetectStatus && (
            <div
              className={`settings-status-message ${
                toolDetectStatus.kind === "error"
                  ? "settings-status-error"
                  : "settings-status-success"
              }`}
            >
              {toolDetectStatus.message}
            </div>
          )}

          <button
            type="button"
            className="settings-action-row"
            onClick={() => navigate("/tools")}
          >
            <div className="settings-row-icon">
              <Wrench size={18} />
            </div>

            <div className="settings-row-content">
              <strong>Manage custom tools</strong>

              <span>
                Add tools installed outside the standard
                system paths.
              </span>
            </div>

            <ChevronRight size={18} />
          </button>
        </div>

        <div className="settings-info-box">
          <Shield size={17} />

          <div>
            <strong>Tool installation</strong>

            <p>
              Heimdall can use supported system package
              managers where available. You can also
              configure manually installed tools.
            </p>
          </div>
        </div>
      </>
    );
  }

  function renderAISettings() {
    return (
      <>
        <div className="settings-section-header">
          <div>
            <h2>AI Assistant</h2>
            <p>
              Choose a local Ollama model (auto-detected) or a cloud
              OpenAI-compatible endpoint.
            </p>
          </div>
        </div>

        <div className="settings-group">
          <div className="settings-group-title">Provider</div>

          <div className="settings-row">
            <div className="settings-row-icon">
              <Bot size={18} />
            </div>

            <div className="settings-row-content">
              <strong>AI provider</strong>
              <span>
                Choose whether Heimdall runs reasoning locally or via a cloud API.
              </span>
            </div>

            <select
              value={llmProvider}
              onChange={(event) => {
                setLlmProvider(event.target.value as "local" | "cloud");
              }}
              className="settings-select"
              aria-label="AI provider"
            >
              <option value="local">Local (Ollama)</option>
              <option value="cloud">Cloud (OpenAI-compatible)</option>
            </select>
          </div>

          {llmProvider === "local" ? (
            <>
              <div className="settings-row">
                <div className="settings-row-icon">
                  <Bot size={18} />
                </div>
                <div className="settings-row-content">
                  <strong>Ollama URL</strong>
                  <span>Base URL of your local Ollama server.</span>
                </div>
                <input
                  type="text"
                  value={ollamaUrl}
                  onChange={(event) => setOllamaUrl(event.target.value)}
                  className="settings-text-input"
                  aria-label="Ollama URL"
                  placeholder="http://127.0.0.1:11434"
                />
              </div>

              <div className="settings-row">
                <div className="settings-row-icon">
                  <RefreshCw
                    size={18}
                    className={detectingModels ? "settings-spin" : ""}
                  />
                </div>
                <div className="settings-row-content">
                  <strong>Local Model</strong>
                  <span>
                    {modelDetectNote ||
                      "Heimdall scans Ollama, manifests, and LM Studio for models on your system."}
                  </span>
                </div>
                <div className="settings-inline-controls">
                  {localModels.length > 0 ? (
                    <select
                      value={
                        localModels.some((m) => m.name === ollamaModel)
                          ? ollamaModel
                          : localModels[0].name
                      }
                      onChange={(event) => setOllamaModel(event.target.value)}
                      className="settings-select"
                      aria-label="Select local model"
                    >
                      {localModels.map((model) => (
                        <option key={model.name} value={model.name}>
                          {model.name}
                          {model.size_bytes
                            ? ` (${formatBytes(model.size_bytes)})`
                            : ""}
                        </option>
                      ))}
                    </select>
                  ) : (
                    <input
                      type="text"
                      value={ollamaModel}
                      onChange={(event) => setOllamaModel(event.target.value)}
                      className="settings-text-input"
                      aria-label="Local model name"
                      placeholder="No local models found"
                    />
                  )}
                  <button
                    type="button"
                    className="settings-value-button"
                    onClick={() => detectLocalModels()}
                    disabled={detectingModels}
                  >
                    {detectingModels ? "Scanning..." : "Refresh"}
                  </button>
                </div>
              </div>
            </>
          ) : (
            <>
              <div className="settings-row">
                <div className="settings-row-icon">
                  <Bot size={18} />
                </div>
                <div className="settings-row-content">
                  <strong>Provider Preset</strong>
                  <span>
                    Quick-fill the API URL for OpenAI, Anthropic, Gemini, OpenRouter, Groq, or DeepSeek.
                  </span>
                </div>
                <select
                  value={
                    CLOUD_PRESETS.find((p) => p.url && p.url === cloudApiUrl)
                      ?.url ?? ""
                  }
                  onChange={(event) => {
                    if (event.target.value) {
                      setCloudApiUrl(event.target.value);
                    }
                  }}
                  className="settings-select"
                  aria-label="Cloud provider preset"
                >
                  {CLOUD_PRESETS.map((preset) => (
                    <option key={preset.label} value={preset.url}>
                      {preset.label}
                    </option>
                  ))}
                </select>
              </div>

              <div className="settings-row">
                <div className="settings-row-icon">
                  <Bot size={18} />
                </div>
                <div className="settings-row-content">
                  <strong>API Base URL</strong>
                  <span>
                    OpenAI-compatible base URL or Anthropic https://api.anthropic.com/v1.
                  </span>
                </div>
                <input
                  type="text"
                  value={cloudApiUrl}
                  onChange={(event) => setCloudApiUrl(event.target.value)}
                  className="settings-text-input"
                  aria-label="Cloud API base URL"
                  placeholder="https://api.openai.com/v1"
                />
              </div>

              <div className="settings-row">
                <div className="settings-row-icon">
                  <KeyRound size={18} />
                </div>
                <div className="settings-row-content">
                  <strong>API Key</strong>
                  <span>Stored locally in settings.json outside the repository.</span>
                </div>
                <input
                  type="password"
                  value={cloudApiKey}
                  onChange={(event) => setCloudApiKey(event.target.value)}
                  className="settings-text-input"
                  aria-label="Cloud API key"
                  placeholder="Enter API key"
                />
              </div>

              <div className="settings-row">
                <div className="settings-row-icon">
                  <Bot size={18} />
                </div>
                <div className="settings-row-content">
                  <strong>Model</strong>
                  <span>Model identifier accepted by the endpoint.</span>
                </div>
                <input
                  type="text"
                  value={cloudModel}
                  onChange={(event) => setCloudModel(event.target.value)}
                  className="settings-text-input"
                  aria-label="Cloud model name"
                  placeholder="e.g. gpt-4o-mini"
                />
              </div>
            </>
          )}

          <div className="settings-row">
            <div className="settings-row-content">
              <strong>Apply &amp; verify</strong>
              <span>
                Save your active provider and optionally test connectivity.
              </span>
            </div>
            <div className="settings-inline-controls">
              <button
                type="button"
                className="settings-value-button"
                onClick={handleTestLlmConnection}
                disabled={testingLlm || savingLlm}
              >
                {testingLlm ? "Testing..." : "Test Connection"}
              </button>
              <button
                type="button"
                className="settings-sync-button"
                onClick={handleSaveLlmSettings}
                disabled={savingLlm || testingLlm}
              >
                {savingLlm ? "Saving..." : "Save Settings"}
              </button>
            </div>
          </div>

          {llmStatus && (
            <div
              className={`settings-status-message ${
                llmStatus.kind === "error"
                  ? "settings-status-error"
                  : "settings-status-success"
              }`}
            >
              {llmStatus.message}
            </div>
          )}
        </div>

        <div className="settings-info-box">
          <Bot size={17} />
          <div>
            <strong>{llmProvider === "local" ? "Local AI (Ollama)" : "Cloud AI"}</strong>
            <p>
              {llmProvider === "local"
                ? "Heimdall detects installed local models from Ollama (/api/tags, CLI, manifests) and LM Studio on this machine."
                : "Supports Anthropic Messages API (/v1/messages) and OpenAI-compatible endpoints (OpenAI, Gemini, OpenRouter, Groq, DeepSeek, vLLM)."}
            </p>
          </div>
        </div>
      </>
    );
  }

  function renderWorkspaceSettings() {
    return (
      <>
        <div className="settings-section-header">
          <div>
            <h2>Workspace</h2>

            <p>
              Configure where Heimdall stores application
              data.
            </p>
          </div>
        </div>

        <div className="settings-group">
          <div className="settings-group-title">
            Storage
          </div>

          <div className="settings-row">
            <div className="settings-row-icon">
              <FolderOpen size={18} />
            </div>

            <div className="settings-row-content">
              <strong>Workspace location</strong>

              <span>
                Folder where generated reports (under /reports) and the
                findings.json snapshot are stored.
              </span>
            </div>

            <div className="settings-inline-controls">
              <input
                type="text"
                value={workspaceDir}
                onChange={(event) => setWorkspaceDir(event.target.value)}
                placeholder={defaultWorkspaceDir || "Default app data folder"}
                aria-label="Workspace location"
                className="settings-text-input"
                disabled={savingWorkspace}
              />
              <button
                type="button"
                className="settings-value-button"
                onClick={handlePickWorkspaceFolder}
                disabled={savingWorkspace}
              >
                Choose Folder
              </button>
              <button
                type="button"
                className="settings-value-button"
                onClick={() => handleSaveWorkspace()}
                disabled={savingWorkspace}
              >
                {savingWorkspace ? "Saving..." : "Save"}
              </button>
              {workspaceDir && (
                <button
                  type="button"
                  className="settings-value-button"
                  onClick={() => handleSaveWorkspace("")}
                  disabled={savingWorkspace}
                >
                  Reset
                </button>
              )}
              <button
                type="button"
                className="settings-value-button"
                onClick={handleOpenWorkspaceFolder}
              >
                Open
              </button>
            </div>
          </div>

          {workspaceStatus && (
            <div
              className={`settings-status-message ${
                workspaceStatus.kind === "error"
                  ? "settings-status-error"
                  : "settings-status-success"
              }`}
            >
              {workspaceStatus.message}
            </div>
          )}
        </div>

        <div className="settings-group">
          <div className="settings-group-title">
            Threat Intelligence (NVD)
          </div>

          <div className="settings-row">
            <div className="settings-row-icon">
              <KeyRound size={18} />
            </div>

            <div className="settings-row-content">
              <strong>NVD API Key</strong>

              <span>
                Used to authenticate CVE synchronization requests with the NIST NVD 2.0 API.
              </span>
            </div>

            <div className="settings-inline-controls">
              <input
                type="password"
                value={nvdApiKey}
                onChange={(event) => setNvdApiKey(event.target.value)}
                placeholder="Enter NVD API key"
                aria-label="NVD API key"
                className="settings-text-input"
                disabled={savingKey || syncingCves}
              />

              <button
                type="button"
                className="settings-value-button"
                onClick={handleSaveNvdApiKey}
                disabled={savingKey || syncingCves || !nvdApiKey.trim()}
              >
                {savingKey ? "Saving..." : "Save"}
              </button>
            </div>
          </div>

          {keyStatus && (
            <div
              className={`settings-status-message ${
                keyStatus.kind === "error"
                  ? "settings-status-error"
                  : "settings-status-success"
              }`}
            >
              {keyStatus.message}
            </div>
          )}

          <div className="settings-row">
            <div className="settings-row-icon">
              <Database size={18} />
            </div>

            <div className="settings-row-content">
              <strong>CVE Database</strong>

              <span>
                {syncingCves
                  ? "Syncing CVE records from NVD (the initial full sync may take several minutes)..."
                  : "Download or incrementally update CVEs into the local Heimdall SQLite database."}
              </span>
            </div>

            <button
              type="button"
              className="settings-sync-button"
              onClick={handleSyncCveDatabase}
              disabled={syncingCves || savingKey || !nvdApiKey.trim()}
            >
              <RefreshCw
                size={14}
                className={syncingCves ? "settings-spin" : ""}
              />
              {syncingCves ? "Syncing..." : "Sync CVE Database"}
            </button>
          </div>

          {syncStatus && (
            <div
              className={`settings-status-message ${
                syncStatus.kind === "error"
                  ? "settings-status-error"
                  : "settings-status-success"
              }`}
            >
              {syncStatus.message}
            </div>
          )}

          {syncSources.length > 0 && (
            <div style={{ padding: "12px 18px", borderTop: "1px solid #2b2925", display: "grid", gap: "6px" }}>
              {syncSources.map((src) => (
                <div
                  key={src.source}
                  style={{ display: "flex", justifyContent: "space-between", fontSize: "12px", color: "#b8b1a5" }}
                >
                  <span>
                    <strong style={{ color: "#f1ede4" }}>{src.label}</strong> ({src.row_count.toLocaleString()} rows)
                  </span>
                  <span>
                    {src.last_synced ? `Last synced: ${formatShortDate(src.last_synced)}` : "Never synced"}
                  </span>
                </div>
              ))}
            </div>
          )}
        </div>

        <div className="settings-info-box">
          <FolderOpen size={17} />

          <div>
            <strong>Workspace data</strong>

            <p>
              Generated HTML/Markdown reports are stored under{" "}
              <code>&lt;workspace&gt;/reports/</code>, and a{" "}
              <code>findings.json</code> snapshot is synced whenever a custom
              folder is set.
            </p>
          </div>
        </div>
      </>
    );
  }

  function renderAboutSettings() {
    return (
      <>
        <div className="settings-section-header">
          <div>
            <h2>About</h2>

            <p>
              Information about this Heimdall installation.
            </p>
          </div>
        </div>

        <div className="settings-about">
          <div className="settings-about-logo">
            <SettingsIcon size={25} />
          </div>

          <h3>HEIMDALL</h3>

          <span className="settings-about-tagline">
            THE SENTINEL
          </span>

          <p>
            Security assessment and intelligence platform
            designed to bring your security workflow into
            one place.
          </p>

          <div className="settings-version">
            <span>Version</span>
            <strong>0.1.0</strong>
          </div>

          <div className="settings-about-status">
            <span className="settings-status-dot" />

            <span>
              Development build
            </span>
          </div>
        </div>
      </>
    );
  }

  function renderContent() {
    switch (activeSection) {
      case "Security Tools":
        return renderSecurityToolsSettings();

      case "AI Assistant":
        return renderAISettings();

      case "Workspace":
        return renderWorkspaceSettings();

      case "About":
        return renderAboutSettings();

      case "General":
      default:
        return renderGeneralSettings();
    }
  }

  return (
    <div className="page settings-page">
      <div className="settings-header">
        <div>
          <h1>Settings</h1>

          <p>
            Configure Heimdall.
          </p>
        </div>
      </div>

      <section className="card settings-card">
        <aside className="settings-sidebar">
          <div className="settings-sidebar-title">
            <SettingsIcon size={16} />
            <span>Configuration</span>
          </div>

          <nav className="settings-navigation">
            {sections.map((section) => {
              const Icon = section.icon;
              const active =
                activeSection === section.id;

              return (
                <button
                  key={section.id}
                  type="button"
                  className={`settings-nav-item ${
                    active
                      ? "settings-nav-item-active"
                      : ""
                  }`}
                  onClick={() =>
                    setActiveSection(section.id)
                  }
                >
                  <div className="settings-nav-icon">
                    <Icon size={17} />
                  </div>

                  <div className="settings-nav-content">
                    <strong>
                      {section.label}
                    </strong>

                    <span>
                      {section.description}
                    </span>
                  </div>

                  {active && (
                    <Check
                      className="settings-nav-check"
                      size={15}
                    />
                  )}
                </button>
              );
            })}
          </nav>
        </aside>

        <main className="settings-content">
          <div className="settings-content-icon">
            <SectionIcon section={activeSection} />
          </div>

          {renderContent()}
        </main>
      </section>
    </div>
  );
}