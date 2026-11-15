"use client";

import { create } from "zustand";
import type { MediaResult, MediaSearchEvent, SearchState } from "@/lib/media-search/types";

export interface MediaSearchRun {
  id: string;
  query: string;
  normalizedQuery?: string;
  state: SearchState;
  providerOrder: string[];
  providerStatus: Record<string, { status: "searching" | "done" | "error" | "rate_limited" | "auth_failed"; message?: string }>;
  skeletonCount: number;
  results: MediaResult[];
  totalResults?: number;
  error?: string;
  errorCode?: string;
  createdAt: number;
}

interface MediaSearchStore {
  runs: Record<string, MediaSearchRun>;
  activeRunId: string | null;
  latestResults: MediaResult[];
  startRun: (id: string, query: string) => void;
  setQueryPrepared: (runId: string, normalizedQuery: string) => void;
  setProviderSearching: (runId: string, providerId: string) => void;
  setSkeleton: (runId: string, providerId: string, count: number) => void;
  addResults: (runId: string, results: MediaResult[]) => void;
  setAnalyzing: (runId: string) => void;
  completeRun: (runId: string, totalResults: number) => void;
  failRun: (runId: string, code: string, message: string) => void;
  failProvider: (runId: string, providerId: string, code: string, message: string) => void;
  resetRun: (runId: string) => void;
  getRun: (runId: string) => MediaSearchRun | undefined;
  getResultByRef: (ref: string) => MediaResult | undefined;
  applyEvent: (ev: MediaSearchEvent) => void;
}

