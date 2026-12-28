"use client";

/**
 * EditingToolbar — the timeline toolbox launcher.
 *
 * Replaces the flat icon rail with a single toolbox button (active tool icon
 * + label + shortcut) that opens the staggered toolbox menu
 * (see ./toolbox/StaggeredMenu). The menu groups the same eight engine
 * tools into Navigate / Cut & Trim / Create & Draw categories.
 *
 * Behaviour is unchanged from the previous icon rail — this component still
 * owns: the engine `setTool` dispatch, the text-tool clip creation, the
 * razor second-press split, Delete handling, every single-key shortcut
 * (V A B C P R H T), and the document cursor/`data-tool` effect.
 */

import { cn } from "@/lib/utils";
import {
	ArrowRightLeft,
	Hand,
	List,
	type LucideIcon,
	MousePointer2,
	Pen,
	Scissors,
	Square,
	Type,
} from "lucide-react";
import React, { useCallback, useEffect, useState } from "react";
import {
	deleteClips,
	removeTransition,
	setTool as setToolCommand,
} from "./engine/commands";
import { addClip, addTrack, selectClip } from "./engine/commands";
import { type Clip, createTrack } from "./engine/engine-core";
import { engineStore } from "./engine/engine-core";
import { nanoid } from "./engine/engine-core";
import { useEngineDispatch, useEngineSelector } from "./engine/engine-provider";
import { selectClipAtPlayhead, selectOrderedTracks } from "./engine/selectors";
import { firstSelectedClipId } from "./engine/split-guard";
import { requestTimelineSplit } from "./timeline/timeline-split-request";
import StaggeredMenu, { type StaggeredMenuItem } from "./toolbox/StaggeredMenu";
import { getToolCursor } from "./utils/cursors";

export type EditorTool =
	| "select"
	| "trackSelect"
	| "rippleEdit"
	| "razor"
	| "pen"
	| "rectangle"
	| "hand"
	| "text";

interface ToolDef {
	id: EditorTool;
	icon: LucideIcon;
	label: string;
	shortLabel: string;
	description: string;
	shortcut: string;
}

const TOOL_CATEGORIES: { title: string; tools: ToolDef[] }[] = [
	{
		title: "Navigate",
		tools: [
			{
				id: "select",
				icon: MousePointer2,
				label: "Selection Tool",
				shortLabel: "Selection",
				description: "Select, move and trim clips",
				shortcut: "V",
			},
			{
				id: "trackSelect",
				icon: List,
				label: "Track Select Forward",
				shortLabel: "Track Select",
				description: "Select from this clip to its track end",
				shortcut: "A",
			},
			{
				id: "hand",
				icon: Hand,
				label: "Hand Tool",
				shortLabel: "Hand",
				description: "Pan the timeline view",
				shortcut: "H",
			},
		],
	},
	{
		title: "Cut & Trim",
		tools: [
			{
				id: "rippleEdit",
				icon: ArrowRightLeft,
				label: "Ripple Edit Tool",
				shortLabel: "Ripple Edit",
				description: "Ripple edits into following clips",
				shortcut: "B",
			},
			{
				id: "razor",
				icon: Scissors,
				label: "Razor Tool",
				shortLabel: "Razor",
				description: "Click a clip to cut · C again splits at playhead",
				shortcut: "C",
			},
		],
	},
	{
		title: "Create & Draw",
		tools: [
			{
				id: "pen",
				icon: Pen,
				label: "Pen Tool",
				shortLabel: "Pen",
				description: "Draw on the program preview",
				shortcut: "P",
			},
			{
				id: "rectangle",
				icon: Square,
				label: "Rectangle Tool",
				shortLabel: "Rectangle",
				description: "Draw a rectangle on the preview",
				shortcut: "R",
			},
			{
				id: "text",
				icon: Type,
				label: "Text Tool",
				shortLabel: "Text",
				description: "Add a text clip to the text track",
				shortcut: "T",
			},
		],
	},
];

const ALL_TOOLS: ToolDef[] = TOOL_CATEGORIES.flatMap((c) => c.tools);

interface EditingToolbarProps {
	className?: string;
	/**
	 * "vertical" (default) is the left rail. "horizontal" renders the toolbox
	 * launcher as one compact button, for hosts that fold the editing tools
	 * into the timeline's top toolbar instead of a side rail.
	 */
	orientation?: "vertical" | "horizontal";
}

