#!/usr/bin/env python3
"""
Octavius Studio Frontend Source Discovery & Coverage Script (Read-Only Audit Utility).

Discovers all relevant frontend, configuration, style, and integration files across the
entire repository, computes SHA-256 hashes, inspects content indicators, records all
excluded directories, symlinks, and errors, and outputs deterministic audit reports
into artifacts/frontend-audit/<timestamp>/.
"""

from __future__ import annotations

import argparse
import csv
import datetime
import hashlib
import json
import os
import re
import subprocess
import sys
from collections import Counter
from pathlib import Path
from typing import Any

SCRIPT_VERSION = "1.0.0"

SOURCE_EXTENSIONS = {
    ".ts", ".tsx", ".mts", ".cts",
    ".js", ".jsx", ".mjs", ".cjs",
    ".css", ".scss", ".sass", ".less",
    ".html", ".htm", ".svg",
    ".json", ".jsonc", ".json5", ".yaml", ".yml", ".toml",
    ".wasm", ".map", ".vue", ".svelte", ".md", ".mdx",
}

EXTENSIONLESS_OR_PREFIX_NAMES = {
    "dockerfile", "makefile", "justfile",
    ".babelrc", ".eslintrc", ".prettierrc",
    ".taurignore", ".npmrc", ".gitignore",
}

CONFIG_PREFIXES = (
    "postcss.config", "next.config", "tailwind.config",
    "tsconfig", "vite.config", "webpack.config",
    "eslint.config", "prettier.config", "biome",
    "tauri.conf", "tauri.", "vitest.config", "jest.config",
)

EXCLUDED_DIR_REASONS = {
    "node_modules": "package-manager-dependencies",
    ".next": "nextjs-build-cache",
    ".next.cold-build-audit": "nextjs-audit-build-cache",
    ".git": "git-vcs-metadata",
    "target": "rust-cargo-build-output",
    "dist": "build-distribution-output",
    "build": "build-output",
    "coverage": "test-coverage-output",
    ".turbo": "turborepo-cache",
    ".cache": "tool-cache",
    "out": "nextjs-static-export-output",
    ".gravitas": "gravitas-session-artifacts",
    "artifacts": "audit-output-artifacts",
}

# Content inspection patterns (read-only discovery indicators, not proof of execution)
PATTERNS = {
    "react_import": re.compile(r"""from\s+['"]react['"]|require\(\s*['"]react['"]\s*\)"""),
    "react_hooks": re.compile(r"\b(useState|useEffect|useMemo|useCallback|useRef|useContext|useReducer)\b"),
    "create_context": re.compile(r"\bcreateContext\b"),
    "react_dom": re.compile(r"\b(createRoot|hydrateRoot|ReactDOM)\b"),
    "jsx_syntax": re.compile(r"<[A-Z][A-Za-z0-9_.]*[\s/>]|</[a-z][A-Za-z0-9-]*>"),
    "tauri_api": re.compile(r"""@tauri-apps/api|@tauri-apps/plugin|__TAURI__"""),
    "tauri_invoke": re.compile(r"\b(invoke|listen|emit|once)\s*[<(]"),
    "wasm": re.compile(r"\b(WebAssembly|wasm|\.wasm)\b", re.IGNORECASE),
    "webgl": re.compile(r"\b(WebGLRenderingContext|WebGL2RenderingContext|getContext\(['\"]webgl)\b"),
    "webgpu": re.compile(r"\b(navigator\.gpu|GPUDevice|GPUBuffer|getContext\(['\"]webgpu)\b"),
    "canvas": re.compile(r"\b(HTMLCanvasElement|CanvasRenderingContext2D|OffscreenCanvas|getContext\(['\"]2d['\"])\b"),
    "webcodecs": re.compile(r"\b(VideoDecoder|VideoEncoder|AudioDecoder|AudioEncoder|VideoFrame|AudioData)\b"),
    "worker": re.compile(r"\bnew\s+(Shared)?Worker\s*\("),
    "dynamic_import": re.compile(r"\bimport\s*\("),
    "require_call": re.compile(r"\brequire\s*\("),
    "next_api": re.compile(r"""from\s+['"]next(?:/[^'"]*)?['"]"""),
    "node_api": re.compile(r"""from\s+['"](?:node:)?(?:fs|path|child_process|os|crypto|stream|buffer|http|https|url|worker_threads)['"]"""),
    "import_stmt": re.compile(r"^\s*import\s+", re.MULTILINE),
    "export_stmt": re.compile(r"^\s*export\s+", re.MULTILINE),
}


