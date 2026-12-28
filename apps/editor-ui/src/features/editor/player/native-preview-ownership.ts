import { useSyncExternalStore } from "react";

// Floating panels remain visible during their closing animation after
// fullscreenPanel has already been cleared.
const owners = new Set<symbol>();
const listeners = new Set<() => void>();
const notify = () => { for (const listener of listeners) listener(); };
const subscribe = (listener: () => void) => {
	listeners.add(listener);
	return () => { listeners.delete(listener); };
};
const snapshot = () => owners.size > 0;

export function coverNativePreview(owner: symbol): () => void {
	owners.add(owner);
	notify();
	return () => { owners.delete(owner); notify(); };
}

export function useNativePreviewCovered(): boolean {
	return useSyncExternalStore(subscribe, snapshot, () => false);
}
