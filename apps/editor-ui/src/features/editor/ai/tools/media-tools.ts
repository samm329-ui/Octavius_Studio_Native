import { tool, zodSchema } from "ai";
import { z } from "zod";
import {
  addFolder,
  renameFolder,
  moveFileToFolder,
  removeUpload,
  removeFolder,
  updateUpload,
  nanoid,
  type EditorCommand,
} from "@/features/editor/engine";
import { handleFileUpload } from "@/store/upload-store";
import { hasFilePicker, pickFiles } from "../file-picker-bridge";
import { resolveUploadStrict, resolveFolderStrict, resolutionError } from "./resolve";
import { requiresApproval } from "./approval-policy";
import { MEDIA_ACCEPT } from "@/features/editor/media/detect/accept";
import { dispatchEditorCommand, dispatchEditorCommands } from "@/features/editor/ai/runtime/scoped-dispatch";

export function buildMediaTools() {
  return {
    create_folder: tool({
      description: "Create a new media folder in the project.",
      inputSchema: zodSchema(z.object({ name: z.string().min(1) })),
      needsApproval: requiresApproval("create_folder"),
      execute: async ({ name }) => {
        const id = nanoid();
        const applied = await dispatchEditorCommand(addFolder({ id, name, createdAt: Date.now() }));
        return { ok: applied === true, verified: applied === true, id, name };
      },
    }),

    rename_folder: tool({
      description: "Rename an existing folder. Identify it by folderId or folderName.",
      inputSchema: zodSchema(
        z.object({
          folderId: z.string().optional(),
          folderName: z.string().optional(),
          name: z.string().min(1),
        }),
      ),
      needsApproval: requiresApproval("rename_folder"),
      execute: async ({ folderId, folderName, name }) => {
        const folder = resolveFolderStrict(folderId ?? folderName);
        if (folder.status === "ambiguous") return resolutionError(folder, "folders");
        if (!folder.match) return { ok: false, error: "Folder not found." };
        const applied = await dispatchEditorCommand(renameFolder(folder.match.id, name));
        return { ok: applied === true, verified: applied === true, id: folder.match.id, name };
      },
    }),

    move_media_to_folder: tool({
      description:
        "Move one or more media assets into a folder. Pass fileIds and/or fileNames (or a single `ref` asset name). Identify the folder by folderId or folderName, or pass null/empty to move to the root. The whole move is a single undoable operation.",
      inputSchema: zodSchema(
        z.object({
          fileIds: z.array(z.string()).optional(),
          fileNames: z.array(z.string()).optional(),
          ref: z.string().optional(),
          folderId: z.string().optional(),
          folderName: z.string().optional(),
        }),
      ),
      needsApproval: requiresApproval("move_media_to_folder"),
      execute: async ({ fileIds, fileNames, ref, folderId, folderName }) => {
        const names = [...(fileNames ?? []), ...(ref ? [ref] : [])];
        const ids = new Set<string>([...(fileIds ?? [])]);
        const nameRefs = names;

        // Resolve every target before mutating — if any name is ambiguous or
        // unknown, abort the whole batch (never partially move).
        const ambiguous: Array<{ ref: string; matches: Array<{ id: string; name: string }> }> = [];
        const notFound: string[] = [];
        for (const ref of nameRefs) {
          const r = resolveUploadStrict(ref);
          if (r.status === "ambiguous") ambiguous.push({ ref, matches: r.candidates });
          else if (!r.match) notFound.push(ref);
          else ids.add(r.match.id);
        }
        if (ambiguous.length || notFound.length) {
          return {
            ok: false,
            error: "Could not resolve all assets. Fix the references and retry.",
            ambiguous,
            notFound,
          };
        }

        if (ids.size === 0) return { ok: false, error: "No media assets specified." };

        const folder = folderName || folderId ? resolveFolderStrict(folderId ?? folderName) : null;
        if (folderName || folderId) {
          if (folder && folder.status === "ambiguous") return resolutionError(folder, "folders");
          if (!folder || !folder.match) return { ok: false, error: "Folder not found." };
        }
        const targetId = folder?.match?.id ?? null;

        // Whole batch = one undo entry.
        let applied: boolean | null = null;
        {
          // ONE gesture, ONE ordered native batch: every move crosses the
          // boundary together, so the native history gets one entry too.
          const moveCmds: EditorCommand[] = [];
          for (const id of ids) moveCmds.push(moveFileToFolder(id, targetId));
          applied = await dispatchEditorCommands(moveCmds);
        }
        return {
          ok: applied === true,
          verified: applied === true,
          moved: applied ? ids.size : 0,
          folder: folder?.match?.name ?? "root",
        };
      },
    }),

    import_media: tool({
      description:
        "Import media files from the user's device into the project. This opens a file picker the user must interact with. Set directory=true to import a whole folder. Never call this to read arbitrary filesystem paths silently.",
      inputSchema: zodSchema(
        z.object({
          directory: z.boolean().optional(),
          accept: z.string().optional(),
        }),
      ),
      needsApproval: requiresApproval("import_media"),
      execute: async ({ directory, accept }) => {
        // `setFilePicker` used to have zero call sites, so this always
        // resolved [] and the tool failed for every user. Fail loudly instead
        // of reporting a bogus "No files selected."
        if (!hasFilePicker()) {
          return {
            ok: false,
            imported: 0,
            error:
              "File picker is not available in this surface. Use the Media panel's Import button.",
          };
        }
        const files = await pickFiles({
          directory: Boolean(directory),
          accept: accept ?? MEDIA_ACCEPT,
        });
        if (!files.length) {
          // Empty from a REGISTERED picker means the user dismissed it — not
          // a failure.
          return { ok: true, imported: 0, cancelled: true, summary: "Import cancelled." };
        }
        const report = await handleFileUpload(files);
        return {
          ok: true,
          imported: report.uploaded.length,
          failed: report.failed.length,
          summary: report.summary,
          assets: report.uploaded.map((u) => ({
            id: u.id,
            name: u.fileName,
            type: u.type,
            assetRef: u.assetRef ?? null,
            persistStatus: u.persistStatus ?? null,
          })),
          failures: report.failed,
        };
      },
    }),

    remove_media: tool({
      description: "Remove a media asset from the project. Identify by fileId or fileName.",
      inputSchema: zodSchema(
        z.object({
          fileId: z.string().optional(),
          fileName: z.string().optional(),
        }),
      ),
      needsApproval: requiresApproval("remove_media"),
      execute: async ({ fileId, fileName }) => {
        const upload = resolveUploadStrict(fileId ?? fileName);
        if (upload.status === "ambiguous") return resolutionError(upload, "media assets");
        if (!upload.match) return { ok: false, error: "Media asset not found." };
        const id = upload.match.id;
        const name = upload.match.fileName;
        const applied = await dispatchEditorCommand(removeUpload(id));
        return { ok: applied === true, verified: applied === true, removed: name };
      },
    }),

    delete_folder: tool({
      description: "Delete a media folder. Identify by folderId or folderName. The folder must be empty of assets.",
      inputSchema: zodSchema(
        z.object({
          folderId: z.string().optional(),
          folderName: z.string().optional(),
        }),
      ),
      needsApproval: requiresApproval("delete_folder"),
      execute: async ({ folderId, folderName }) => {
        const folder = resolveFolderStrict(folderId ?? folderName);
        if (folder.status === "ambiguous") return resolutionError(folder, "folders");
        if (!folder.match) return { ok: false, error: "Folder not found." };
        const id = folder.match.id;
        const applied = await dispatchEditorCommand(removeFolder(id));
        return { ok: applied === true, verified: applied === true, removed: folder.match.name };
      },
    }),

    rename_asset: tool({
      description: "Rename a media asset. Identify by fileId or fileName.",
      inputSchema: zodSchema(
        z.object({
          fileId: z.string().optional(),
          fileName: z.string().optional(),
          name: z.string().min(1),
        }),
      ),
      needsApproval: requiresApproval("rename_asset"),
      execute: async ({ fileId, fileName, name }) => {
        const upload = resolveUploadStrict(fileId ?? fileName);
        if (upload.status === "ambiguous") return resolutionError(upload, "media assets");
        if (!upload.match) return { ok: false, error: "Media asset not found." };
        const applied = await dispatchEditorCommand(updateUpload(upload.match.id, { fileName: name }));
        return { ok: applied === true, verified: applied === true, id: upload.match.id, name };
      },
    }),
  };
}