def run_git(repo_root: Path, args: list[str]) -> str:
    try:
        res = subprocess.run(
            ["git", *args],
            cwd=str(repo_root),
            capture_output=True,
            text=True,
            timeout=10,
            check=False,
        )
        return res.stdout.strip() if res.returncode == 0 else f"ERROR:{res.returncode}"
    except Exception as exc:
        return f"ERROR:{exc}"


def is_relevant_file(name: str, ext: str) -> bool:
    lower_name = name.lower()
    if ext.lower() in SOURCE_EXTENSIONS:
        return True
    if lower_name in EXTENSIONLESS_OR_PREFIX_NAMES:
        return True
    if any(lower_name.startswith(p) for p in CONFIG_PREFIXES):
        return True
    return False


def categorize_file(rel_path: str, name: str, ext: str) -> tuple[str, bool]:
    """Return (category, is_generated_hint)."""
    lower_ext = ext.lower()
    lower_name = name.lower()
    lower_rel = rel_path.lower().replace("\\", "/")

    is_gen = (
        lower_name == "next-env.d.ts"
        or lower_name.endswith(".tsbuildinfo")
        or lower_ext == ".map"
        or "/gen/" in lower_rel
        or "/.next" in lower_rel
    )

    if lower_name in ("package.json", "pnpm-lock.yaml", "package-lock.json", "yarn.lock", "cargo.toml", "cargo.lock"):
        return "manifest", is_gen
    if lower_ext in (".ts", ".tsx", ".mts", ".cts"):
        return "typescript", is_gen
    if lower_ext in (".js", ".jsx", ".mjs", ".cjs"):
        return "javascript", is_gen
    if lower_ext in (".css", ".scss", ".sass", ".less"):
        return "style", is_gen
    if lower_ext in (".html", ".htm"):
        return "markup", is_gen
    if lower_ext == ".svg":
        return "svg_asset", is_gen
    if lower_ext == ".wasm":
        return "wasm_binary", is_gen
    if lower_ext in (".md", ".mdx"):
        return "documentation", is_gen
    if lower_ext in (".json", ".jsonc", ".json5", ".yaml", ".yml", ".toml") or any(
        lower_name.startswith(p) for p in CONFIG_PREFIXES
    ) or lower_name in EXTENSIONLESS_OR_PREFIX_NAMES:
        return "configuration", is_gen
    return "other", is_gen


def classify_ts_js_role(rel_path: str, name: str, ext: str, matches: set[str], text: str) -> str:
    lower_rel = rel_path.lower().replace("\\", "/")
    lower_name = name.lower()

    if lower_name.endswith(".d.ts") or lower_name.endswith(".d.mts"):
        return "type_declaration"
    if "/tests/" in lower_rel or "/__tests__/" in lower_rel or ".test." in lower_name or ".spec." in lower_name:
        return "test"
    if "tauri_api" in matches:
        return "ipc_bridge"
    if "create_context" in matches:
        return "context_provider"
    if re.search(r"\buse[A-Z][A-Za-z0-9_]*\b", name) or (
        "react_hooks" in matches and ext.lower() == ".ts" and "jsx_syntax" not in matches
    ):
        if "store" in lower_name:
            return "state_store"
        return "react_hook"
    if "store" in lower_name or "zustand" in text.lower():
        return "state_store"
    if ext.lower() in (".tsx", ".jsx") or ("react_import" in matches and "jsx_syntax" in matches):
        return "react_component"
    if any(lower_name.startswith(p) for p in CONFIG_PREFIXES):
        return "configuration"
    if "worker" in lower_name or "self.onmessage" in text:
        return "worker"
    return "utility_or_module"