export function EditingToolbar({
	className,
	orientation = "vertical",
}: EditingToolbarProps) {
	const horizontal = orientation === "horizontal";
	const engineDispatch = useEngineDispatch();
	const activeTool = useEngineSelector(
		(state) => state.ui?.activeTool ?? "select",
	);
	const selection = useEngineSelector((state) => state.ui?.selection ?? []);
	const playheadTime = useEngineSelector(
		(state) => state.ui?.playheadTime ?? 0,
	);
	const [toolboxOpen, setToolboxOpen] = useState(false);

	const setTool = useCallback(
		(tool: EditorTool) => {
			engineDispatch(setToolCommand(tool));
		},
		[engineDispatch],
	);

	const selectionLength = selection.length;

	const doSplitAtPlayhead = useCallback(() => {
		const state = engineStore.getState();
		const clipId =
			firstSelectedClipId(state.ui?.selection, state.clips) ??
			selectClipAtPlayhead(state)?.id;
		requestTimelineSplit(state, clipId, playheadTime, engineDispatch);
	}, [playheadTime, engineDispatch]);

	const doDelete = useCallback(() => {
		if (selectionLength === 0) return;
		// Split selection into clip IDs and transition IDs.
		const transitions = engineStore.getState().transitions;
		const clipIds: string[] = [];
		for (const id of selection) {
			if (transitions[id]) {
				const removeCmd = removeTransition(id);
				// Lock 1: engineDispatch IS the facade — native routing included.
				engineDispatch(removeCmd);
			} else {
				clipIds.push(id);
			}
		}
		if (clipIds.length > 0) {
			engineDispatch(deleteClips(clipIds));
		}
	}, [selectionLength, selection, engineDispatch]);

	const doAddText = useCallback(() => {
		const state = engineStore.getState();
		const ordered = selectOrderedTracks(state);
		const textTracks = ordered.filter((t) => t.type === "text");

		let track: ReturnType<typeof createTrack>;
		let startMs = 0;

		if (textTracks.length > 0) {
			let bestTrack = textTracks[0];
			let maxEndMs = 0;

			for (const t of textTracks) {
				const trackClips = Object.values(state.clips).filter(
					(c) => c?.trackId === t.id,
				);
				if (trackClips.length > 0) {
					const lastEnd = Math.max(...trackClips.map((c) => c.display.to));
					if (lastEnd > maxEndMs) {
						maxEndMs = lastEnd;
						bestTrack = t;
					}
				} else if (maxEndMs === 0) {
					bestTrack = t;
				}
			}

			track = bestTrack;
			const trackClips = Object.values(state.clips).filter(
				(c) => c?.trackId === track.id,
			);
			startMs =
				trackClips.length > 0
					? Math.max(...trackClips.map((c) => c.display.to))
					: 0;
		} else {
			track = createTrack("text", { name: "T1", order: ordered.length });
			engineDispatch(addTrack(track));
		}

		const clipId = nanoid();
		const clip: Clip = {
			id: clipId,
			trackId: track.id,
			type: "text",
			name: "Text",
			display: { from: startMs, to: startMs + 5000 },
			trim: { from: 0, to: 5000 },
			transform: {
				x: 0,
				y: 0,
				scaleX: 1,
				scaleY: 1,
				rotate: 0,
				opacity: 1,
				flipX: false,
				flipY: false,
				anchorX: 0.5,
				anchorY: 0.5,
			},
			details: {
				text: "New Text",
				fontSize: 80,
				color: "#ffffff",
				fontFamily: "Inter",
				textAlign: "center",
			},
			appliedEffects: [],
			effectIds: [],
			keyframeIds: [],
		};
		engineDispatch(addClip(clip, track.id));
		engineDispatch(selectClip(clipId));
	}, [engineDispatch]);

	const handleToolSelect = useCallback(
		(item: StaggeredMenuItem) => {
			const toolId = item.id as EditorTool | undefined;
			if (!toolId) return;
			setTool(toolId);
			if (toolId === "text") {
				doAddText();
			}
		},
		[setTool, doAddText],
	);

	const activeDef = ALL_TOOLS.find((t) => t.id === activeTool) ?? ALL_TOOLS[0];
	const ActiveIcon = activeDef.icon;

	// Apply cursor to the document body based on the active tool.
	// data-tool is also set on <body> so CSS can scope styles/overrides.
	useEffect(() => {
		const cursorValue = getToolCursor(activeDef.id);
		document.body.style.cursor = cursorValue;
		document.body.setAttribute("data-tool", activeTool);
		return () => {
			document.body.style.cursor = "";
			document.body.removeAttribute("data-tool");
		};
	}, [activeTool, activeDef.id]);

	useEffect(() => {
		const handleKeyDown = (e: KeyboardEvent) => {
			if (
				e.target instanceof HTMLInputElement ||
				e.target instanceof HTMLTextAreaElement
			)
				return;

			const key = e.key.toLowerCase();
			const ctrlOrCmd = e.ctrlKey || e.metaKey;

			if (!ctrlOrCmd) {
				switch (key) {
					case "v":
						setTool("select");
						setToolboxOpen(false);
						break;
					case "a":
						setTool("trackSelect");
						setToolboxOpen(false);
						break;
					case "b":
						setTool("rippleEdit");
						setToolboxOpen(false);
						break;
					case "c":
						if (activeTool === "razor") {
							doSplitAtPlayhead();
						} else {
							setTool("razor");
						}
						setToolboxOpen(false);
						break;
					case "p":
						setTool("pen");
						setToolboxOpen(false);
						break;
					case "r":
						setTool("rectangle");
						setToolboxOpen(false);
						break;
					case "h":
						setTool("hand");
						setToolboxOpen(false);
						break;
					case "t":
						doAddText();
						setToolboxOpen(false);
						break;
					case "delete":
					case "backspace":
						// D-08: Shift+Delete belongs to timeline-ripple-actions.
						if (key === "delete" && e.shiftKey) break;
						if (selectionLength > 0) doDelete();
						break;
				}
			}
		};

		window.addEventListener("keydown", handleKeyDown);
		return () => window.removeEventListener("keydown", handleKeyDown);
	}, [
		setTool,
		selectionLength,
		doSplitAtPlayhead,
		doDelete,
		doAddText,
		activeTool,
	]);

	return (
		<div
			className={cn(
				horizontal
					? "flex flex-row items-center gap-1 px-2 py-1.5 bg-[#101114] w-auto flex-none"
					: "flex flex-col py-2 px-0.5 bg-[#101114] border-r border-[rgba(255,255,255,0.05)] w-11 flex-none items-center",
				className,
			)}
		>
			<StaggeredMenu
				className={horizontal ? "sm-toolbox-horizontal" : "sm-toolbox-vertical"}
				position="left"
				placement={horizontal ? "bottom" : "right"}
				dockToLeftEdge
				colors={["#6C6198", "#292438"]}
				accentColor="#8B78D6"
				menuButtonColor="#E6E8ED"
				openMenuButtonColor="#B7A9E8"
				title="Timeline Toolbox"
				subtitle={`${activeDef.label} · ${activeDef.description}`}
				sections={TOOL_CATEGORIES.map((category) => ({
					title: category.title,
					items: category.tools.map((tool) => {
						const ToolIcon = tool.icon;
						return {
							id: tool.id,
							label: tool.label,
							ariaLabel: `${tool.label} (${tool.shortcut})`,
							description: tool.description,
							shortcut: tool.shortcut,
							icon: <ToolIcon className="w-4 h-4" />,
							active: tool.id === activeTool,
						};
					}),
				}))}
				activeId={activeTool}
				onSelect={handleToolSelect}
				open={toolboxOpen}
				onOpenChange={setToolboxOpen}
				triggerIcon={<ActiveIcon className="w-4 h-4" />}
				triggerLabel={
					<span className="sm-toggle-label-text">{activeDef.shortLabel}</span>
				}
				triggerMeta={
					horizontal ? (
						<kbd className="sm-tool-kbd">{activeDef.shortcut}</kbd>
					) : undefined
				}
				footer={
					<>
						Shortcuts stay live while this is open —{" "}
						{(["V", "A", "B", "C", "P", "R", "H", "T"] as const).map((k) => (
							<React.Fragment key={k}>
								<kbd className="sm-tool-kbd">{k}</kbd>{" "}
							</React.Fragment>
						))}
						· Razor active? Press <kbd className="sm-tool-kbd">C</kbd> again to
						split at the playhead. <kbd className="sm-tool-kbd">Del</kbd>{" "}
						deletes the selection.
					</>
				}
			/>
		</div>
	);
}

export default EditingToolbar;
