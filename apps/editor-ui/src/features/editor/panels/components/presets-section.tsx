"use client";

import { ScrollArea } from "@/components/ui/scroll-area";
import { ChevronDown, ChevronRight, CircleOff } from "lucide-react";
import React, { useState } from "react";
import {
	TEXT_PRESETS,
	getTextShadow,
} from "../../control-item/floating-controls/text-preset-picker";
import { dispatchEditorCommands } from "../../bridge/dispatch-facade";

interface PresetsSectionProps {
	/** TXT-001: every target clip — presets broadcast to the same set the
	 * sibling sections edit, not just the displayed (first) clip. */
	clipIds: string[];
	details: Record<string, any>;
	onPropertyChange: (property: string, value: any) => void;
}

export const PresetsSection: React.FC<PresetsSectionProps> = ({
	clipIds,
	details,
	onPropertyChange,
}) => {
	const applyToTargets = (presetIndex: number) => {
		void dispatchEditorCommands(clipIds.map((clipId) => ({
			type: "EDIT_TEXT" as const,
			payload: { clipId, edit: { kind: "textPreset" as const, presetIndex } },
		})));
	};
	const [isOpen, setIsOpen] = useState(false);
	const presetNames = [
		"Clean",
		"Inverse",
		"Black Stroke",
		"White Stroke",
		"Purple Pill",
		"Caption",
		"Blue Pop",
		"Shadow Punch",
		"Mint Block",
		"Neon Glow",
		"Offset Green",
		"Retro Gold",
		"Comic",
		"Cloud Stroke",
	];

	return (
		<div className="border-b border-border/30">
			<button
				type="button"
				onClick={() => setIsOpen(!isOpen)}
				className="flex items-center gap-1 w-full px-1.5 py-1 text-[10px] font-medium text-muted-foreground hover:text-white transition-colors cursor-pointer"
			>
				{isOpen ? (
					<ChevronDown className="w-2 h-2 shrink-0" />
				) : (
					<ChevronRight className="w-2 h-2 shrink-0" />
				)}
				<span className="truncate">Presets</span>
			</button>
			{isOpen && (
				<div className="pb-1 px-1.5">
					<ScrollArea className="h-[280px] w-full">
						<div className="grid gap-2 py-1">
							<button
								type="button"
								onClick={() => applyToTargets(0)}
								className="flex h-[52px] cursor-pointer items-center justify-center gap-2 rounded-md border border-white/[0.06] bg-white/[0.03] transition-colors text-[10px] hover:border-white/[0.12] hover:bg-white/[0.05]"
							>
								<CircleOff className="w-3.5 h-3.5" />
								None
							</button>
							{TEXT_PRESETS.map((preset, index) => (
								<button
									type="button"
									key={index}
									onClick={() => applyToTargets(index + 1)}
									className="group flex h-[72px] cursor-pointer flex-col items-stretch justify-between rounded-md border border-white/[0.06] bg-white/[0.03] transition-colors p-2 text-left hover:border-white/[0.12] hover:bg-white/[0.05]"
								>
									<span className="text-[9px] text-muted-foreground truncate">
										{presetNames[index] || `Preset ${index + 1}`}
									</span>
									<div className="flex min-h-0 flex-1 items-center justify-center overflow-hidden">
										<span
											style={{
												backgroundColor: preset.backgroundColor,
												color: preset.color,
												borderRadius: `${preset.borderRadius}px`,
												WebkitTextStroke: `${Math.min(2, preset.borderWidth / 6 || 0)}px ${preset.borderColor}`,
												paintOrder: "stroke fill",
												fontWeight: "bold",
												textShadow: getTextShadow(preset.boxShadow),
											}}
											className="max-w-full truncate px-2 py-1 text-[13px] leading-none"
										>
											The quick brown fox
										</span>
									</div>
								</button>
							))}
						</div>
					</ScrollArea>
				</div>
			)}
		</div>
	);
};
