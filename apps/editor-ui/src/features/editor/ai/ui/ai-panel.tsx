"use client";

import { MarkdownRenderer } from "@/components/ui/markdown-renderer";
import { ScrollArea } from "@/components/ui/scroll-area";
import { performUndo, performRedo } from "@/features/editor/bridge/native-history-actions";
import { MediaSearchPanel } from "@/features/media-search/components/MediaSearchPanel";
import { MediaSourcesDialog } from "@/features/media-search/components/MediaSourcesDialog";
import { Loader2, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { setFilePicker } from "../file-picker-bridge";
import { AI_SLOW_EVENT, toAgentError } from "../gateway/gateway-model";
import { useAgentChat } from "../hooks/use-agent-chat";
import { safeErrorMessage } from "../provider-registry";
import { useAgentRunState } from "../runtime/agent-run";
import {
	estimateSessionCostUsd,
	formatCost,
	formatTokens,
	useUsageStore,
} from "../runtime/usage-store";
import {
	SLASH_COMMAND_NAMES,
	type SlashCommand,
	parseSlashCommand,
} from "../slash-commands";
import { useAIStore } from "../store/ai-store";
import { describePendingAction } from "../tools/approval-describe";
import {
	executeEditorTool,
	getEditorTool,
	isToolApprovalRequired,
} from "../tools/run-tool";
import { type AIProviderId, PROVIDER_PRESETS } from "../types";
import { isAgentBusy } from "./agent-busy";
import { CheckIcon, SettingsGearIcon } from "./agent-icons";
import { AIInput } from "./ai-input";
import { AISettingsDialog } from "./ai-settings-dialog";
import { extractApprovals, toLegacyMessages } from "./message-mapper";
import { ToolApprovalCard } from "./tool-approval-card";
import { WebSearchPanel } from "./web-search-panel";

// ── Suggestions — kept as lightweight quick prompts for chat only ──────────
const QUICK_PROMPTS = [
	"Remove silence",
	"Create captions",
	"Clean up audio",
	"Organize media",
];

const TOOL_LABELS: Record<string, string> = {
	get_project_summary: "Reading project",
	get_media_assets: "Reading media",
	search_clips: "Searching clips",
	get_clip: "Reading clip",
	get_track: "Reading track",
	create_folder: "Creating folder",
	rename_folder: "Renaming folder",
	move_media_to_folder: "Organizing media",
	import_media: "Importing media",
	remove_media: "Removing media",
	add_to_timeline: "Adding clip",
	trim_clip: "Trimming clip",
	split_clip: "Splitting clip",
	move_clip: "Moving clip",
	delete_clip: "Deleting clip",
	transcribe_media: "Transcribing",
	analyze_silence: "Analyzing silence",
	remove_silence: "Removing silence",
	apply_effect: "Applying effect",
	get_available_effects: "Listing effects",
	remove_effect: "Removing effect",
	add_text: "Adding text",
	update_text: "Editing text",
	update_clip_properties: "Updating clip",
	add_marker: "Adding marker",
	remove_marker: "Removing marker",
	list_markers: "Listing markers",
	apply_transition: "Applying transition",
	update_transition: "Updating transition",
	remove_transition: "Removing transition",
	list_transitions: "Listing transitions",
	search_media: "Searching media",
	get_media_details: "Reading media details",
	preview_media: "Checking preview",
	download_and_import: "Importing media",
};

function humanTool(tool: string): string {
	return (
		TOOL_LABELS[tool] ??
		tool
			.replace(/_/g, " ")
			.replace(/^(get|set|do|run)\s+/i, "")
			.replace(/\b\w/g, (c) => c.toUpperCase())
	);
}

/**
 * Category-rendered agent error (P0-A structured AgentError contract).
 *
 * The category comes from `toAgentError` (gateway `code`, never message
 * regex), so HTTP 502/500 stay provider/network errors and are NEVER
 * treated as rate-limit. Per-provider hint text comes from
 * PROVIDER_PRESETS — no hardcoded fleet copy lives here.
 */
function isCancelledAgentError(err: unknown): boolean {
	if (!err) return false;
	try {
		return toAgentError(err).category === "cancelled";
	} catch {
		return /aborted|AbortError/i.test(safeErrorMessage(err));
	}
}

function getLastUserText(messages: unknown): string | null {
	const list =
		(messages as Array<{
			role?: string;
			parts?: Array<{ type?: string; text?: string }>;
		}>) ?? [];
	for (let i = list.length - 1; i >= 0; i--) {
		const m = list[i];
		if (m.role !== "user") continue;
		const text = (m.parts ?? [])
			.map((p) => (p.type === "text" ? (p.text ?? "") : ""))
			.join("")
			.trim();
		if (text) return text;
	}
	return null;
}

interface SlashApproval {
	id: number;
	toolName: string;
	args: Record<string, unknown>;
	description: string | null;
}

interface SlashResult {
	id: number;
	text: string;
	tone: "info" | "ok" | "warn" | "error" | "help";
}

/**
 * Render a tool payload as a short single-line summary. Deliberately shallow
 * and defensive: this is a status strip, not a data view, so it stringifies a
 * few scalars and stops. Read-only tools (`/usage`, `/context`, `/skill`) used
 * to print a bare "done." because their payload was discarded entirely.
 */
function summarizeToolResult(result: unknown): string | null {
	if (result == null) return null;
	if (typeof result === "string") return result.slice(0, 200);
	if (typeof result !== "object") return String(result).slice(0, 200);
	const record = result as Record<string, unknown>;
	const parts: string[] = [];
	for (const [key, value] of Object.entries(record)) {
		if (value == null) continue;
		if (typeof value === "string") parts.push(`${key}: ${value.slice(0, 60)}`);
		else if (typeof value === "number" || typeof value === "boolean") {
			parts.push(`${key}: ${value}`);
		}
		if (parts.length >= 4) break;
	}
	// Nothing human-readable (e.g. only nested objects) => keep the terse form.
	return parts.length ? parts.join(" · ") : null;
}

function slashResultClass(tone: SlashResult["tone"]): string {
	const base =
		"rounded-md border border-white/[0.07] px-2.5 py-1 text-[11.5px]";
	switch (tone) {
		case "ok":
			return `${base} bg-[#54E3A8]/[0.06] text-[#8ff0c4]`;
		case "warn":
			return `${base} bg-[#ffb454]/[0.06] text-[#ffd08a]`;
		case "error":
			return `${base} bg-[#ff6b61]/[0.06] text-[#ff8a80]`;
		case "help":
			return `${base} bg-white/[0.02] text-[#8B8B94]`;
		default:
			return `${base} bg-white/[0.02] text-[#8B8B94]`;
	}
}

export function AIPanel() {
	const {
		messages,
		sendMessage,
		addToolApprovalResponse,
		status,
		hasConnection,
		error,
		stop,
		stopRun,
	} = useAgentChat() as ReturnType<typeof useAgentChat> & {
		stopRun?: () => void;
	};
	const connection = useAIStore((s) => s.connection);
	const setConnection = useAIStore((s) => s.setConnection);
	const [settingsOpen, setSettingsOpen] = useState(false);
	const [mediaSourcesOpen, setMediaSourcesOpen] = useState(false);
	const bottomRef = useRef<HTMLDivElement>(null);
	const slashSeq = useRef(0);
	const [slashApprovals, setSlashApprovals] = useState<SlashApproval[]>([]);
	const [slashResults, setSlashResults] = useState<SlashResult[]>([]);

	const appendSlashResult = (
		text: string,
		tone: SlashResult["tone"] = "info",
	) => setSlashResults((r) => [...r, { id: ++slashSeq.current, text, tone }]);

	// A user-initiated stop aborts the SDK's in-flight request, and the
	// resulting AbortError can surface as an unhandled rejection from a promise
	// the SDK created internally (not from `stop()`'s own return value, which
	// is why handling that alone did not silence it). Aborting is an EXPECTED,
	// user-triggered outcome here, so swallow exactly that — and only that —
	// rather than letting it reach the dev overlay on every stop.
	useEffect(() => {
		const onRejection = (event: PromiseRejectionEvent) => {
			const reason: unknown = event.reason;
			const name =
				reason instanceof Error
					? reason.name
					: typeof reason === "object" && reason !== null && "name" in reason
						? String((reason as { name: unknown }).name)
						: "";
			const isAbort =
				name === "AbortError" ||
				/aborted without reason|signal is aborted/i.test(
					String((reason as { message?: unknown })?.message ?? reason ?? ""),
				);
			if (isAbort) event.preventDefault();
		};
		window.addEventListener("unhandledrejection", onRejection);
		return () => window.removeEventListener("unhandledrejection", onRejection);
	}, []);

	// Register a real file picker while the panel is mounted. Without this,
	// `import_media` (and therefore `/import`) had NO picker to call and failed
	// for every user with "No files selected." Resolves `[]` on cancel, which
	// the tool now reports as a cancellation rather than an error.
	useEffect(() => {
		setFilePicker((opts) => {
			if (typeof document === "undefined") return Promise.resolve([]);
			return new Promise<File[]>((resolve) => {
				const input = document.createElement("input");
				input.type = "file";
				input.multiple = true;
				if (opts.directory) {
					input.setAttribute("webkitdirectory", "");
					input.setAttribute("directory", "");
				}
				if (opts.accept) input.accept = opts.accept;
				input.style.display = "none";
				document.body.appendChild(input);
				let settled = false;
				const finish = (files: File[]) => {
					if (settled) return;
					settled = true;
					input.remove();
					resolve(files);
				};
				input.addEventListener("change", () => {
					finish(Array.from(input.files ?? []));
				});
				// No reliable cancel event exists; focus returning to the
				// window without a change event means the user dismissed it.
				window.addEventListener(
					"focus",
					() => {
						setTimeout(() => finish([]), 400);
					},
					{ once: true },
				);
				input.click();
			});
		});
		return () => setFilePicker(null);
	}, []);

	const resolveSlashApproval = (id: number, approved: boolean) => {
		const a = slashApprovals.find((x) => x.id === id);
		setSlashApprovals((list) => list.filter((x) => x.id !== id));
		if (!a) return;
		if (!approved) {
			appendSlashResult(`${humanTool(a.toolName)} cancelled.`, "warn");
			return;
		}
		executeEditorTool(a.toolName, a.args, { managed: true }).then((res) =>
			reportSlashResult(a.toolName, res),
		);
	};

	const applySlashSettings = async (
		cmd: Extract<SlashCommand, { kind: "settings" }>,
	) => {
		if (cmd.action === "provider") {
			const id = cmd.value.toLowerCase() as AIProviderId;
			const preset = PROVIDER_PRESETS[id];
			if (!preset) {
				appendSlashResult(
					`Unknown provider "${cmd.value}". Options: ${Object.keys(PROVIDER_PRESETS).join(", ")}`,
					"error",
				);
				return;
			}
			// P0-C: the Rust vault is authoritative. Never report
			// "Provider set" unless the stored credential actually
			// activates — otherwise the UI and the vault desynchronize
			// and the next agent request fails with AI_NOT_CONFIGURED.
			const res = await useAIStore.getState().activateProvider({
				id,
				label: preset.label,
				baseUrl: preset.defaultBaseUrl,
				model: preset.defaultModel ?? "",
			});
			if (res.ok) {
				appendSlashResult(`Provider set to ${preset.label}.`, "ok");
			} else {
				appendSlashResult(
					`Could not switch to ${preset.label}: ${res.error ?? "no stored credential"}. Open AI settings to add its key.`,
					"error",
				);
			}
			return;
		}
		if (!connection) {
			appendSlashResult(
				"Set a provider first, e.g. /provider opencode.",
				"error",
			);
			return;
		}
		const preset = (
			PROVIDER_PRESETS as Record<
				string,
				(typeof PROVIDER_PRESETS)[AIProviderId]
			>
		)[connection.id];
		const model = cmd.value.trim();
		if (!model) {
			// `/model` with no value used to write model:"" into the connection,
			// silently breaking every later request.
			appendSlashResult(
				"Usage: /model <model-name>. Type /model to open the searchable picker.",
				"error",
			);
			return;
		}
		if (
			preset?.supportedModels &&
			!(preset.supportedModels as readonly string[]).includes(model)
		) {
			appendSlashResult(
				`Model "${model}" isn't in ${preset.label}'s known list — setting it anyway (it may still work).`,
				"warn",
			);
		}
		setConnection({ ...connection, model, label: model });
		appendSlashResult(`Model set to ${model}.`, "ok");
	};

	const runSlash = async (cmd: SlashCommand) => {
		if (cmd.kind === "help") {
			if (cmd.reason) {
				appendSlashResult(
					cmd.suggestion ? `${cmd.reason} ${cmd.suggestion}` : cmd.reason,
					"error",
				);
				return;
			}
			appendSlashResult(
				`Slash commands: ${SLASH_COMMAND_NAMES.join(", ")}`,
				"help",
			);
			return;
		}
		if (cmd.kind === "engine") {
			// The shared history action rather than the engine store's own undo: inside the shell
			// Rust owns history and the local stack holds no entries, so undoing
			// locally was a guaranteed no-op that still printed "Undid last action."
			if (cmd.op === "undo") await performUndo();
			else await performRedo();
			appendSlashResult(
				cmd.op === "undo" ? "Undid last action." : "Redid action.",
				"ok",
			);
			return;
		}
		if (cmd.kind === "settings") {
			void applySlashSettings(cmd);
			return;
		}
		const tool = getEditorTool(cmd.name);
		if (!tool) {
			appendSlashResult(`Unknown tool: ${cmd.name}`, "error");
			return;
		}
		if (isToolApprovalRequired(cmd.name)) {
			setSlashApprovals((list) => [
				...list,
				{
					id: ++slashSeq.current,
					toolName: cmd.name,
					args: cmd.args,
					description: describePendingAction(cmd.name, cmd.args),
				},
			]);
		} else {
			executeEditorTool(cmd.name, cmd.args, { managed: true }).then((res) =>
				reportSlashResult(cmd.name, res),
			);
		}
	};

	/**
	 * One place that renders a tool outcome. Read-only tools (`/usage`,
	 * `/context`, `/skill`) used to print a bare "done." because their payload
	 * was discarded — now the actual result is shown.
	 */
	const reportSlashResult = (
		toolName: string,
		res: { ok: boolean; result?: unknown; error?: string },
	) => {
		if (!res.ok) {
			appendSlashResult(
				`${humanTool(toolName)} failed: ${res.error ?? "unknown error"}`,
				"error",
			);
			return;
		}
		const payload = summarizeToolResult(res.result);
		appendSlashResult(
			payload
				? `${humanTool(toolName)}: ${payload}`
				: `${humanTool(toolName)}: done.`,
			payload ? "info" : "ok",
		);
	};

	const handleSend = (text: string) => {
		const cmd = parseSlashCommand(text);
		if (cmd) {
			runSlash(cmd);
			return;
		}
		sendMessage({ text });
	};

	const legacy = toLegacyMessages(messages as any);
	const approvals = extractApprovals(messages as any);
	// P0-B Stop-as-primitive: the Stop button must render for ANY in-flight
	// agent state — streaming, submitted, tool-executing, awaiting-approval.
	// `status` only covers streaming/submitted; tool execution and approval
	// waits live in the AgentRun lifecycle, which is now the authority for
	// `isBusy` (see agent-busy.ts). Audit Bug 5: deriving busy from message
	// tool parts pinned the panel busy forever after Stop, because
	// `AbstractChat.stop()` aborts the fetch while `runUpdateMessageJob`
	// early-returns — a part frozen in `input-available` never resolved.
	const agentRun = useAgentRunState();
	const isBusy = isAgentBusy({ run: agentRun, status });
	// Structured AgentError: category derives from the gateway `code` via
	// toAgentError — never message regex, so 502/500 are NOT rate-limit.
	const agentError = error ? toAgentError(error) : null;
	const showError = Boolean(agentError) && !isCancelledAgentError(error);
	const rateLimited = agentError?.category === "ratelimit";
	const retryAfterSecs =
		typeof agentError?.retryAfter === "number" &&
		Number.isFinite(agentError.retryAfter)
			? agentError.retryAfter
			: null;
	const lastUserText = getLastUserText(messages as any);
	const isEmpty = legacy.length === 0;
	// Per-provider hint text comes from the preset (or connection id) only.
	const providerHint = connection
		? (PROVIDER_PRESETS[connection.id]?.hint ?? null)
		: null;

	// Live usage HUD (tokens + cost when pricing is known).
	const usage = useUsageStore((s) => s.session);
	const usageBump = useUsageStore((s) => s.bump);
	const usageCost = estimateSessionCostUsd(connection?.model ?? null, usage);

	// Rate-limit countdown uses the REAL retry_after_secs from the gateway.
	// No gateway value => no cooldown; [Retry now] stays available.
	const [cooldownUntil, setCooldownUntil] = useState<number | null>(null);
	const [, setCooldownTick] = useState(0);
	useEffect(() => {
		if (rateLimited && retryAfterSecs != null && retryAfterSecs > 0) {
			setCooldownUntil(Date.now() + Math.round(retryAfterSecs * 1000));
		} else {
			setCooldownUntil(null);
		}
	}, [rateLimited, retryAfterSecs, error]);
	useEffect(() => {
		if (!cooldownUntil) return;
		if (Date.now() >= cooldownUntil) {
			setCooldownUntil(null);
			return;
		}
		const t = setInterval(() => {
			if (Date.now() >= cooldownUntil) {
				setCooldownUntil(null);
				clearInterval(t);
			} else setCooldownTick((x) => x + 1);
		}, 1000);
		return () => clearInterval(t);
	}, [cooldownUntil]);
	const cooldownRemaining = cooldownUntil
		? Math.max(0, Math.ceil((cooldownUntil - Date.now()) / 1000))
		: 0;
	const isCoolingDown = cooldownRemaining > 0;

	// Slow-provider feedback: how long the current run has been busy (shown
	// after 5s so fast answers stay clean) + the gateway's first-token slow
	// signal. Turns "Thinking… forever" into an actionable state.
	const [busySince, setBusySince] = useState<number | null>(null);
	const [providerSlow, setProviderSlow] = useState(false);
	const [, setSlowTick] = useState(0);
	const wasBusy = useRef(false);
	useEffect(() => {
		if (isBusy && !wasBusy.current) {
			wasBusy.current = true;
			setBusySince(Date.now());
			setProviderSlow(false);
		} else if (!isBusy && wasBusy.current) {
			wasBusy.current = false;
			setBusySince(null);
			setProviderSlow(false);
		}
	}, [isBusy]);
	useEffect(() => {
		if (!isBusy) return;
		const t = setInterval(() => setSlowTick((x) => x + 1), 1000);
		return () => clearInterval(t);
	}, [isBusy]);
	useEffect(() => {
		const onSlow = () => setProviderSlow(true);
		window.addEventListener(AI_SLOW_EVENT, onSlow);
		return () => window.removeEventListener(AI_SLOW_EVENT, onSlow);
	}, []);
	const busyElapsed =
		busySince != null && isBusy
			? Math.max(0, Math.floor((Date.now() - busySince) / 1000))
			: 0;
	const showElapsed = busyElapsed > 5;

	useEffect(() => {
		bottomRef.current?.scrollIntoView({ behavior: "smooth", block: "end" });
	}, [legacy.length, isBusy]);

	return (
		<div className="flex h-full w-full flex-col overflow-hidden rounded-[16px] border border-white/[0.06] bg-[#0D0D11] text-[#E7E7EA]">
			{/* ── Header: clean, never overlaps — dot-only status prevents text collision ─ */}
			<div
				className="flex h-12 min-h-[48px] shrink-0 items-center gap-2 border-b border-white/[0.06] px-3"
				style={{ flexShrink: 0 }}
			>
				<div className="flex min-w-0 flex-1 items-center gap-2.5">
					<div className="min-w-0 flex-1">
						<div className="truncate text-[13px] font-semibold leading-none tracking-tight text-[#F4F2FA]">
							Agent X
						</div>
						<div className="truncate text-[11px] leading-none text-[#A5A1B5]">
							AI editing assistant
						</div>
					</div>
				</div>
				<div className="flex shrink-0 items-center gap-2">
					{/* status dot only — no text to avoid overlap on narrow panels; tooltip conveys state */}
					<span
						title={hasConnection ? "Connected" : "Not connected"}
						className={`h-2 w-2 shrink-0 rounded-full ${hasConnection ? "bg-[#22C55E] shadow-[0_0_6px_rgba(34,197,94,0.45)]" : "bg-white/25"}`}
						aria-label={hasConnection ? "Connected" : "Not connected"}
					/>
					<button
						type="button"
						onClick={() => setMediaSourcesOpen(true)}
						className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-white/[0.07] bg-[#1A1A22] text-[#A5A1B5] transition-colors hover:bg-[#23232E] hover:text-[#F4F2FA] hover:border-white/[0.12] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#A78BFA]/30"
						title="Media Sources (Pexels BYOK)"
						aria-label="Media Sources"
					>
						<span className="text-[10px] font-bold">◉</span>
					</button>
					<button
						type="button"
						onClick={() => setSettingsOpen(true)}
						className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-white/[0.07] bg-[#1A1A22] text-[#A5A1B5] transition-colors hover:bg-[#23232E] hover:text-[#F4F2FA] hover:border-white/[0.12] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#A78BFA]/30"
						title="AI provider settings"
						aria-label="AI provider settings"
					>
						<SettingsGearIcon size={13} />
					</button>
				</div>
			</div>

			{hasConnection && (
				<div
					className="flex h-5 shrink-0 items-center gap-3 border-b border-white/[0.04] bg-white/[0.015] px-3 text-[10px] text-[#6E6A79]"
					style={{ flexShrink: 0 }}
				>
					<span
						className="truncate"
						title={`Model: ${connection?.model ?? "—"}`}
					>
						{connection?.model ?? "—"}
					</span>
					<span
						className="shrink-0"
						title={`Session tokens: ${usage.inputTokens} in / ${usage.outputTokens} out`}
					>
						{formatTokens(usage.inputTokens)}→{formatTokens(usage.outputTokens)}{" "}
						tok
					</span>
					<span
						className="shrink-0"
						title={
							usageCost != null
								? `Estimated session cost: $${usageCost.toFixed(4)}`
								: "Model pricing unknown — token totals only"
						}
					>
						{formatCost(usageCost)}
					</span>
					<span className="ml-auto shrink-0" title="Steps this session">
						{usage.steps} steps
					</span>
				</div>
			)}

			{hasConnection && isBusy && (
				<div
					className="flex h-6 shrink-0 items-center gap-1.5 border-b border-white/[0.06] bg-white/[0.02] px-3"
					style={{ flexShrink: 0 }}
				>
					<span className="h-1.5 w-1.5 shrink-0 animate-pulse rounded-full bg-[#B9A3FF]" />
					<span className="text-[11px] text-[#A5A1B5]">
						Working…{showElapsed ? ` ${busyElapsed}s` : ""}
						{providerSlow && (
							<span className="text-[#ffd08a]">
								{" "}
								· provider slow — free tier may be queued
							</span>
						)}
					</span>
					{providerSlow ? (
						<button
							type="button"
							onClick={() => setSettingsOpen(true)}
							className="ml-auto shrink-0 rounded-md border border-white/10 bg-white/[0.04] px-2 py-0.5 text-[11px] text-[#E7E7EA] hover:bg-[#222225]"
						>
							Change model
						</button>
					) : (
						<span className="ml-auto truncate text-[11px] text-[#6E6A79]">
							{connection?.label ?? ""}
						</span>
					)}
				</div>
			)}

			{showError && agentError && (
				<div
					className={
						agentError.category === "auth"
							? "shrink-0 border-b border-amber-500/20 bg-amber-500/[0.06] px-3 py-2 text-[11px] leading-relaxed text-[#ffd08a]"
							: "shrink-0 border-b border-[#ff6b61]/20 bg-[#ff6b61]/[0.06] px-3 py-2 text-[11px] leading-relaxed text-[#ff8a80]"
					}
					style={{ flexShrink: 0 }}
				>
					{agentError.category === "auth" && (
						<div>
							<div className="font-medium">
								Authentication failed — check your API key.
							</div>
							<div className="mt-0.5 text-[11px] opacity-90">
								{safeErrorMessage(agentError.message)}
							</div>
							<div className="mt-2 flex gap-2">
								<button
									type="button"
									onClick={() => setSettingsOpen(true)}
									className="rounded-md border border-white/10 bg-white/[0.04] px-2 py-0.5 text-[11px] text-[#E7E7EA] hover:bg-[#222225]"
								>
									Open AI settings
								</button>
							</div>
						</div>
					)}
					{agentError.category === "ratelimit" && (
						<div>
							<div className="font-medium">
								Rate limited
								{isCoolingDown
									? ` — retry in ${cooldownRemaining}s`
									: retryAfterSecs != null && retryAfterSecs > 0
										? ` — retry in ${Math.round(retryAfterSecs)}s`
										: ""}
								.
							</div>
							<div className="mt-0.5 text-[11px] opacity-90">
								{safeErrorMessage(agentError.message)}
							</div>
							{providerHint && (
								<div className="mt-0.5 text-[10.5px] opacity-75">
									{providerHint}
								</div>
							)}
							<div className="mt-2 flex gap-2">
								<button
									type="button"
									disabled={!lastUserText || isBusy}
									onClick={() =>
										lastUserText && sendMessage({ text: lastUserText })
									}
									className="rounded-md border border-white/10 bg-white/[0.04] px-2 py-0.5 text-[11px] text-[#E7E7EA] hover:bg-[#222225] disabled:opacity-40"
								>
									Retry now
								</button>
								<button
									type="button"
									onClick={() => setSettingsOpen(true)}
									className="rounded-md border border-white/10 bg-white/[0.04] px-2 py-0.5 text-[11px] text-[#E7E7EA] hover:bg-[#222225]"
								>
									Change model
								</button>
							</div>
						</div>
					)}
					{agentError.category === "model" && (
						<div>
							<div className="font-medium">
								Model unavailable — pick another model.
							</div>
							<div className="mt-0.5 text-[11px] opacity-90">
								{safeErrorMessage(agentError.message)}
							</div>
							{providerHint && (
								<div className="mt-0.5 text-[10.5px] opacity-75">
									{providerHint}
								</div>
							)}
							<div className="mt-2 flex gap-2">
								<button
									type="button"
									onClick={() => setSettingsOpen(true)}
									className="rounded-md border border-white/10 bg-white/[0.04] px-2 py-0.5 text-[11px] text-[#E7E7EA] hover:bg-[#222225]"
								>
									Change model
								</button>
							</div>
						</div>
					)}
					{agentError.category === "network" && (
						<div>
							<div className="font-medium">Connection issue.</div>
							<div className="mt-0.5 text-[11px] opacity-90">
								{safeErrorMessage(agentError.message)}
							</div>
							<div className="mt-2 flex gap-2">
								<button
									type="button"
									disabled={!lastUserText || isBusy}
									onClick={() =>
										lastUserText && sendMessage({ text: lastUserText })
									}
									className="rounded-md border border-white/10 bg-white/[0.04] px-2 py-0.5 text-[11px] text-[#E7E7EA] hover:bg-[#222225] disabled:opacity-40"
								>
									Try again
								</button>
							</div>
						</div>
					)}
					{(agentError.category === "provider" ||
						agentError.category === "configuration" ||
						agentError.category === "empty") && (
						<div>
							<div className="text-[11px] leading-relaxed">
								{safeErrorMessage(agentError.message)}
							</div>
							{agentError.retryable && (
								<div className="mt-2 flex gap-2">
									<button
										type="button"
										disabled={!lastUserText || isBusy}
										onClick={() =>
											lastUserText && sendMessage({ text: lastUserText })
										}
										className="rounded-md border border-white/10 bg-white/[0.04] px-2 py-0.5 text-[11px] text-[#E7E7EA] hover:bg-[#222225] disabled:opacity-40"
									>
										Try again
									</button>
								</div>
							)}
						</div>
					)}
				</div>
			)}

			{/* Slim provider banner — thin */}
			{!hasConnection && (
				<div className="shrink-0 px-3 pt-2" style={{ flexShrink: 0 }}>
					<div className="flex items-center gap-2 rounded-md border border-white/[0.05] bg-[#121218] px-2.5 py-1.5">
						<div className="min-w-0 flex-1">
							<div className="truncate text-[11.5px] font-medium leading-tight text-[#F4F2FA]">
								Connect an AI provider to chat
							</div>
							<div className="truncate text-[11px] leading-tight text-[#A5A1B5]">
								OpenAI · OpenRouter · Custom
							</div>
						</div>
						<button
							type="button"
							onClick={() => setSettingsOpen(true)}
							className="shrink-0 rounded-md bg-[#A78BFA] px-2.5 py-1 text-[11px] font-semibold text-[#0D0D11] hover:bg-[#D1B8FF]"
						>
							Configure
						</button>
					</div>
				</div>
			)}

			<ScrollArea className="min-h-0 flex-1">
				{isEmpty ? (
					<CleanEmpty
						onPick={(t) => sendMessage({ text: t })}
						hasConnection={hasConnection}
						onConfigure={() => setSettingsOpen(true)}
					/>
				) : (
					<div className="px-3 py-3">
						<div className="space-y-3">
							{legacy.map((m) =>
								m.role === "user" ? (
									<UserBlock key={m.id} text={m.content} />
								) : (
									<AssistantBlock key={m.id} parts={m.parts as any} />
								),
							)}
							{isBusy && (
								<div className="flex items-center gap-2 text-[11px] text-[#6E6A79]">
									<Loader2 className="h-3 w-3 animate-spin text-[#A78BFA]" />
									Thinking…{showElapsed ? ` ${busyElapsed}s` : ""}
								</div>
							)}
							<div ref={bottomRef} />
						</div>
					</div>
				)}
			</ScrollArea>

			{approvals.length > 0 && (
				<div
					className="shrink-0 border-t border-white/[0.06] bg-[#0D0D11] px-3 py-2.5"
					style={{ flexShrink: 0 }}
				>
					{approvals.map((a) => (
						<ToolApprovalCard
							key={a.toolCallId}
							toolName={a.toolName}
							args={a.args}
							description={describePendingAction(a.toolName, a.args)}
							onApprove={() =>
								addToolApprovalResponse({ id: a.approvalId, approved: true })
							}
							onDeny={() =>
								addToolApprovalResponse({ id: a.approvalId, approved: false })
							}
						/>
					))}
				</div>
			)}

			{slashApprovals.length > 0 && (
				<div
					className="shrink-0 border-t border-white/[0.06] bg-[#0D0D11] px-3 py-2.5"
					style={{ flexShrink: 0 }}
				>
					{slashApprovals.map((a) => (
						<ToolApprovalCard
							key={a.id}
							toolName={a.toolName}
							args={a.args}
							description={a.description}
							onApprove={() => resolveSlashApproval(a.id, true)}
							onDeny={() => resolveSlashApproval(a.id, false)}
						/>
					))}
				</div>
			)}

			{slashResults.length > 0 && (
				<div
					className="shrink-0 border-t border-white/[0.06] bg-[#0D0D11] px-3 py-2"
					style={{ flexShrink: 0 }}
				>
					<div className="space-y-1">
						{slashResults.map((r) => (
							<div key={r.id} className={slashResultClass(r.tone)}>
								{r.text}
							</div>
						))}
					</div>
				</div>
			)}

			{/* Chat-only composer — thin */}
			<div
				className="shrink-0 border-t border-white/[0.06] bg-[#0D0D11] px-3 pb-2 pt-2"
				style={{ flexShrink: 0 }}
			>
				<AIInput
					disabled={!hasConnection}
					isBusy={isBusy}
					onSend={handleSend}
					onStop={() => {
						// P0-B: Stop is the run lifecycle primitive — abort the
						// SDK request AND cancel the AgentRun (prepareStep,
						// vision drain, and auto-resume all observe it).
						// `stop()` returns the SDK's abort promise. It rejects with
						// AbortError on a user-initiated stop, which is EXPECTED —
						// calling it without handling the rejection produced a
						// stream of "signal is aborted without reason" console
						// errors. The UI already treats this as "Stopped".
						try {
							const fn = stopRun ?? stop;
							const result = (fn as unknown as () => unknown)?.();
							if (
								result &&
								typeof (result as Promise<void>)?.catch === "function"
							) {
								void (result as Promise<void>).catch(() => undefined);
							}
						} catch {
							// A synchronous throw from stop is equally expected.
						}
					}}
					connection={
						connection ? { id: connection.id, model: connection.model } : null
					}
					onModelChange={(model) => {
						if (connection)
							setConnection({ ...connection, model, label: model });
					}}
					onManageModels={() => setSettingsOpen(true)}
				/>
			</div>

			<AISettingsDialog open={settingsOpen} onOpenChange={setSettingsOpen} />
			<MediaSourcesDialog
				open={mediaSourcesOpen}
				onOpenChange={setMediaSourcesOpen}
			/>
		</div>
	);
}

// ── Clean empty — centered, no tall cards, no dashed context box ──────────

function CleanEmpty({
	hasConnection,
	onPick,
	onConfigure,
}: {
	hasConnection: boolean;
	onPick: (t: string) => void;
	onConfigure: () => void;
}) {
	return (
		<div className="flex flex-1 flex-col items-center justify-center px-4 py-10 text-center">
			<div className="mt-3 text-[13px] font-semibold tracking-tight text-[#F4F2FA]">
				How can I help you edit?
			</div>
			<div className="mt-1 max-w-[220px] text-[11px] leading-relaxed text-[#A5A1B5]">
				Ask Agent X to trim, caption, or organize your timeline.
			</div>
			<div className="mt-4 flex flex-wrap justify-center gap-1.5">
				{QUICK_PROMPTS.map((label) => (
					<button
						key={label}
						type="button"
						onClick={() => (hasConnection ? onPick(label) : onConfigure())}
						className="rounded-full border border-white/[0.07] bg-white/[0.03] px-3 py-1 text-[11px] font-medium leading-none text-[#A5A1B5] transition-colors hover:border-white/[0.12] hover:bg-white/[0.06] hover:text-[#F4F2FA]"
					>
						{label}
					</button>
				))}
			</div>
			{!hasConnection && (
				<div className="mt-3 text-[11px] text-[#6E6A79]">
					Configure a provider to start chatting
				</div>
			)}
		</div>
	);
}

function UserBlock({ text }: { text: string }) {
	return (
		<div>
			<div className="mb-1 text-[10px] font-medium uppercase tracking-[0.08em] text-[#6E6A79]">
				You
			</div>
			<div className="whitespace-pre-wrap text-[12.5px] leading-relaxed text-[#F4F2FA]">
				{text}
			</div>
		</div>
	);
}

function AssistantBlock({ parts }: { parts: any[] }) {
	if (!parts || parts.length === 0) return null;
	const toolRows = parts.filter((p) => p.type === "tool-invocation");
	const mediaRows = toolRows.filter(
		(p: any) => p.toolInvocation?.toolName === "search_media",
	);
	const webRows = toolRows.filter(
		(p: any) => p.toolInvocation?.toolName === "web_search",
	);
	const otherRows = toolRows.filter(
		(p: any) =>
			p.toolInvocation?.toolName !== "search_media" &&
			p.toolInvocation?.toolName !== "web_search",
	);
	return (
		<div className="space-y-3">
			{parts.map((p, i) => {
				if (p.type === "text" && p.text?.trim()) {
					return (
						<div key={i}>
							<div className="mb-1 text-[10px] font-medium uppercase tracking-[0.08em] text-[#A5A1B5]">
								Agent X
							</div>
							<div className="text-[12.5px] leading-relaxed text-[#D7D7DD]">
								<MarkdownRenderer>{p.text}</MarkdownRenderer>
							</div>
						</div>
					);
				}
				if (p.type === "reasoning" && p.reasoning?.trim()) {
					// Collapsed by default and length-capped: thinking is a
					// progress signal, not content. Full text stays in the part
					// for expand-on-demand.
					const capped =
						p.reasoning.length > 2000
							? `${p.reasoning.slice(0, 2000)}… (truncated, ${p.reasoning.length - 2000} more chars hidden)`
							: p.reasoning;
					return (
						<details
							key={i}
							className="rounded-lg border border-white/[0.07] bg-white/[0.02] px-2.5 py-1.5"
						>
							<summary className="cursor-pointer text-[11px] text-[#6E6A79]">
								Reasoning
							</summary>
							<div className="mt-1 whitespace-pre-wrap text-[11px] text-[#A5A1B5]">
								{capped}
							</div>
						</details>
					);
				}
				if (p.type === "tool-invocation") {
					const inv = (p as any).toolInvocation;
					if (inv?.toolName === "search_media") {
						if (mediaRows[0] !== p) return null;
						return (
							<div key={i} className="space-y-2">
								{mediaRows.map((r: any, j: number) => {
									const tid: string =
										r.toolInvocation?.toolCallId ?? `media-${j}`;
									return <MediaSearchPanel key={tid} runId={tid} />;
								})}
							</div>
						);
					}
					if (inv?.toolName === "web_search") {
						return (
							<div key={i} className="space-y-2">
								<WebSearchPanel invocation={inv} />
							</div>
						);
					}
					if (otherRows[0] !== p) return null;
					return (
						<div key={i} className="space-y-0.5">
							{otherRows.map((t: any, j: number) => (
								<ToolActivity key={j} invocation={t.toolInvocation} />
							))}
						</div>
					);
				}
				return null;
			})}
		</div>
	);
}

function ToolActivity({ invocation }: { invocation: any }) {
	const name = humanTool(invocation?.toolName ?? "");
	const done = invocation?.state === "result";
	const cancelled = done && invocation?.result?.__cancelled;
	return (
		<div className="flex items-center gap-2 py-0.5 text-[11.5px]">
			{cancelled ? (
				<>
					<X className="h-3 w-3 flex-none text-[#ff8a80]" strokeWidth={2} aria-hidden />
					<span className="text-[#A5A1B5] line-through">{name}</span>
				</>
			) : done ? (
				<>
					<CheckIcon size={13} className="shrink-0 text-[#54E3A8]/80" />
					<span className="text-[#A5A1B5]">{name}</span>
				</>
			) : (
				<>
					<span className="h-1.5 w-1.5 shrink-0 animate-pulse rounded-full bg-[#A78BFA]" />
					<span className="text-[#D8D6E0]">{name}</span>
					<Loader2 className="ml-auto h-3 w-3 animate-spin text-[#6E6A79]" />
				</>
			)}
		</div>
	);
}