function resolveRefImpl(ref: string, results: MediaResult[]): MediaResult | undefined {
  const r = ref.trim().toLowerCase().replace(/^#/, "");
  if (!r) return undefined;
  if (/^\d+$/.test(r)) {
    const n = parseInt(r, 10);
    if (n >= 1 && n <= results.length) return results[n - 1];
    return undefined;
  }
  if (r === "first" || r === "1st") return results[0];
  if (r === "last" || r === "final") return results[results.length - 1];
  if (r === "second" || r === "2nd") return results[1];
  if (r === "third" || r === "3rd") return results[2];
  const byId = results.find((x) => x.id.toLowerCase() === r);
  if (byId) return byId;
  return undefined;
}

export const useMediaSearchStore = create<MediaSearchStore>((set, get) => ({
  runs: {},
  activeRunId: null,
  latestResults: [],

  startRun: (id, query) =>
    set((s) => {
      if (s.runs[id]) return s;
      return {
        runs: {
          ...s.runs,
          [id]: {
            id,
            query,
            state: "SEARCHING",
            providerOrder: [],
            providerStatus: {},
            skeletonCount: 0,
            results: [],
            createdAt: Date.now(),
          },
        },
        activeRunId: id,
      };
    }),

  setQueryPrepared: (runId, normalizedQuery) =>
    set((s) => {
      const run = s.runs[runId];
      if (!run) return s;
      return { runs: { ...s.runs, [runId]: { ...run, normalizedQuery, state: "SEARCHING" } } };
    }),

  setProviderSearching: (runId, providerId) =>
    set((s) => {
      const run = s.runs[runId];
      if (!run) return s;
      return {
        runs: {
          ...s.runs,
          [runId]: {
            ...run,
            providerOrder: run.providerOrder.includes(providerId) ? run.providerOrder : [...run.providerOrder, providerId],
            providerStatus: { ...run.providerStatus, [providerId]: { status: "searching" } },
            state: "SEARCHING",
          },
        },
      };
    }),

  setSkeleton: (runId, providerId, count) =>
    set((s) => {
      const run = s.runs[runId];
      if (!run) return s;
      return {
        runs: { ...s.runs, [runId]: { ...run, skeletonCount: run.skeletonCount + count } },
      };
    }),

  addResults: (runId, results) =>
    set((s) => {
      const run = s.runs[runId];
      if (!run) return s;
      const next = [...run.results, ...results];
      return {
        runs: { ...s.runs, [runId]: { ...run, results: next, state: "RECEIVING" } },
        latestResults: runId === s.activeRunId ? next : s.latestResults,
      };
    }),

  setAnalyzing: (runId) =>
    set((s) => {
      const run = s.runs[runId];
      if (!run) return s;
      return { runs: { ...s.runs, [runId]: { ...run, state: "ANALYZING" } } };
    }),

  completeRun: (runId, totalResults) =>
    set((s) => {
      const run = s.runs[runId];
      if (!run) return s;
      const finalState: SearchState = run.state === "FAILED" ? "FAILED" : totalResults > 0 ? "READY" : "COMPLETED";
      return {
        runs: { ...s.runs, [runId]: { ...run, state: finalState, totalResults } },
        latestResults: run.results,
      };
    }),

  failRun: (runId, code, message) =>
    set((s) => {
      const run = s.runs[runId];
      if (!run) return s;
      return { runs: { ...s.runs, [runId]: { ...run, state: "FAILED", error: message, errorCode: code } } };
    }),

  failProvider: (runId, providerId, code, message) =>
    set((s) => {
      const run = s.runs[runId];
      if (!run) return s;
      const status = code === "PROVIDER_RATE_LIMITED" ? "rate_limited" : code === "PROVIDER_AUTH_FAILED" ? "auth_failed" : "error";
      const providerStatus = { ...run.providerStatus, [providerId]: { status: status as any, message } };
      const statuses = Object.values(providerStatus);
      const anySucceeded = statuses.some((p) => p.status === "done");
      const anySearching = statuses.some((p) => p.status === "searching");
      // A single provider failure must NOT fail the run while siblings may still
      // succeed or are in flight. Only fail when every provider terminated and
      // none produced anything.
      if (anySucceeded || anySearching || statuses.length === 0) {
        return {
          runs: {
            ...s.runs,
            [runId]: { ...run, providerStatus },
          },
        };
      }
      return {
        runs: {
          ...s.runs,
          [runId]: {
            ...run,
            providerStatus,
            state: "FAILED",
            error: message,
            errorCode: code,
          },
        },
      };
    }),

  resetRun: (runId) =>
    set((s) => {
      const { [runId]: _, ...rest } = s.runs;
      return { runs: rest, activeRunId: s.activeRunId === runId ? null : s.activeRunId };
    }),

  getRun: (runId) => get().runs[runId],
  getResultByRef: (ref) => resolveRefImpl(ref, get().latestResults),

  applyEvent: (ev) => {
    const g = get();
    switch (ev.type) {
      case "search.started":
        g.startRun(ev.requestId, ev.intent.naturalLanguageQuery);
        break;
      case "search.query_prepared":
        g.setQueryPrepared(ev.requestId, ev.normalizedQuery);
        break;
      case "provider.searching":
        g.setProviderSearching(ev.requestId, ev.providerId);
        break;
      case "results.skeleton":
        g.setSkeleton(ev.requestId, ev.providerId, ev.count);
        break;
      case "results.received":
        g.addResults(ev.requestId, ev.results);
        break;
      case "results.analyzing":
        g.setAnalyzing(ev.requestId);
        break;
      case "search.completed":
        g.completeRun(ev.requestId, ev.totalResults);
        break;
      case "search.failed":
        g.failRun(ev.requestId, ev.code, ev.message);
        break;
      case "provider.rate_limited":
      case "provider.auth_failed":
        g.failProvider(ev.requestId, ev.providerId, ev.type === "provider.rate_limited" ? "PROVIDER_RATE_LIMITED" : "PROVIDER_AUTH_FAILED", ev.message);
        break;
      default:
        break;
    }
  },
}));

export function getMediaResultByRef(ref: string): MediaResult | undefined {
  return useMediaSearchStore.getState().getResultByRef(ref);
}

export function getLatestMediaResults(): MediaResult[] {
  return useMediaSearchStore.getState().latestResults;
}
