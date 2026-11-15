"use client";

import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { ChevronDown } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { gatewayDiscover } from "../gateway/gateway-client";
import {
	type AgentProbeResult,
	probeAgentPath,
	probeTransportParity,
} from "../provider-registry";
import { useAIStore } from "../store/ai-store";
import {
	type AIProviderId,
	PROVIDER_LIST,
	PROVIDER_PRESETS,
	coerceConnectionToPreset,
} from "../types";
import { reconcileModelSelection } from "./model-selection";

interface AISettingsDialogProps {
	open: boolean;
	onOpenChange: (open: boolean) => void;
}

/**
 * Phase 4: the API key field is WRITE-ONLY. The typed key is submitted
 * straight to the Rust vault (`gatewayConfigure`) and the field is cleared
 * immediately â€” the UI never reads the credential back, and the store never
 * holds it. What the UI knows: provider, model, connected, persisted.
 */
export function AISettingsDialog({
	open,
	onOpenChange,
}: AISettingsDialogProps) {
	const connection = useAIStore((s) => s.connection);
	const gateway = useAIStore((s) => s.gateway);
	const vaultBusy = useAIStore((s) => s.vaultBusy);

	const [providerId, setProviderId] = useState<AIProviderId>("opencode");
	const [baseUrl, setBaseUrl] = useState("");
	const [apiKey, setApiKey] = useState("");
	const [remember, setRemember] = useState(false);
	const [changingKey, setChangingKey] = useState(false);
	const [model, setModel] = useState("");
	const [modelOptions, setModelOptions] = useState<string[]>([]);
	const [modelQuery, setModelQuery] = useState("");
	// Combobox state: the list starts collapsed when a model is already saved
	// (a 460-item wall is what made the dialog feel broken) and expands after
	// Discover returns results or when the user opens it explicitly.
	const [modelListOpen, setModelListOpen] = useState(false);
	const searchInputRef = useRef<HTMLInputElement>(null);
	const modelListRef = useRef<HTMLDivElement>(null);
	// Keyboard highlight for the model list (mirrors the composer picker's
	// capture-phase pattern: arrows move, Enter confirms highlighted).
	const [modelActiveIndex, setModelActiveIndex] = useState(0);
	const [testing, setTesting] = useState(false);
	const [probing, setProbing] = useState(false);
	const [probeResult, setProbeResult] = useState<AgentProbeResult | null>(null);
	const [discovering, setDiscovering] = useState(false);

	const preset = PROVIDER_PRESETS[providerId];
	const isCustom = providerId === "custom";
	const vaultConnected = Boolean(gateway?.connected);
	// Layer 1: preset providers own a FIXED endpoint â€” the UI never lets the
	// user construct a (providerId, baseUrl) tuple. Only `custom` is editable.
	// Deriving (not trusting) the state field makes a poisoned pair
	// structurally impossible to transmit, even from stale state.
	const effectiveBaseUrl = isCustom ? baseUrl : preset.defaultBaseUrl;

	const filteredModelOptions = useMemo(() => {
		const q = modelQuery.trim().toLowerCase();
		if (!q) return modelOptions;
		return modelOptions.filter((m) => m.toLowerCase().includes(q));
	}, [modelOptions, modelQuery]);

	// A probe belongs to the provider that produced it. Switching providers
	// without clearing it leaves a stale "Agent path ready" lying on screen.
	useEffect(() => {
		setProbeResult(null);
	}, [providerId]);

	// The keyboard highlight can point past the end of a filtered list —
	// clamp it so Enter always confirms an item the user can see.
	useEffect(() => {
		setModelActiveIndex((i) =>
			Math.min(i, Math.max(0, filteredModelOptions.length - 1))
		);
	}, [filteredModelOptions.length]);

	// Sync local form from the stored (keyless) connection when the dialog opens.
	// Self-heal: a stale/mismatched stored endpoint (e.g. OpenCode id with an
	// OpenRouter URL from an older build) is repaired to the preset canonical
	// endpoint BEFORE any LLM request, with a visible warning â€” never a silent
	// desync, never a hard block the user must decode.
	useEffect(() => {
		if (!open) return;
		const cfg = connection;
		const id = (cfg?.id ?? "opencode") as AIProviderId;
		setProviderId(id);
		const p = PROVIDER_PRESETS[id];
		if (cfg) {
			const coerced = coerceConnectionToPreset(cfg);
			if (coerced?.repaired) {
				setBaseUrl(coerced.connection.baseUrl);
				// Persist the repair so the stale pair cannot resurface.
				useAIStore.getState().setConnection(coerced.connection);
				toast.warning(
					`Stale endpoint reset: ${p.label} now uses ${coerced.connection.baseUrl}.`,
				);
			} else {
				setBaseUrl(cfg.baseUrl ?? p.defaultBaseUrl);
			}
		} else {
			setBaseUrl(p.defaultBaseUrl);
		}
		setApiKey("");
		setChangingKey(false);
		setModel(cfg?.model ?? p.defaultModel ?? "");
		setModelOptions([]);
		setModelQuery("");
		// Start collapsed when a model is already saved; the user expands to
		// change it. Discover auto-expands when results land (see below).
		setModelListOpen(!cfg?.model);
		// Discover with the repaired/canonical endpoint, never the stale one.
		const discoverBase =
			id === "custom" ? (cfg?.baseUrl ?? p.defaultBaseUrl) : p.defaultBaseUrl;
		void useAIStore
			.getState()
			.refreshGateway()
			.then(() => {
				const status = useAIStore.getState().gateway;
				setRemember(Boolean(status?.persisted));
				// Auto-populate the model list when the vault already holds a
				// credential â€” no key needed in JS for this anymore.
				if (status?.connected && p.supportsModelDiscovery) {
					void discoverModels({
						baseOverride: discoverBase,
					});
				}
			});
		// eslint-disable-next-line react-hooks/exhaustive-deps
	}, [open]);

	const onProviderChange = (id: AIProviderId) => {
		setProviderId(id);
		const p = PROVIDER_PRESETS[id];
		setBaseUrl(p.defaultBaseUrl);
		setApiKey("");
		setChangingKey(false);
		setModel(p.defaultModel ?? "");
		setModelOptions([]);
		setModelQuery("");
		setModelListOpen(false);
	};

	// When the list expands: focus search, scroll the current selection in.
	useEffect(() => {
		if (!open || !modelListOpen) return;
		searchInputRef.current?.focus();
		setModelActiveIndex(0);
		modelListRef.current
			?.querySelector('[data-current="true"]')
			?.scrollIntoView({ block: "nearest" });
	}, [open, modelListOpen]);

	// Keep the highlight in range as the filter changes; follow it on arrows.
	useEffect(() => {
		setModelActiveIndex(0);
	}, [modelQuery, modelOptions]);
	useEffect(() => {
		if (!modelListOpen) return;
		modelListRef.current
			?.querySelector(`[data-opt-index="${modelActiveIndex}"]`)
			?.scrollIntoView({ block: "nearest" });
	}, [modelActiveIndex, modelListOpen]);

	/** Confirm a model choice and collapse the list (persist still needs Save). */
	const confirmModel = (value: string) => {
		if (value) setModel(value);
		setModelQuery("");
		setModelListOpen(false);
	};

	/**
	 * Ensure the vault holds a credential, submitting the typed key if present.
	 *
	 * Two things this deliberately does NOT do:
	 * 1. It never runs from the key field's `onBlur`. Blur fires on
	 *    mousedown of the "Remember" checkbox, i.e. BEFORE its onChange â€” so a
	 *    blur-driven submit always used the pre-tick `remember` value, wrote
	 *    the key session-only, cleared the field, and made the later Save a
	 *    no-op. That was the "key vanishes on every restart" bug.
	 * 2. It never clears `apiKey` on a *test/discover* run, so an explicit Save
	 *    can still commit the key with the intended `persist` value.
	 */
	async function ensureVaultKey(): Promise<boolean> {
		if (!apiKey) return vaultConnected;
		const res = await useAIStore.getState().submitKey({
			id: providerId,
			label: preset.label,
			baseUrl: effectiveBaseUrl,
			model,
			apiKey,
			persist: remember,
		});
		if (!res.ok) {
			toast.error(`Could not save key: ${res.error ?? "vault unavailable."}`);
			return false;
		}
		return true;
	}

	async function discoverModels(opts?: { baseOverride?: string }) {
		// Presets always discover against their canonical endpoint; only
		// `custom` honors a free-form override.
		const base = isCustom
			? (opts?.baseOverride ?? baseUrl)
			: preset.defaultBaseUrl;
		if (!base) return;
		if (!(await ensureVaultKey())) return;
		setDiscovering(true);
		try {
			const models = await gatewayDiscover(providerId, base);
			if (!models) {
				toast.error(
					"Model discovery failed: native AI gateway is unavailable.",
				);
				return;
			}

			// Show ALL models returned by the provider; allowlist only controls ordering.
			const allow = preset.supportedModels;
			let ordered: string[];
			if (allow && models.length) {
				const allowSet = new Set(allow);
				const inAllow = models.filter((id) => allowSet.has(id));
				const notInAllow = models.filter((id) => !allowSet.has(id));
				const orderedAllow = allow.filter((id) => inAllow.includes(id));
				ordered = [...orderedAllow, ...notInAllow.sort()];
				if (notInAllow.length) {
					toast.info(
						`Found ${notInAllow.length} new model(s) not yet in the curated list â€” they are shown after the allowlisted ones.`,
					);
				}
			} else {
				ordered = [...models].sort();
			}

			// Discovery informs the picker; it never overwrites a model the
			// user already chose (audit Bug 3 â€” see model-selection.ts).
			const picked = reconcileModelSelection({
				discovered: ordered,
				current: model,
				defaultModel: preset.defaultModel,
			});
			setModelOptions(picked.options);
			if (picked.model !== model) setModel(picked.model);
			if (ordered.length) {
				// Fresh results: expand the picker so the user sees them.
				setModelListOpen(true);
				if (ordered.length > 1)
					toast.success(`Found ${ordered.length} supported models.`);
				if (picked.keptUnknown) toast.info(`${picked.reason}.`);
			} else {
				toast.info("No models listed â€” enter the model name manually.");
			}
		} catch (e) {
			// A vault rejection (e.g. AI_NOT_CONFIGURED after the session
			// lapsed) must become a toast, never an unhandled runtime error.
			// This path runs on dialog open (auto-discover), so it cannot throw.
			const msg = (e instanceof Error ? e.message : String(e)).slice(0, 200);
			if (/AI_NOT_CONFIGURED|AI_PROVIDER_CREDENTIAL_REQUIRED/.test(msg)) {
				toast.error(
					`No key in the vault for ${preset.label} â€” paste it to continue.`,
				);
				void useAIStore.getState().refreshGateway();
			} else {
				toast.error(`Model discovery failed: ${msg || "unknown error"}.`);
			}
		} finally {
			setDiscovering(false);
		}
	}

	const onTest = async () => {
		if (!(await ensureVaultKey())) return;
		setTesting(true);
		try {
			// Step 1 of the acceptance sequence: minimal transport parity
			// (no tools, "Say OK"). Proves the provider answers before the
			// agent harness (planner + tools) is even involved.
			const res = await probeTransportParity({
				id: providerId,
				label: preset.label,
				baseUrl: effectiveBaseUrl,
				model,
			});
			if (!res) {
				toast.error("Connection failed: native AI gateway is unavailable.");
				return;
			}
			if (res.rateLimited) {
				// Real gateway error_message with code/status/retry subtitle â€”
				// never generic copy when the provider sent something real.
				const msg =
					res.error ?? "Connected, but this model is currently rate-limited.";
				toast.warning(
					msg,
					res.detail ? { description: res.detail } : undefined,
				);
			} else if (res.ok) {
				toast.success(
					"Transport parity OK â€” the provider answers without tools.",
				);
			} else {
				toast.error(
					res.error ?? "Connection failed.",
					res.detail ? { description: res.detail } : undefined,
				);
			}
		} catch (e) {
			toast.error(e instanceof Error ? e.message : "Connection failed.");
		} finally {
			setTesting(false);
		}
	};

	const onProbe = async () => {
		if (!(await ensureVaultKey())) return;
		setProbing(true);
		setProbeResult(null);
		try {
			const res = await probeAgentPath({
				id: providerId,
				label: preset.label,
				baseUrl: effectiveBaseUrl,
				model,
			});
			setProbeResult(res);
			if (res.ok) {
				toast.success(
					`Agent path ready â€” tool loop verified (${res.latencyMs ?? 0}ms).`,
				);
			} else if (res.rateLimited) {
				toast.warning(
					res.error ?? "Agent path rate-limited.",
					res.detail ? { description: res.detail } : undefined,
				);
			} else {
				toast.error(
					res.error ?? "Agent path check failed.",
					res.detail ? { description: res.detail } : undefined,
				);
			}
		} catch (e) {
			toast.error(e instanceof Error ? e.message : "Agent path check failed.");
		} finally {
			setProbing(false);
		}
	};

	const onSave = async () => {
		if (!effectiveBaseUrl) {
			toast.error("Base URL is required.");
			return;
		}
		if (!model) {
			toast.error("A model name is required.");
			return;
		}
		if (preset.requiresApiKey && !apiKey && !vaultConnected) {
			toast.error(`An API key is required for ${preset.label}.`);
			return;
		}
		if (apiKey) {
			const res = await useAIStore.getState().submitKey({
				id: providerId,
				label: preset.label,
				baseUrl: effectiveBaseUrl,
				model,
				apiKey,
				persist: remember,
			});
			setApiKey("");
			if (!res.ok) {
				toast.error(`Could not save key: ${res.error ?? "vault unavailable."}`);
				return;
			}
		} else if (remember && vaultConnected && !gateway?.persisted) {
			// Promote the EXISTING session credential to the OS vault without
			// retyping the key. Rust re-uses the in-memory secret (an empty
			// `api_key` + `persist` means "promote"), so the secret still never
			// travels to JS. Without this there was no way to turn on
			// "Remember on this PC" after the key had already been entered.
			const res = await useAIStore.getState().submitKey({
				id: providerId,
				label: preset.label,
				baseUrl: effectiveBaseUrl,
				model,
				apiKey: "",
				persist: true,
			});
			if (!res.ok) {
				toast.error(
					`Could not save the key to this PC: ${res.error ?? "vault unavailable."}`,
				);
				return;
			}
		} else {
			// No new key typed and nothing to promote: the provider/model may
			// still have CHANGED, so activate the stored credential instead of
			// recording a keyless descriptor (P0-C). If the vault has no key
			// for this provider the connection is left untouched and the user
			// is told to enter one â€” never a silent desync.
			const res = await useAIStore.getState().activateProvider({
				id: providerId,
				label: preset.label,
				baseUrl: effectiveBaseUrl,
				model,
			});
			if (!res.ok) {
				toast.error(
					`Could not switch to ${preset.label}: ${res.error ?? "no stored credential"}. Enter its API key to continue.`,
				);
				return;
			}
		}
		toast.success(
			remember
				? "Provider saved (key stored on this PC)."
				: "Provider saved (key kept for this session only).",
		);
		onOpenChange(false);
	};

	const onClear = async () => {
		await useAIStore.getState().forgetKey(true);
		setApiKey("");
		setChangingKey(false);
		toast.info("Provider cleared (session + saved key removed).");
		onOpenChange(false);
	};

	return (
		<Dialog open={open} onOpenChange={onOpenChange} modal>
			<DialogContent
				className="max-h-[90dvh] overflow-y-auto border-white/[0.06] bg-[#101014] shadow-2xl sm:max-w-md"
				// Modal contract, stated explicitly (Radix defaults): an
				// outside press closes the panel and never reaches the
				// timeline/canvas behind it â€” the overlay owns the pointer
				// event. Closing discards unsaved changes; Save is the only
				// commit point.
				onPointerDownOutside={() => onOpenChange(false)}
				onInteractOutside={() => onOpenChange(false)}
			>
				<DialogHeader>
					<DialogTitle className="text-[15px] font-medium text-[#EAEAEA]">
						AI Provider
					</DialogTitle>
					<DialogDescription className="text-[11px] text-[#6F6F78]">
						Your API key goes straight to the OS-protected vault â€” the app never
						stores or displays it.
					</DialogDescription>
				</DialogHeader>

				<div className="space-y-4">
					<div className="space-y-1.5">
						<Label className="text-[11px] font-medium text-[#9A9AA3]">
							Provider
						</Label>
						<Select
							value={providerId}
							onValueChange={(v) => onProviderChange(v as AIProviderId)}
						>
							<SelectTrigger className="h-9 bg-[#18181F] text-[13px]">
								<SelectValue />
							</SelectTrigger>
							<SelectContent>
								{PROVIDER_LIST.map((p) => (
									<SelectItem key={p.id} value={p.id} className="text-[13px]">
										{p.label}
									</SelectItem>
								))}
							</SelectContent>
						</Select>
						{preset.hint && (
							<p className="text-[11px] leading-relaxed text-[#6F6F78]">
								{preset.hint}
							</p>
						)}
						{preset.supportedModels && (
							<p className="text-[11px] leading-relaxed text-[#6F6F78]">
								Model list is filtered to {preset.supportedModels.length} models
								this app can actually use.
							</p>
						)}
					</div>

					<div className="space-y-1.5">
						<Label className="text-[11px] font-medium text-[#9A9AA3]">
							API Key
							{preset.requiresApiKey && (
								<span className="text-[#ff8a80]"> *</span>
							)}
						</Label>
						{vaultConnected && !changingKey ? (
							<div className="flex items-center gap-2">
								<div className="h-9 flex-1 rounded-md border border-white/[0.06] bg-[#18181F] px-3 text-[12px] leading-9 text-[#9A9AA3]">
									â€¢â€¢â€¢â€¢â€¢â€¢â€¢â€¢â€¢â€¢â€¢â€¢â€¢â€¢â€¢â€¢{" "}
									<span className="text-[#6F6F78]">
										(in vault
										{gateway?.persisted
											? ", saved on this PC"
											: ", this session only"}
										)
									</span>
								</div>
								<button
									type="button"
									onClick={() => setChangingKey(true)}
									className="shrink-0 text-[11px] text-[#B9A3FF] hover:underline"
								>
									Change key
								</button>
							</div>
						) : (
							<div className="flex items-center gap-2">
								<Input
									type="password"
									value={apiKey}
									onChange={(e) => setApiKey(e.target.value)}
									onBlur={() => {
										// Discovery only. Never submit the key here:
										// blur fires before the "Remember" checkbox
										// onChange, so submitting from blur would always
										// persist with the stale (unticked) value.
										if (apiKey && effectiveBaseUrl) {
											toast.info(
												"Paste the key, tick Remember if you want it saved, then Save.",
											);
										}
									}}
									placeholder={
										preset.requiresApiKey
											? "Required â€” paste your key"
											: "Optional"
									}
									className="h-9 text-[12px]"
								/>
								{preset.keyUrl && (
									<a
										href={preset.keyUrl}
										target="_blank"
										rel="noreferrer"
										className="shrink-0 text-[11px] text-[#B9A3FF] hover:underline"
									>
										Get key
									</a>
								)}
							</div>
						)}
						<label className="flex cursor-pointer items-center gap-2 text-[11px] text-[#9A9AA3]">
							<input
								type="checkbox"
								checked={remember}
								onChange={(e) => setRemember(e.target.checked)}
								className="h-3.5 w-3.5 accent-[#B9A3FF]"
							/>
							Remember on this PC (OS-protected storage, survives restarts)
						</label>
						{vaultConnected && (
							<p className="text-[11px] leading-relaxed text-[#6F6F78]">
								â— Connected{gateway?.model ? ` Â· ${gateway.model}` : ""} â€” the
								key itself is never shown.
							</p>
						)}
					</div>

					<div className="space-y-1.5">
						<Label className="text-[11px] font-medium text-[#9A9AA3]">
							Model
						</Label>
						{modelOptions.length > 0 ? (
							<div>
								{/* Collapsed trigger: the confirmed selection. The list
							    only expands on demand â€” Enter/click confirms and
							    collapses again. Persist still requires Save. */}
								{!modelListOpen ? (
									<button
										type="button"
										onClick={() => setModelListOpen(true)}
										className="flex h-9 w-full items-center gap-2 rounded-md border border-white/[0.06] bg-[#18181F] px-3 text-left text-[12px] text-[#EAEAEA] hover:bg-white/[0.04]"
										aria-haspopup="listbox"
										aria-expanded={false}
									>
										<span className="flex-1 truncate">
											{model || "Select a modelâ€¦"}
										</span>
										<ChevronDown className="size-4 shrink-0 opacity-50" />
									</button>
								) : (
									<div>
										<Input
											ref={searchInputRef}
											value={modelQuery}
											onChange={(e) => setModelQuery(e.target.value)}
											onKeyDown={(e) => {
												const last = filteredModelOptions.length - 1;
												if (e.key === "ArrowDown") {
													e.preventDefault();
													setModelActiveIndex((i) =>
														Math.min(i + 1, Math.max(last, 0)),
													);
												} else if (e.key === "ArrowUp") {
													e.preventDefault();
													setModelActiveIndex((i) => Math.max(i - 1, 0));
												} else if (e.key === "Home") {
													e.preventDefault();
													setModelActiveIndex(0);
												} else if (e.key === "End") {
													e.preventDefault();
													setModelActiveIndex(Math.max(last, 0));
												} else if (e.key === "Enter") {
													// Confirm: highlighted match wins,
													// falling back to the first match;
													// empty query keeps the current model.
													e.preventDefault();
													confirmModel(
														filteredModelOptions[modelActiveIndex] ??
															filteredModelOptions[0] ??
															model,
													);
												} else if (e.key === "Escape") {
													// First Escape clears the query, second
													// one collapses. Never let it reach the
													// dialog (which would close it).
													e.preventDefault();
													e.stopPropagation();
													if (modelQuery) setModelQuery("");
													else setModelListOpen(false);
												}
											}}
											placeholder={`Search ${modelOptions.length} modelsâ€¦ (Enter to pick)`}
											aria-label="Search models"
											className="h-9 text-[12px]"
										/>
										<div
											ref={modelListRef}
											className="mt-1.5 max-h-40 overflow-auto rounded-md border border-white/[0.06] bg-[#18181F]"
										>
											{filteredModelOptions.map((m, optIndex) => {
												const selected = m === model;
												const highlighted = optIndex === modelActiveIndex;
												return (
													<button
														key={m}
														type="button"
														data-current={selected || undefined}
														data-opt-index={optIndex}
														onMouseMove={() => {
															if (!highlighted) setModelActiveIndex(optIndex);
														}}
														onClick={() => confirmModel(m)}
														className={`flex w-full items-center gap-2 px-2.5 py-1.5 text-left text-[12px] hover:bg-white/[0.04] ${
															selected
																? "bg-white/[0.06] text-[#F4F2FA]"
																: highlighted
																	? "bg-white/[0.04] text-[#EAEAEA]"
																	: "text-[#C7C7CF]"
														}`}
													>
														<span className="flex-1 truncate">{m}</span>
														{selected && (
															<span className="shrink-0 text-[10px] text-[#A5A1B5]">
																current
															</span>
														)}
													</button>
												);
											})}
											{filteredModelOptions.length === 0 && (
												<div className="px-2.5 py-2 text-[11px] text-[#6F6F78]">
													No models match â€”{" "}
													<button
														type="button"
														onClick={() => confirmModel(modelQuery.trim())}
														disabled={!modelQuery.trim()}
														className="text-[#B9A3FF] hover:underline disabled:opacity-50"
													>
														use â€œ{modelQuery.trim()}â€ anyway
													</button>
												</div>
											)}
										</div>
									</div>
								)}
								{model ? (
									<div className="mt-1 truncate text-[11px] text-[#6F6F78]">
										Selected: {model}
									</div>
								) : null}
							</div>
						) : (
							<Input
								value={model}
								onChange={(e) => setModel(e.target.value)}
								placeholder="e.g. glm-5.2, big-pickle"
								className="h-9 text-[12px]"
							/>
						)}
						<button
							type="button"
							onClick={() => void discoverModels()}
							disabled={discovering}
							className="text-[11px] text-[#B9A3FF] hover:underline disabled:opacity-50"
						>
							{discovering ? "Discoveringâ€¦" : "Discover models"}
						</button>
					</div>

					{isCustom ? (
						<div className="space-y-1.5">
							<Label className="text-[11px] font-medium text-[#9A9AA3]">
								Base URL
							</Label>
							<Input
								value={baseUrl}
								onChange={(e) => setBaseUrl(e.target.value)}
								placeholder="https://â€¦/v1"
								className="h-9 text-[12px]"
							/>
						</div>
					) : (
						<div className="space-y-1.5">
							<Label className="text-[11px] font-medium text-[#9A9AA3]">
								Endpoint
							</Label>
							<div className="h-9 truncate rounded-md border border-white/[0.06] bg-[#18181F] px-3 text-[12px] leading-9 text-[#6F6F78]">
								{preset.defaultBaseUrl}
							</div>
							<p className="text-[10.5px] leading-relaxed text-[#6F6F78]">
								Fixed for {preset.label} â€” the provider, not the URL, selects
								the endpoint. Use â€œCustomâ€ for another endpoint.
							</p>
						</div>
					)}
				</div>

				{probeResult ? (
					<div className="rounded-md border border-white/[0.06] bg-white/[0.02] px-3 py-2 text-[11px] leading-5 text-[#9A9AA3]">
						<div className="font-medium text-[#EAEAEA]">
							{probeResult.ok
								? `Agent path ready (${probeResult.latencyMs ?? 0}ms)`
								: (probeResult.error ?? "Agent path check failed.")}
						</div>
						{!probeResult.ok && probeResult.detail ? (
							<div className="text-[10.5px] text-[#6F6F78]">
								{probeResult.detail}
							</div>
						) : null}
						{probeResult.steps ? (
							<ul className="mt-1 space-y-0.5">
								{(
									[
										["stream", "Stream"],
										["tool_call", "Tool call"],
										["tool_exec", "Tool execution"],
										["round_trip", "Tool-result round-trip"],
										["final_text", "Final response"],
									] as const
								).map(([key, label]) => (
									<li key={key}>
										{probeResult.steps?.[key] ? "âœ“" : "âœ—"} {label}
									</li>
								))}
							</ul>
						) : null}
					</div>
				) : null}

				<DialogFooter className="gap-2">
					<Button
						variant="ghost"
						size="sm"
						onClick={() => void onClear()}
						disabled={vaultBusy}
						className="text-[12px]"
					>
						Clear
					</Button>
					<Button
						variant="outline"
						size="sm"
						onClick={() => void onTest()}
						disabled={testing || probing || vaultBusy}
						className="text-[12px]"
					>
						{testing ? "Testingâ€¦" : "Test Connection"}
					</Button>
					<Button
						variant="outline"
						size="sm"
						onClick={() => void onProbe()}
						disabled={testing || probing || vaultBusy}
						className="text-[12px]"
					>
						{probing ? "Probingâ€¦" : "Test Agent Path"}
					</Button>
					<Button
						size="sm"
						onClick={() => void onSave()}
						disabled={vaultBusy}
						className="bg-[#B9A3FF] text-[#14121F] text-[12px] hover:bg-[#C4B5FD]"
					>
						Save
					</Button>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}
