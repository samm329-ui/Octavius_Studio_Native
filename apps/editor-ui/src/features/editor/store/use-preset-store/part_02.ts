// Part 2 of the split module (mechanical; logic unchanged).
import type { EffectPreset, PresetExportData } from "./part_01";
import { DEFAULT_PRESETS, FAVORITES_KEY, RECENT_KEY, STORAGE_KEY, generatePresetId, getDefaultPresetsForEffect } from "./part_01";
import { useState, useCallback, useEffect, useMemo } from "react";
import { getEffectDef, VideoEffectDef } from "../../data/video-effects";


/**
 * Main Preset Store Hook
 */
export function usePresetStore() {
  // Load presets from localStorage on mount
  const [customPresets, setCustomPresets] = useState<EffectPreset[]>(() => {
    if (typeof window === "undefined") return [];
    try {
      const stored = localStorage.getItem(STORAGE_KEY);
      return stored ? JSON.parse(stored) : [];
    } catch {
      return [];
    }
  });

  // Favorites (subset of presets marked as favorite)
  const [favoriteIds, setFavoriteIds] = useState<string[]>(() => {
    if (typeof window === "undefined") return [];
    try {
      const stored = localStorage.getItem(FAVORITES_KEY);
      return stored ? JSON.parse(stored) : [];
    } catch {
      return [];
    }
  });

  // Recent presets (last 10 used)
  const [recentIds, setRecentIds] = useState<string[]>(() => {
    if (typeof window === "undefined") return [];
    try {
      const stored = localStorage.getItem(RECENT_KEY);
      return stored ? JSON.parse(stored) : [];
    } catch {
      return [];
    }
  });

  // Persist to localStorage when state changes. Always write the truth:
  // an empty list must REMOVE the key, or delete-all resurrects on reload.
  useEffect(() => {
    if (typeof window === "undefined") return;
    if (customPresets.length === 0) {
      localStorage.removeItem(STORAGE_KEY);
    } else {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(customPresets));
    }
  }, [customPresets]);

  useEffect(() => {
    if (typeof window !== "undefined") {
      localStorage.setItem(FAVORITES_KEY, JSON.stringify(favoriteIds));
    }
  }, [favoriteIds]);

  useEffect(() => {
    if (typeof window !== "undefined") {
      localStorage.setItem(RECENT_KEY, JSON.stringify(recentIds));
    }
  }, [recentIds]);

  /**
   * Save a new preset
   */
  const savePreset = useCallback(
    (name: string, effectKind: string, params: Record<string, number | string | boolean>): EffectPreset => {
      const newPreset: EffectPreset = {
        id: generatePresetId(),
        name,
        effectKind,
        category: "custom",
        params,
        createdAt: Date.now(),
      };

      setCustomPresets((prev) => [...prev, newPreset]);
      return newPreset;
    },
    []
  );

  /**
   * Update an existing preset
   */
  const updatePreset = useCallback((id: string, updates: Partial<EffectPreset>) => {
    setCustomPresets((prev) =>
      prev.map((p) => (p.id === id ? { ...p, ...updates } : p))
    );
  }, []);

  /**
   * Delete a preset
   */
  const deletePreset = useCallback((id: string) => {
    setCustomPresets((prev) => {
      const filtered = prev.filter((p) => p.id !== id);
      // Also remove from favorites and recent
      setFavoriteIds((favs) => favs.filter((fid) => fid !== id));
      setRecentIds((recent) => recent.filter((rid) => rid !== id));
      return filtered;
    });
  }, []);

  /**
   * Toggle favorite status
   */
  const toggleFavorite = useCallback((id: string) => {
    setFavoriteIds((prev) => {
      if (prev.includes(id)) {
        return prev.filter((fid) => fid !== id);
      }
      return [...prev, id];
    });
  }, []);

  /**
   * Add to recent list
   */
  const addToRecent = useCallback(
    (id: string) => {
      setRecentIds((prev) => {
        // Remove if already exists (to move to front)
        const filtered = prev.filter((rid) => rid !== id);
        // Add to front
        filtered.unshift(id);
        // Keep only last 10
        return filtered.slice(0, 10);
      });
    },
    []
  );

  /**
   * Get preset by ID
   */
  const getPresetById = useCallback(
    (id: string): EffectPreset | undefined => {
      // Check custom presets first
      const custom = customPresets.find((p) => p.id === id);
      if (custom) return custom;

      // Check default presets
      const builtIn = DEFAULT_PRESETS.find((p) => p.id === id);
      return builtIn;
    },
    [customPresets]
  );

  /**
   * Get presets by effect kind
   */
  const getPresetsForEffect = useCallback(
    (effectKind: string): EffectPreset[] => {
      const custom = customPresets.filter((p) => p.effectKind === effectKind);
      const builtIn = DEFAULT_PRESETS.filter((p) => p.effectKind === effectKind);
      return [...builtIn, ...custom];
    },
    [customPresets]
  );

  /**
   * Get favorite presets
   */
  const getFavoritePresets = useMemo((): EffectPreset[] => {
    const allPresets = [...DEFAULT_PRESETS, ...customPresets];
    return favoriteIds
      .map((id) => allPresets.find((p) => p.id === id))
      .filter((p): p is EffectPreset => p !== undefined);
  }, [favoriteIds, customPresets]);

  /**
   * Get recent presets
   */
  const getRecentPresets = useMemo((): EffectPreset[] => {
    const allPresets = [...DEFAULT_PRESETS, ...customPresets];
    return recentIds
      .map((id) => allPresets.find((p) => p.id === id))
      .filter((p): p is EffectPreset => p !== undefined);
  }, [recentIds, customPresets]);

  /**
   * Check if preset is favorite
   */
  const isFavorite = useCallback(
    (id: string): boolean => {
      return favoriteIds.includes(id);
    },
    [favoriteIds]
  );

  /**
   * Export presets to JSON
   */
  const exportPresets = useCallback(
    (presetIds?: string[]): string => {
      const presetsToExport = presetIds
        ? customPresets.filter((p) => presetIds.includes(p.id))
        : customPresets;

      const exportData: PresetExportData = {
        version: "1.0",
        exportedAt: new Date().toISOString(),
        presets: presetsToExport,
      };

      return JSON.stringify(exportData, null, 2);
    },
    [customPresets]
  );

  /**
   * Import presets from JSON
   */
  const importPresets = useCallback((jsonString: string): { success: boolean; count: number; errors: string[] } => {
    const errors: string[] = [];

    try {
      const data = JSON.parse(jsonString) as PresetExportData;

      // Validate structure
      if (!data.presets || !Array.isArray(data.presets)) {
        return { success: false, count: 0, errors: ["Invalid format: missing presets array"] };
      }

      // Validate and import each preset
      const importedPresets: EffectPreset[] = [];

      data.presets.forEach((preset, index) => {
        try {
          // Validate required fields
          if (!preset.name || !preset.effectKind || !preset.params) {
            errors.push(`Preset ${index + 1}: Missing required fields`);
            return;
          }

          // Check if effect kind exists
          const effectDef = getEffectDef(preset.effectKind);
          if (!effectDef) {
            errors.push(`Preset "${preset.name}": Unknown effect kind "${preset.effectKind}"`);
            return;
          }

          // Create new preset with new ID
          importedPresets.push({
            ...preset,
            id: generatePresetId(),
            category: "custom",
            createdAt: Date.now(),
          });
        } catch (e) {
          errors.push(`Preset ${index + 1}: ${e instanceof Error ? e.message : "Unknown error"}`);
        }
      });

      // Add imported presets
      if (importedPresets.length > 0) {
        setCustomPresets((prev) => [...prev, ...importedPresets]);
      }

      return {
        success: importedPresets.length > 0,
        count: importedPresets.length,
        errors,
      };
    } catch (e) {
      return {
        success: false,
        count: 0,
        errors: [`Invalid JSON: ${e instanceof Error ? e.message : "Unknown error"}`],
      };
    }
  }, []);

  /**
   * Clear all custom presets
   */
  const clearAllPresets = useCallback(() => {
    setCustomPresets([]);
    setFavoriteIds([]);
    setRecentIds([]);
  }, []);

  /**
   * Get all presets (built-in + custom)
   */
  const allPresets = useMemo((): EffectPreset[] => {
    return [...DEFAULT_PRESETS, ...customPresets];
  }, [customPresets]);

  return {
    // Preset CRUD
    savePreset,
    updatePreset,
    deletePreset,
    getPresetById,
    getPresetsForEffect,
    allPresets,
    customPresets,
    defaultPresets: DEFAULT_PRESETS,

    // Favorites
    getFavoritePresets,
    toggleFavorite,
    isFavorite,

    // Recent
    getRecentPresets,
    addToRecent,

    // Import/Export
    exportPresets,
    importPresets,
    clearAllPresets,
  };
}

/**
 * Get effect definition with presets
 */
export function useEffectWithPresets(effectKind: string) {
  const effectDef = getEffectDef(effectKind);
  const { getPresetsForEffect } = usePresetStore();

  const presets = useMemo(() => {
    if (!effectDef) return [];
    return getPresetsForEffect(effectKind);
  }, [effectDef, getPresetsForEffect]);

  const builtInPresets = useMemo(() => {
    if (!effectDef) return [];
    // Module-level helper (reads the static DEFAULT_PRESETS constant).
    return getDefaultPresetsForEffect(effectKind);
  }, [effectDef]);

  return {
    effectDef,
    presets,
    builtInPresets,
    customPresets: presets.filter((p) => p.category === "custom"),
  };
}