"use client";

import { cn } from "@/lib/utils";
import { Check, ChevronDown, Search, Settings2 } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { listModels } from "../provider-registry";
import { useAIStore } from "../store/ai-store";
import { type AIProviderId, PROVIDER_PRESETS } from "../types";

/** Minimal structural view of the stored connection — avoids the store's type path. */
interface ConnectionInfo {
	id: string;
	model: string;
}

interface ModelPillProps {
	connection?: ConnectionInfo | null;
	onModelChange: (model: string) => void;
	onManageModels: () => void;
	disabled?: boolean;
}

/**
 * Compact Cursor-style model selector: a quiet pill in the composer's control
 * row that opens a floating menu above it — search, provider label, model rows
 * with an active checkmark, and a Manage models action. Purely visual layer:
 * selection flows through the existing connection store.
 */
export function ModelPill({
	connection,
	onModelChange,
	onManageModels,
	disabled,
}: ModelPillProps) {
	const [open, setOpen] = useState(false);
	const [query, setQuery] = useState("");
	const pillRef = useRef<HTMLButtonElement>(null);
	const [rect, setRect] = useState<{ top: number; left: number } | null>(null);

	const providerLabel = connection
		? (PROVIDER_PRESETS[connection.id as AIProviderId]?.label ?? connection.id)
		: "";

	// Live models: the preset list alone hides newly discovered models (e.g.
	// fresh free-tier ids). Discover on open via the vault-backed registry;
	// presets remain as fallback and fill.
	const fullConnection = useAIStore((s) => s.connection);
	const [liveModels, setLiveModels] = useState<string[] | null>(null);
	useEffect(() => {
		if (!open) {
			setLiveModels(null);
			return;
		}
		if (!fullConnection?.baseUrl) return;
		let cancelled = false;
		const ctrl = new AbortController();
		listModels(fullConnection, ctrl.signal)
			.then((res) => {
				if (!cancelled && res.models.length > 0) setLiveModels(res.models);
			})
			.catch(() => undefined);
		return () => {
			cancelled = true;
			ctrl.abort();
		};
	}, [open, fullConnection?.id, fullConnection?.baseUrl]);

	const models = useMemo(() => {
		if (!connection) return [];
		const preset = PROVIDER_PRESETS[connection.id as AIProviderId];
		const seen = new Set<string>();
		const merged: string[] = [];
		for (const m of [
			...(liveModels ?? []),
			...(preset?.supportedModels ?? []),
		]) {
			if (!seen.has(m)) {
				seen.add(m);
				merged.push(m);
			}
		}
		if (connection.model && !merged.includes(connection.model))
			return [connection.model, ...merged];
		return merged;
	}, [connection, liveModels]);

	const filtered = useMemo(() => {
		const q = query.trim().toLowerCase();
		return q ? models.filter((m) => m.toLowerCase().includes(q)) : models;
	}, [models, query]);

	useLayoutEffect(() => {
		if (open && pillRef.current) {
			const r = pillRef.current.getBoundingClientRect();
			setRect({ top: r.top, left: r.left });
		} else {
			setRect(null);
		}
	}, [open]);

	if (!connection) return null;

	const close = () => {
		setOpen(false);
		setQuery("");
	};

	return (
		<>
			<button
				ref={pillRef}
				type="button"
				disabled={disabled}
				onClick={() => setOpen((v) => !v)}
				className={cn(
					"flex h-6 max-w-full items-center gap-1.5 rounded-md border border-white/[0.06] bg-transparent px-2 py-0 transition-colors",
					"text-[#8B8B94] hover:bg-white/[0.04] hover:text-[#C7C7CF] hover:border-white/[0.08]",
					"disabled:pointer-events-none disabled:opacity-40",
				)}
				title={connection.model}
			>
				<span className="max-w-[170px] truncate text-[11px] font-normal leading-none">
					{connection.model}
				</span>
				<ChevronDown className="h-3 w-3 shrink-0 opacity-60" />
			</button>

			{open &&
				rect &&
				typeof document !== "undefined" &&
				createPortal(
					<div
						className={cn(
							"fixed z-[1000] w-64 overflow-hidden rounded-lg border border-white/[0.07] bg-[#18181B]",
							"shadow-lg shadow-black/40",
						)}
						style={{
							top: Math.max(8, rect.top - 8),
							left: rect.left,
							transform: "translateY(-100%)",
						}}
					>
						<div className="flex items-center gap-2 border-b border-white/[0.07] px-3 py-2">
							<Search className="h-3 w-3 shrink-0 text-[#5F5F68]" />
							<input
								ref={(el) => el?.focus()}
								value={query}
								onChange={(e) => setQuery(e.target.value)}
								onKeyDown={(e) => {
									if (e.key === "Escape") close();
								}}
								placeholder="Search models"
								className="w-full bg-transparent text-[11.5px] text-[#E7E7EA] outline-none placeholder:text-[#5F5F68]"
							/>
						</div>
						<div className="max-h-64 overflow-y-auto p-1">
							<div className="px-2 pb-1 pt-1.5 text-[10px] font-medium uppercase tracking-[0.08em] text-[#5F5F68]">
								{providerLabel}
							</div>
							{filtered.map((m) => {
								const active = m === connection.model;
								return (
									<button
										key={m}
										type="button"
										onClick={() => {
											onModelChange(m);
											close();
										}}
										className={cn(
											"flex w-full items-center justify-between rounded-md px-2 py-1.5 text-left text-[12px]",
											active
												? "text-[#C4B5FD]"
												: "text-[#C7C7CF] hover:bg-[#222225] hover:text-[#E7E7EA]",
										)}
									>
										<span className="truncate">{m}</span>
										{active && <Check className="h-3 w-3 shrink-0" />}
									</button>
								);
							})}
							{filtered.length === 0 && (
								<div className="px-2 py-2 text-[11px] text-[#5F5F68]">
									No matching models
								</div>
							)}
						</div>
						<div className="border-t border-white/[0.07] p-1">
							<button
								type="button"
								onClick={() => {
									onManageModels();
									close();
								}}
								className="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-[12px] text-[#8B8B94] transition-colors hover:bg-[#222225] hover:text-[#E7E7EA]"
							>
								<Settings2 className="h-3.5 w-3.5" />
								Manage models
							</button>
						</div>
					</div>,
					document.body,
				)}
		</>
	);
}