def inspect_file_content(path: Path) -> tuple[bool, bool, bool, int, str, str]:
    """
    Read file safely and return:
    (readable, is_binary, is_empty, line_count, sha256_hex, text_or_empty)
    """
    hasher = hashlib.sha256()
    try:
        raw = path.read_bytes()
    except Exception:
        return False, False, False, 0, "", ""

    hasher.update(raw)
    sha256_hex = hasher.hexdigest()
    if len(raw) == 0:
        return True, False, True, 0, sha256_hex, ""

    # Binary heuristic: null byte in first 8KB
    sample = raw[:8192]
    if b"\x00" in sample:
        return True, True, False, 0, sha256_hex, ""

    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError:
        try:
            text = raw.decode("utf-8", errors="replace")
        except Exception:
            return True, True, False, 0, sha256_hex, ""

    line_count = text.count("\n") + (0 if text.endswith("\n") else 1)
    return True, False, False, line_count, sha256_hex, text


def write_csv(path: Path, fieldnames: list[str], rows: list[dict[str, Any]]) -> None:
    with path.open("w", encoding="utf-8", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=fieldnames)
        writer.writeheader()
        for row in rows:
            writer.writerow({k: row.get(k, "") for k in fieldnames})


def main() -> int:
    parser = argparse.ArgumentParser(description="Octavius Studio Read-Only Frontend Source Discovery")
    parser.add_argument("--repo-root", default=".", help="Repository root path")
    parser.add_argument("--exhaustive", action="store_true", help="Include files inside excluded directories")
    parser.add_argument("--follow-symlinks", action="store_true", help="Follow directory symlinks with cycle guard")
    args = parser.parse_args()

    repo_root = Path(args.repo_root).resolve()
    timestamp = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    out_dir = repo_root / "artifacts" / "frontend-audit" / timestamp
    out_dir.mkdir(parents=True, exist_ok=True)

    git_head = run_git(repo_root, ["rev-parse", "HEAD"])
    git_branch = run_git(repo_root, ["rev-parse", "--abbrev-ref", "HEAD"])

    all_files: list[dict[str, Any]] = []
    excluded_dirs: list[dict[str, Any]] = []
    symlinks: list[dict[str, Any]] = []
    unreadable_files: list[dict[str, Any]] = []
    discovery_errors: list[dict[str, Any]] = []

    visited_real_dirs: set[str] = set()

    def scan_dir(current_dir: Path, in_excluded: bool = False, excluded_reason: str = "") -> None:
        try:
            real_dir = os.path.realpath(current_dir)
        except Exception as exc:
            discovery_errors.append({"path": str(current_dir), "stage": "realpath", "error": str(exc)})
            return

        if real_dir in visited_real_dirs:
            discovery_errors.append({"path": str(current_dir), "stage": "cycle_guard", "error": "Directory cycle detected"})
            return
        visited_real_dirs.add(real_dir)

        try:
            with os.scandir(current_dir) as it:
                entries = sorted(it, key=lambda e: e.name.lower())
        except PermissionError as exc:
            discovery_errors.append({"path": str(current_dir), "stage": "scandir_permission", "error": str(exc)})
            return
        except OSError as exc:
            discovery_errors.append({"path": str(current_dir), "stage": "scandir_os", "error": str(exc)})
            return

        for entry in entries:
            entry_path = Path(entry.path)
            try:
                rel_path = entry_path.relative_to(repo_root).as_posix()
            except ValueError:
                rel_path = str(entry_path)

            try:
                is_link = entry.is_symlink()
            except OSError as exc:
                discovery_errors.append({"path": rel_path, "stage": "is_symlink", "error": str(exc)})
                continue

            if is_link:
                try:
                    target = os.readlink(entry_path)
                    exists = entry_path.exists()
                except OSError as exc:
                    target = f"ERROR:{exc}"
                    exists = False
                symlinks.append({
                    "rel_path": rel_path,
                    "abs_path": str(entry_path),
                    "target": target,
                    "broken": not exists,
                    "is_dir": entry_path.is_dir() if exists else False,
                })
                if not exists:
                    discovery_errors.append({"path": rel_path, "stage": "broken_symlink", "error": f"Target missing: {target}"})
                    continue
                if entry_path.is_dir() and not args.follow_symlinks:
                    continue

            try:
                is_dir = entry.is_dir(follow_symlinks=args.follow_symlinks)
            except OSError as exc:
                discovery_errors.append({"path": rel_path, "stage": "is_dir", "error": str(exc)})
                continue

            if is_dir:
                dir_name = entry.name
                reason = EXCLUDED_DIR_REASONS.get(dir_name)
                if reason is not None:
                    excluded_dirs.append({
                        "rel_path": rel_path,
                        "abs_path": str(entry_path),
                        "dir_name": dir_name,
                        "reason": reason,
                    })
                    if args.exhaustive:
                        scan_dir(entry_path, in_excluded=True, excluded_reason=reason)
                else:
                    scan_dir(entry_path, in_excluded=in_excluded, excluded_reason=excluded_reason)
                continue

            # Regular file
            name = entry.name
            _, ext = os.path.splitext(name)
            if not is_relevant_file(name, ext):
                continue

            try:
                stat = entry.stat(follow_symlinks=args.follow_symlinks)
                size_bytes = stat.st_size
            except OSError as exc:
                discovery_errors.append({"path": rel_path, "stage": "stat", "error": str(exc)})
                unreadable_files.append({"rel_path": rel_path, "abs_path": str(entry_path), "error": str(exc)})
                continue

            readable, is_binary, is_empty, line_count, sha256_hex, text = inspect_file_content(entry_path)
            if not readable:
                unreadable_files.append({"rel_path": rel_path, "abs_path": str(entry_path), "error": "read_bytes_failed"})

            category, is_gen_hint = categorize_file(rel_path, name, ext)
            matches: set[str] = set()
            if readable and not is_binary and not is_empty and category in ("typescript", "javascript", "markup"):
                for pat_name, pat in PATTERNS.items():
                    if pat.search(text):
                        matches.add(pat_name)

            role = category
            if category in ("typescript", "javascript") and readable and not is_binary:
                role = classify_ts_js_role(rel_path, name, ext, matches, text)

            record = {
                "rel_path": rel_path,
                "abs_path": str(entry_path),
                "file_name": name,
                "extension": ext.lower() if ext else "",
                "parent_dir": Path(rel_path).parent.as_posix(),
                "size_bytes": size_bytes,
                "line_count": line_count,
                "sha256": sha256_hex,
                "category": category,
                "role": role,
                "is_generated": is_gen_hint,
                "is_excluded": in_excluded,
                "excluded_reason": excluded_reason,
                "is_symlink": is_link,
                "readable": readable,
                "is_binary": is_binary,
                "is_empty": is_empty,
                "indicators": ";".join(sorted(matches)),
            }
            all_files.append(record)

    scan_dir(repo_root)
    all_files.sort(key=lambda r: r["rel_path"])

    inventory_fields = [
        "rel_path", "abs_path", "file_name", "extension", "parent_dir",
        "size_bytes", "line_count", "sha256", "category", "role",
        "is_generated", "is_excluded", "excluded_reason", "is_symlink",
        "readable", "is_binary", "is_empty", "indicators",
    ]

    # 1 & 2: complete_file_inventory
    write_csv(out_dir / "complete_file_inventory.csv", inventory_fields, all_files)
    (out_dir / "complete_file_inventory.json").write_text(
        json.dumps(all_files, indent=2), encoding="utf-8"
    )

    # 3: typescript_inventory.csv
    ts_files = [r for r in all_files if r["extension"] in (".ts", ".tsx", ".mts", ".cts")]
    write_csv(out_dir / "typescript_inventory.csv", inventory_fields, ts_files)

    # 4: react_component_candidates.csv
    react_files = [
        r for r in all_files
        if r["role"] in ("react_component", "react_hook", "context_provider")
        or any(k in r["indicators"] for k in ("react_import", "react_hooks", "jsx_syntax", "create_context", "react_dom"))
    ]
    write_csv(out_dir / "react_component_candidates.csv", inventory_fields, react_files)

    # 5: javascript_inventory.csv
    js_files = [r for r in all_files if r["extension"] in (".js", ".jsx", ".mjs", ".cjs")]
    write_csv(out_dir / "javascript_inventory.csv", inventory_fields, js_files)

    # 6: frontend_styles_inventory.csv
    style_files = [r for r in all_files if r["category"] == "style"]
    write_csv(out_dir / "frontend_styles_inventory.csv", inventory_fields, style_files)

    # 7: frontend_configuration_inventory.csv
    config_files = [r for r in all_files if r["category"] == "configuration"]
    write_csv(out_dir / "frontend_configuration_inventory.csv", inventory_fields, config_files)

    # 8: tauri_integration_candidates.csv
    tauri_files = [
        r for r in all_files
        if "tauri_api" in r["indicators"] or "tauri_invoke" in r["indicators"] or "src-tauri" in r["rel_path"]
    ]
    write_csv(out_dir / "tauri_integration_candidates.csv", inventory_fields, tauri_files)

    # 9: wasm_and_graphics_candidates.csv
    gfx_files = [
        r for r in all_files
        if r["category"] == "wasm_binary"
        or any(k in r["indicators"] for k in ("wasm", "webgl", "webgpu", "canvas", "webcodecs", "worker"))
    ]
    write_csv(out_dir / "wasm_and_graphics_candidates.csv", inventory_fields, gfx_files)

    # 10: package_manifest_inventory.csv
    manifest_files = [r for r in all_files if r["category"] == "manifest"]
    write_csv(out_dir / "package_manifest_inventory.csv", inventory_fields, manifest_files)

    # 11: excluded_directories.csv
    write_csv(out_dir / "excluded_directories.csv", ["rel_path", "abs_path", "dir_name", "reason"], excluded_dirs)

    # 12: symlink_inventory.csv
    write_csv(out_dir / "symlink_inventory.csv", ["rel_path", "abs_path", "target", "broken", "is_dir"], symlinks)

    # 13: unreadable_files.csv
    write_csv(out_dir / "unreadable_files.csv", ["rel_path", "abs_path", "error"], unreadable_files)

    # 14: discovery_errors.csv
    write_csv(out_dir / "discovery_errors.csv", ["path", "stage", "error"], discovery_errors)

    # 15: extension_summary.json
    ext_counts = Counter(r["extension"] or "(none)" for r in all_files)
    (out_dir / "extension_summary.json").write_text(
        json.dumps(dict(sorted(ext_counts.items())), indent=2), encoding="utf-8"
    )

    # 16: discovery_summary.json
    summary = {
        "script_version": SCRIPT_VERSION,
        "python_version": sys.version,
        "timestamp_utc": timestamp,
        "repo_root": str(repo_root),
        "git_branch": git_branch,
        "git_head": git_head,
        "exhaustive_mode": args.exhaustive,
        "follow_symlinks": args.follow_symlinks,
        "output_dir": str(out_dir),
        "counts": {
            "total_discovered_files": len(all_files),
            "typescript_ts": sum(1 for r in all_files if r["extension"] == ".ts"),
            "typescript_tsx": sum(1 for r in all_files if r["extension"] == ".tsx"),
            "typescript_other": sum(1 for r in all_files if r["extension"] in (".mts", ".cts")),
            "javascript_js": sum(1 for r in all_files if r["extension"] == ".js"),
            "javascript_jsx": sum(1 for r in all_files if r["extension"] == ".jsx"),
            "javascript_other": sum(1 for r in all_files if r["extension"] in (".mjs", ".cjs")),
            "styles": len(style_files),
            "configurations": len(config_files),
            "manifests": len(manifest_files),
            "react_candidates": len(react_files),
            "tauri_candidates": len(tauri_files),
            "wasm_and_graphics_candidates": len(gfx_files),
            "excluded_directories": len(excluded_dirs),
            "symlinks": len(symlinks),
            "unreadable_files": len(unreadable_files),
            "discovery_errors": len(discovery_errors),
            "hashed_files": sum(1 for r in all_files if r["sha256"]),
        },
        "editor_ui_counts": {
            "total": sum(1 for r in all_files if r["rel_path"].startswith("apps/editor-ui/")),
            "ts": sum(1 for r in all_files if r["rel_path"].startswith("apps/editor-ui/") and r["extension"] == ".ts"),
            "tsx": sum(1 for r in all_files if r["rel_path"].startswith("apps/editor-ui/") and r["extension"] == ".tsx"),
        },
    }
    (out_dir / "discovery_summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")

    # 17: SHA256_MANIFEST.txt
    manifest_lines = [f"{r['sha256']}  {r['rel_path']}" for r in all_files if r["sha256"]]
    (out_dir / "SHA256_MANIFEST.txt").write_text("\n".join(manifest_lines) + "\n", encoding="utf-8")

    print(json.dumps(summary, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
