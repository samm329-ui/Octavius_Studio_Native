"use client";

import { cn } from "@/lib/utils";
import { Loader2, Square } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { listModels } from "../provider-registry";
import { SLASH_PALETTE, isNoArgSlashCommand } from "../slash-commands";
import { useAIStore } from "../store/ai-store";
import { PROVIDER_PRESETS } from "../types";
import { SendArrowIcon } from "./agent-icons";
import { ModelPill } from "./ai-model-menu";

interface AIInputProps {
	onSend: (text: string) => void;
	onStop?: () => void;
	disabled?: boolean;
	isBusy?: boolean;
	connection?: { id: string; model: string } | null;
	onModelChange?: (model: string) => void;
	onManageModels?: () => void;
}

export function AIInput({
	onSend,
	onStop,
	disabled,
	isBusy,
	connection,
	onModelChange,
	onManageModels,
}: AIInputProps) {
	const [value, setValue] = useState("");
	const [active, setActive] = useState(0);
	const [rect, setRect] = useState<{
		top: number;
		left: number;
		width: number;
	} | null>(null);
	const taRef = useRef<HTMLTextAreaElement>(null);
	const fullConnection = useAIStore((s) => s.connection);
	const vaultConnected = useAIStore((s) => s.gateway?.connected ?? false);

	// â”€â”€ Normal slash palette â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
	const showPalette = value.startsWith("/") && !/^\/models?\b/i.test(value);
	const query = showPalette
		? value.replace(/^\//, "").split(/\s/)[0].toLowerCase()
		: "";
	const matches = showPalette
		? SLASH_PALETTE.filter((e) => e.alias.startsWith(query))
		: [];
	const paletteOpen = showPalette && matches.length > 0;

	// â”€â”€ Slash model(s) picker â€” real-time live models â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
	const isModelPicker = /^\/models?\b/i.test(value.trim());
	const modelSearch = isModelPicker
		? value
				.replace(/^\/(models?)\s*/i, "")
				.trim()
				.toLowerCase()
		: "";
	// Raw (non-lowercased) query for the picker's own search box, which
	// writes back into the composer value — single source of truth, so the
	// window-level ↑↓/Enter/Esc navigation keeps working untouched.
	const modelQuery = isModelPicker ? value.replace(/^\/(models?)\s*/i, "") : "";
	const [liveModels, setLiveModels] = useState<string[] | null>(null);
	const [liveError, setLiveError] = useState<string | null>(null);
	const [liveLoading, setLiveLoading] = useState(false);
	const [modelActive, setModelActive] = useState(0);

	// Fetch live models whenever picker opens or connection/API key changes
	useEffect(() => {
		if (!isModelPicker) {
			setLiveModels(null);
			setLiveError(null);
			setLiveLoading(false);
			return;
		}
		if (!fullConnection?.baseUrl) {
			setLiveModels(null);
			setLiveError("Connect a provider first to see live models.");
			return;
		}
		let cancelled = false;
		const ctrl = new AbortController();
		setLiveLoading(true);
		setLiveError(null);
		listModels(fullConnection as any, ctrl.signal)
			.then((res) => {
				if (cancelled) return;
				if (res.models.length > 0) {
					setLiveModels(res.models);
					setLiveError(null);
				} else {
					// Fallback to preset list when discovery returns empty (e.g. 404/405)
					const preset =
						PROVIDER_PRESETS[
							fullConnection.id as keyof typeof PROVIDER_PRESETS
						];
					const fallback = preset?.supportedModels ?? [];
					if (fallback.length > 0) {
						setLiveModels([...fallback]);
						setLiveError(res.error ?? null);
					} else {
						setLiveModels([]);
						setLiveError(res.error ?? "No models returned from provider.");
					}
				}
			})
			.catch((e: any) => {
				if (cancelled) return;
				const preset = fullConnection
					? PROVIDER_PRESETS[fullConnection.id as keyof typeof PROVIDER_PRESETS]
					: null;
				const fallback = preset?.supportedModels ?? [];
				if (fallback.length > 0) {
					setLiveModels([...fallback]);
					setLiveError(String(e?.message ?? e).slice(0, 180));
				} else {
					setLiveModels([]);
					setLiveError(String(e?.message ?? e).slice(0, 180));
				}
			})
			.finally(() => {
				if (!cancelled) setLiveLoading(false);
			});
		return () => {
			cancelled = true;
			ctrl.abort();
		};
	}, [isModelPicker, fullConnection?.id, fullConnection?.baseUrl]);

	// Also refetch when API key changes but picker stays open
	useEffect(() => {
		setModelActive(0);
	}, [modelSearch]);

	const allModelsForPicker = useMemo(() => {
		if (liveModels) return liveModels;
		if (fullConnection) {
			const preset =
				PROVIDER_PRESETS[fullConnection.id as keyof typeof PROVIDER_PRESETS];
			return preset?.supportedModels ?? [];
		}
		return [];
	}, [liveModels, fullConnection?.id]);

	const filteredModels = useMemo(() => {
		if (!modelSearch) return allModelsForPicker;
		return allModelsForPicker.filter((m) =>
			m.toLowerCase().includes(modelSearch),
		);
	}, [allModelsForPicker, modelSearch]);

	// For OpenCode Zen, only chat/completions models work with Agent X.
	// /models returns ALL Zen models (including gpt/claude/gemini that need
	// /responses or /messages). Show everything but highlight compatible.
	const CHAT_COMPLETIONS_COMPATIBLE = useMemo(
		() =>
			new Set([
				"deepseek-v4-pro",
				"deepseek-v4-flash",
				"deepseek-v4-flash-free",
				"deepseek-v4-flash-vision-exp",
				"glm-5.3-flash",
				"glm-5.3",
				"glm-5.2",
				"glm-5.1",
				"glm-5",
				"minimax-m3",
				"minimax-m2.7",
				"minimax-m2.5",
				"kimi-k3",
				"kimi-k2.7-code",
				"kimi-k2.6",
				"kimi-k2.5",
				"big-pickle",
				"mimo-v2.5-free",
				"ling-3.0-flash-fin-free",
				"nemotron-3-ultra-free",
				"nemotron-3.5-lightning-free",
				"muse-spark-1.3-contributor-free",
				"muse-spark-1.2-contributor-free",
				// legacy ids still returned by API
				"hy3-free",
			]),
		[],
	);

	const isCompatible = (id: string, provider: string | undefined) => {
		if (provider !== "opencode") return true;
		return CHAT_COMPLETIONS_COMPATIBLE.has(id);
	};

	const [showAllZen, setShowAllZen] = useState(false);
	const displayModels = useMemo(() => {
		if (fullConnection?.id !== "opencode" || showAllZen) return filteredModels;
		// Default: show compatible first, hide incompatible
		const compatible = filteredModels.filter((m) =>
			isCompatible(m, fullConnection?.id),
		);
		return compatible.length > 0 ? compatible : filteredModels;
	}, [
		filteredModels,
		fullConnection?.id,
		showAllZen,
		CHAT_COMPLETIONS_COMPATIBLE,
	]);

	const flatModelList = displayModels;
	const hiddenIncompatibleCount = filteredModels.length - displayModels.length;

	useEffect(() => {
		setActive(0);
	}, [query]);

	useLayoutEffect(() => {
		const wantsOpen = paletteOpen || isModelPicker;
		if (wantsOpen && taRef.current) {
			const r = taRef.current.getBoundingClientRect();
			setRect({ top: r.top, left: r.left, width: r.width });
		} else if (!wantsOpen) {
			setRect(null);
		}
	}, [paletteOpen, isModelPicker, query, modelSearch, liveLoading]);

	// Auto-grow textarea and chat box as prompt gets longer
	useLayoutEffect(() => {
		const el = taRef.current;
		if (!el) return;
		el.style.height = "auto";
		const next = Math.min(el.scrollHeight, 120);
		el.style.height = `${next}px`;
		el.style.overflowY = el.scrollHeight > 120 ? "auto" : "hidden";
	}, [value]);

	const accept = (alias: string) => {
		const next = `/${alias} `;
		setValue(next);
		taRef.current?.focus();
	};

	const selectModel = (modelId: string) => {
		onModelChange?.(modelId);
		setValue("");
		taRef.current?.focus();
	};

	const submit = () => {
		const text = value.trim();
		if (!text || disabled || isBusy) return;
		// If model picker is open and user presses Enter without explicit selection,
		// treat Enter as model selection for the highlighted model instead of send
		if (isModelPicker && flatModelList.length > 0) {
			const picked =
				flatModelList[Math.min(modelActive, flatModelList.length - 1)];
			if (picked) {
				selectModel(picked);
				return;
			}
		}
		onSend(text);
		setValue("");
	};

	const onKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
		if (e.key === "Enter" && !e.shiftKey && !paletteOpen && !isModelPicker) {
			e.preventDefault();
			submit();
		}
	};

	const paletteRef = useRef<HTMLDivElement>(null);
	const modelPickerRef = useRef<HTMLDivElement>(null);

	// Palette keyboard nav (capture phase)
	useEffect(() => {
		if (!paletteOpen) return;
		const onKey = (e: KeyboardEvent) => {
			if (e.key === "ArrowDown") {
				e.preventDefault();
				e.stopPropagation();
				setActive((i) => Math.min(i + 1, matches.length - 1));
			} else if (e.key === "ArrowUp") {
				e.preventDefault();
				e.stopPropagation();
				setActive((i) => Math.max(i - 1, 0));
			} else if (e.key === "Tab" || e.key === "Enter") {
				// Only ACCEPT while the value is still a bare alias being
				// browsed. `accept()` writes `/alias `, which re-matches
				// `matches`, so the palette stayed open and Enter became an
				// infinite no-op — the user had to click Send. Once the value
				// already starts with a completed alias + space (or has
				// arguments), Enter must fall through to `submit()`.
				const current = value.trim();
				const alias = current.startsWith("/")
					? current.slice(1).toLowerCase()
					: "";
				// A no-argument command ("/import", "/play", "/export", …) is
				// COMPLETE the moment it is typed, so Enter runs it. Completing
				// it to "/alias " first made the first Enter look like a no-op.
				if (
					current.startsWith("/") &&
					!current.includes(" ") &&
					isNoArgSlashCommand(alias)
				) {
					e.preventDefault();
					e.stopPropagation();
					submit();
					return;
				}
				const browsingAlias =
					current.startsWith("/") &&
					!current.includes(" ") &&
					matches.length > 0;
				if (browsingAlias) {
					e.preventDefault();
					e.stopPropagation();
					const picked = matches[active];
					if (picked) accept(picked.alias);
					return;
				}
				// Not browsing: let the composer handle it (sends the command).
				submit();
			} else if (e.key === "Escape") {
				e.preventDefault();
				e.stopPropagation();
				setValue("");
			}
		};
		window.addEventListener("keydown", onKey, true);
		return () => window.removeEventListener("keydown", onKey, true);
		// `value` is read to decide "browsing" vs "submit", and `submit` closes
		// over the current value too.
	}, [paletteOpen, matches, active, value, disabled, isBusy, flatModelList]);

	// Model picker keyboard nav
	useEffect(() => {
		if (!isModelPicker) return;
		const onKey = (e: KeyboardEvent) => {
			if (e.key === "ArrowDown") {
				e.preventDefault();
				e.stopPropagation();
				setModelActive((i) => Math.min(i + 1, flatModelList.length - 1));
			} else if (e.key === "ArrowUp") {
				e.preventDefault();
				e.stopPropagation();
				setModelActive((i) => Math.max(i - 1, 0));
			} else if (e.key === "Enter") {
				// With no models to pick (not connected / discovery failed),
				// Enter used to be swallowed with no effect at all. Fall
				// through to the composer instead of dead-ending the key.
				if (flatModelList.length > 0) {
					e.preventDefault();
					e.stopPropagation();
					const picked = flatModelList[modelActive];
					if (picked) selectModel(picked);
				} else {
					submit();
				}
			} else if (e.key === "Escape") {
				e.preventDefault();
				e.stopPropagation();
				setValue("");
			}
		};
		window.addEventListener("keydown", onKey, true);
		return () => window.removeEventListener("keydown", onKey, true);
	}, [isModelPicker, flatModelList, modelActive, value, disabled, isBusy]);

	useEffect(() => {
		if (!paletteOpen) return;
		paletteRef.current
			?.querySelector<HTMLElement>('[data-active="true"]')
			?.scrollIntoView({ block: "nearest" });
	}, [active, paletteOpen]);

	useEffect(() => {
		if (!isModelPicker) return;
		modelPickerRef.current
			?.querySelector<HTMLElement>('[data-active="true"]')
			?.scrollIntoView({ block: "nearest" });
	}, [modelActive, isModelPicker, liveLoading]);

	const hasText = value.trim().length > 0;

	return (
		<div className="w-full">
			{/* Thin chat box â€” auto-grows with content */}
			<div
				className={cn(
					"flex flex-col rounded-[10px] border p-2 transition-colors",
					disabled
						? "border-white/[0.04] bg-[#111116] opacity-60"
						: "border-white/[0.05] bg-[#17171E] focus-within:border-white/[0.08] focus-within:bg-[#1C1C24]",
				)}
				style={{ flexShrink: 0 }}
			>
				<textarea
					ref={taRef}
					value={value}
					onChange={(e) => setValue(e.target.value)}
					onKeyDown={onKeyDown}
					rows={1}
					placeholder={
						disabled
							? "Configure a provider firstâ€¦"
							: "Message Agent Xâ€¦  (type /model to switch models)"
					}
					className="min-h-[22px] w-full resize-none bg-transparent text-[13px] leading-[1.5] text-[#F4F2FA] outline-none placeholder:text-[#6E6A79]"
				/>

				<div
					className="mt-1.5 flex shrink-0 items-center justify-end"
					style={{ flexShrink: 0 }}
				>
					{isBusy ? (
						<button
							type="button"
							onClick={onStop}
							className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md border border-white/[0.06] bg-white/[0.06] text-[#F4F2FA] hover:bg-white/[0.10]"
							title="Stop"
							aria-label="Stop generation"
						>
							<Square className="h-3 w-3 fill-current" />
						</button>
					) : (
						<button
							type="button"
							onClick={submit}
							disabled={disabled || !hasText}
							className={cn(
								"flex h-7 w-7 shrink-0 items-center justify-center rounded-md transition-[color,background-color,border-color] duration-150",
								disabled || !hasText
									? "bg-white/[0.06] text-[#6E6A79] border border-white/[0.04]"
									: "bg-[#A78BFA] text-[#0D0D11] border border-[#A78BFA] hover:bg-[#D1B8FF] active:scale-[0.97]",
							)}
							title="Send"
							aria-label="Send message"
						>
							<SendArrowIcon size={13} />
						</button>
					)}
				</div>
			</div>

			{/* Model selector below chat box â€” thin, full model name visible */}
			{connection && (
				<div className="mt-2 flex" style={{ flexShrink: 0 }}>
					<ModelPill
						connection={connection}
						onModelChange={onModelChange ?? (() => {})}
						onManageModels={onManageModels ?? (() => {})}
						disabled={disabled}
					/>
				</div>
			)}

			{/* Normal slash palette */}
			{paletteOpen &&
				rect &&
				typeof document !== "undefined" &&
				createPortal(
					<div
						ref={paletteRef}
						className="fixed z-[1000] max-h-60 overflow-auto rounded-[10px] border border-white/[0.07] bg-[#18181B] p-1 shadow-lg shadow-black/40"
						style={{
							top: Math.max(8, rect.top - 8),
							left: rect.left,
							width: rect.width,
							transform: "translateY(-100%)",
						}}
					>
						{matches.map((m, i) => (
							<button
								key={m.alias}
								type="button"
								data-active={i === active ? "true" : undefined}
								onMouseDown={(e) => {
									e.preventDefault();
									accept(m.alias);
								}}
								onMouseEnter={() => setActive(i)}
								className={cn(
									"flex w-full items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-[12px]",
									i === active
										? "bg-[#A78BFA]/15 text-[#F4F2FA]"
										: "text-[#C7C7CF] hover:bg-white/[0.04]",
								)}
							>
								<span className="font-medium text-[#A78BFA]">{m.alias}</span>
								<span className="truncate text-[#A5A1B5]">{m.description}</span>
							</button>
						))}
					</div>,
					document.body,
				)}

			{/* Live model picker â€” categorized Free / Paid, real-time from provider */}
			{isModelPicker &&
				rect &&
				typeof document !== "undefined" &&
				createPortal(
					<div
						ref={modelPickerRef}
						className="fixed z-[1000] max-h-[320px] overflow-auto rounded-[12px] border border-white/[0.07] bg-[#18181B] p-1.5 shadow-lg shadow-black/50"
						style={{
							top: Math.max(8, rect.top - 8),
							left: rect.left,
							width: rect.width,
							transform: "translateY(-100%)",
						}}
					>
						<div className="sticky top-0 z-10 -mx-1.5 -mt-1.5 border-b border-white/[0.06] bg-[#18181B] px-2.5 py-2">
							<div className="flex items-center justify-between gap-2">
								<span className="text-[11px] font-semibold tracking-wide text-[#F4F2FA]">
									Select model
								</span>
								<span className="rounded bg-white/[0.06] px-1.5 py-0.5 text-[10px] font-medium text-[#A5A1B5]">
									{fullConnection?.label ?? "No provider"}{" "}
									{liveLoading
										? "Â· loadingâ€¦"
										: `Â· ${filteredModels.length} models`}
								</span>
							</div>
							{fullConnection && (
								<div className="mt-1 truncate text-[11px] text-[#6E6A79]">
									{vaultConnected
										? "● Connected (key in vault)"
										: "Not connected"}{" "}
									· live from /models
								</div>
							)}
							<input
								value={modelQuery}
								onChange={(e) => setValue(`/model ${e.target.value}`)}
								placeholder="Search models…"
								aria-label="Search models"
								ref={(el) => el?.focus()}
								className="mt-2 h-8 w-full rounded-md border border-white/[0.06] bg-[#101014] px-2.5 text-[12px] text-[#F4F2FA] outline-none placeholder:text-[#6E6A79] focus:border-white/[0.12]"
							/>
						</div>

						{liveLoading ? (
							<div className="flex items-center gap-2 px-2 py-6 text-[12px] text-[#A5A1B5]">
								<Loader2 className="h-3.5 w-3.5 animate-spin text-[#A78BFA]" />
								Fetching latest models from{" "}
								{fullConnection?.label ?? "provider"}â€¦
							</div>
						) : filteredModels.length === 0 ? (
							<div className="px-2 py-4 text-center">
								<div className="text-[12px] text-[#A5A1B5]">
									{liveError ?? "No models match your search."}
								</div>
								{!fullConnection && (
									<button
										onClick={() => onManageModels?.()}
										className="mt-2 rounded-md bg-white/[0.06] px-2 py-1 text-[11px] text-[#F4F2FA] hover:bg-white/[0.10]"
									>
										Connect provider
									</button>
								)}
							</div>
						) : (
							<div className="space-y-0.5 py-1">
								{liveError && (
									<div className="rounded-md bg-white/[0.04] px-2 py-1 text-[11px] text-[#A5A1B5]">
										Note: {liveError.slice(0, 120)}
									</div>
								)}
								{displayModels.map((m, idx) => {
									const isActive = idx === modelActive;
									const isCurrent = m === connection?.model;
									return (
										<button
											key={m}
											type="button"
											data-active={isActive ? "true" : undefined}
											onMouseDown={(e) => {
												e.preventDefault();
												selectModel(m);
											}}
											onMouseEnter={() => setModelActive(idx)}
											className={cn(
												"flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left",
												isActive
													? "bg-white/[0.06] text-[#F4F2FA]"
													: "text-[#C7C7CF] hover:bg-white/[0.04]",
												isCurrent && "bg-white/[0.04]",
											)}
										>
											<span className="flex-1 truncate text-[12px] font-normal">
												{m}
											</span>
											{isCurrent && (
												<span className="shrink-0 text-[10px] text-[#A5A1B5]">
													current
												</span>
											)}
										</button>
									);
								})}
								{hiddenIncompatibleCount > 0 && (
									<button
										type="button"
										onClick={() => setShowAllZen((v) => !v)}
										className="flex w-full items-center justify-center gap-1 rounded-md px-2 py-1.5 text-[11px] text-[#A5A1B5] hover:bg-white/[0.04] hover:text-[#C7C7CF]"
									>
										{showAllZen
											? "Show compatible only"
											: `Show all ${filteredModels.length} Zen models â€” ${hiddenIncompatibleCount} require different endpoint`}
									</button>
								)}
							</div>
						)}

						<div className="sticky bottom-0 -mx-1.5 -mb-1.5 border-t border-white/[0.06] bg-[#18181B] px-2 py-1.5">
							<div className="flex items-center justify-between text-[10px] text-[#6E6A79]">
								<span>â†‘â†“ navigate Â· Enter select Â· Esc dismiss</span>
								<button
									onClick={() => onManageModels?.()}
									className="rounded px-1.5 py-0.5 text-[#A5A1B5] hover:bg-white/[0.06] hover:text-[#F4F2FA]"
								>
									Manage providers
								</button>
							</div>
						</div>
					</div>,
					document.body,
				)}
		</div>
	);
}
